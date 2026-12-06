#!/usr/bin/env python3
# Screenshot pages of dev-mock.html (or any URL) the way the app's window shows
# them: a GTK 3 window with one WebKitGTK view, inside a headless compositor,
# grabbed with grim. Run it INSIDE cage (scripts/mock-shots.sh does):
#
#   WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
#     dbus-run-session -- cage -- python3 -I scripts/mock-shot.py --url URL --out a.png
#
# One shot:   --url URL --out PNG [--width W] [--height H] [--wait S] [--js CODE]…
# Many shots: --jobs FILE   one JSON object per line:
#             {"url": …, "out": …, "width": 1280, "height": 720, "wait": 3,
#              "js": ["code", …], "step": 0.8, "expect": "code", "retry": ["code", …]}
# Many shots in one window are much faster than one cage per shot, and every
# load is a fresh page (the mock keeps no state outside the page).
#
# A shot is taken when the page is ready and has stopped changing:
#   1. the load finished, the page's root (.ewe-appwin) is there, the web
#      fonts it uses (Geist, Geist Mono, the Lucide icon font) are loaded and
#      the page's `load` event has run (WebKit says "finished" earlier while
#      network images are still coming, and the mock's steps count from it);
#   2. `wait` more seconds (the mock's own scripted steps end 2.1 s after
#      `load`);
#   3. each `js` snippet runs, `step` seconds apart (a click, a typed query);
#   4. `expect` (a JS expression) is true — the page is in the state the shot
#      is of (that pane is open, that dialog is up); a shot whose state never
#      came within 10 s fails instead of showing something else. A job may
#      also say `retry`: snippets run again (once a second) while it is false;
#   5. every image in the page has loaded (or failed);
#   6. grim grabs the output every 0.25 s until it has not changed for
#      --still-for seconds (default 3; "changed" = 0.05 % of the pixels or
#      more, a blinking caret is ~0.002 %), at most --settle seconds (12). The
#      wait is for WebKit's overlay scrollbar: it flashes on a load, a scroll
#      or new content, stays ~1.5 s and fades over ~1–2.3 s, and a page taken
#      while it shows has a 3-5 px strip at a scroll box's edge that the next
#      run may not have. The last grab is saved if `expect` is still true
#      after it.
# The window always fills cage's output (1280×720); a narrower --width puts
# the web view at the left of the window at that size and the shot is cropped
# to it, so the page lays itself out for a window that wide.
# Prints one JSON line per shot: {"out", "ok", "ms", "settled", "width", "height"}
# (settled = it was still for --still-for before --settle ran out), or
# {"out", "ok": false, "error"} and no file. MOCK_SHOT_DEBUG=1 logs every change
# it waited out.
import argparse
import io
import json
import os
import subprocess
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

from PIL import Image, ImageChops  # noqa: E402

DEBUG = bool(os.environ.get("MOCK_SHOT_DEBUG"))

READY_JS = r"""
(() => {
  const f = document.fonts;
  if (!window.__shotKick) {
    window.__shotKick = 1;
    // ask for every face the page uses, so "loaded" means they are in
    for (const s of ['400 13px Geist', '500 13px Geist', '600 13px Geist', '400 12px "Geist Mono"', '16px lucide'])
      f.load(s).catch(() => {});
  }
  // the page's own `load` event has run: dev-mock.html's scripted steps
  // (pane, type, dialog, options, sheet) count from it, and it can come
  // seconds after WebKit's load-finished while network images trickle in
  const nav = performance.getEntriesByType('navigation')[0];
  return !!document.querySelector('.ewe-appwin') && f.status === 'loaded'
    && f.check('400 13px Geist') && f.check('16px lucide')
    && document.readyState === 'complete' && !!nav && nav.loadEventEnd > 0;
})()
"""
IMAGES_JS = "[...document.images].every((i) => i.complete)"
# small helpers the scene snippets may use: clickText(selector, /regex/)
HELPERS_JS = r"""
window.__shot = {
  clickText(sel, re) {
    const el = [...document.querySelectorAll(sel)].find((e) => re.test(e.textContent));
    if (el) el.click();
    return !!el;
  },
  type(sel, text) {
    const el = document.querySelector(sel);
    if (!el) return false;
    el.value = text;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    return true;
  },
  // is any element of selector's text matched by the regex?
  text(sel, re) {
    return [...document.querySelectorAll(sel)].some((e) => re.test(e.textContent));
  },
  // the rail: is that section open / open it (only when it is not)
  on(label) {
    return document.querySelector('.ewe-navitem.is-selected')?.title === label;
  },
  nav(label) {
    if (!this.on(label)) document.querySelector(`.ewe-navitem[title="${label}"]`)?.click();
    return true;
  },
  // the chosen item of the page's Segmented control
  seg(label) {
    return [...document.querySelectorAll('.ewe-seg__item.is-selected')].some((e) => e.textContent.trim() === label);
  },
  // every box that scrolls, scrolled to its end (what is below the fold)
  scrollEnd() {
    for (const el of document.querySelectorAll('*')) {
      const oy = getComputedStyle(el).overflowY;
      if ((oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 2) el.scrollTop = el.scrollHeight;
    }
    return true;
  },
};
true
"""


def grab():
    """The whole output as a PIL image (grim → PPM on stdout)."""
    out = subprocess.run(["grim", "-t", "ppm", "-"], capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(out)).convert("RGB")


def changed_fraction(a, b):
    diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v else 0)
    return diff.histogram()[255] / (a.width * a.height)


class Shooter:
    def __init__(self, jobs, settle, still_for, out_w, out_h):
        self.jobs = list(jobs)
        self.settle = settle
        self.still_for = still_for
        self.failures = 0
        ctx = WebKit2.WebContext.new_with_website_data_manager(WebKit2.WebsiteDataManager.new_ephemeral())
        self.view = WebKit2.WebView.new_with_context(ctx)
        s = self.view.get_settings()
        s.set_enable_write_console_messages_to_stdout(True)
        self.win = Gtk.Window()
        self.win.set_decorated(False)
        self.win.set_default_size(out_w, out_h)
        self.fixed = Gtk.Fixed()
        self.fixed.put(self.view, 0, 0)
        self.win.add(self.fixed)
        self.win.connect("destroy", Gtk.main_quit)
        self.view.connect("load-changed", self.on_load)
        self.win.show_all()

    # ── one job at a time ──
    def next(self):
        if not self.jobs:
            Gtk.main_quit()
            return False
        self.job = self.jobs.pop(0)
        self.t0 = time.monotonic()
        # a shot that fails leaves no file behind (not an older one either)
        if os.path.exists(self.job["out"]):
            os.remove(self.job["out"])
        self.loaded = False
        w, h = int(self.job.get("width", 1280)), int(self.job.get("height", 720))
        self.view.set_size_request(w, h)
        self.view.load_uri(self.job["url"])
        GLib.timeout_add(150, self.poll_ready)
        return False

    def on_load(self, _view, event):
        if event == WebKit2.LoadEvent.FINISHED:
            self.loaded = True

    def js(self, code, done=None):
        def fin(view, res):
            try:
                v = view.evaluate_javascript_finish(res)
                val = v.to_boolean() if v and v.is_boolean() else (v.to_string() if v else None)
            except GLib.Error as e:
                val = None
                print(f"js error: {e.message}", file=sys.stderr)
            if done:
                done(val)

        self.view.evaluate_javascript(code, -1, None, None, None, fin)

    def elapsed(self):
        return time.monotonic() - self.t0

    def poll_ready(self):
        if self.elapsed() > 30:
            return self.finish(False, "the page never became ready")
        if not self.loaded:
            return True

        def got(ready):
            if ready:
                self.js(HELPERS_JS)
                GLib.timeout_add(int(float(self.job.get("wait", 3)) * 1000), self.run_steps)
            else:
                GLib.timeout_add(150, self.poll_ready)

        self.js(READY_JS, got)
        return False

    def run_steps(self):
        steps = list(self.job.get("js") or [])
        step = int(float(self.job.get("step", 0.8)) * 1000)

        def one():
            if not steps:
                self.expect_deadline = time.monotonic() + 10
                self.next_retry = time.monotonic() + 1
                GLib.timeout_add(50, self.poll_expect)
                return False
            self.js(steps.pop(0), lambda _v: GLib.timeout_add(step, one))
            return False

        one()
        return False

    def poll_expect(self):
        expect = self.job.get("expect")
        if not expect:
            self.img_deadline = time.monotonic() + 5
            GLib.timeout_add(100, self.poll_images)
            return False

        def got(ok):
            if ok:
                self.img_deadline = time.monotonic() + 5
                GLib.timeout_add(100, self.poll_images)
            elif time.monotonic() > self.expect_deadline:
                self.finish(False, f"never true: {expect}")
            else:
                if self.job.get("retry") and time.monotonic() > self.next_retry:
                    self.next_retry = time.monotonic() + 1
                    for code in self.job["retry"]:
                        self.js(code)
                GLib.timeout_add(200, self.poll_expect)

        self.js(f"!!({expect})", got)
        return False

    def poll_images(self):
        def got(ok):
            if ok or time.monotonic() > self.img_deadline:
                self.still_img = None
                self.settle_until = time.monotonic() + self.settle
                GLib.timeout_add(250, self.poll_settle)
            else:
                GLib.timeout_add(150, self.poll_images)

        self.js(IMAGES_JS, got)
        return False

    def poll_settle(self):
        img = grab()
        now = time.monotonic()
        if self.still_img is None or changed_fraction(self.still_img, img) >= 0.0005:
            if self.still_img is not None and DEBUG:
                print(f"  changed at {self.elapsed():.2f}s", file=sys.stderr)
            self.still_img, self.still_since = img, now
        elif now - self.still_since >= self.still_for:
            return self.save(img, True)
        if now > self.settle_until:
            return self.save(img, False)
        return True

    def save(self, img, settled):
        # `expect` once more, after the grab: a state that went away while the
        # page settled (a dialog closed) is not what the shot is of
        expect = self.job.get("expect")
        if expect:
            self.js(f"!!({expect})", lambda ok: self.write(img, settled) if ok else
                    self.finish(False, f"no longer true after the grab: {expect}"))
        else:
            self.write(img, settled)
        return False

    def write(self, img, settled):
        w, h = int(self.job.get("width", 1280)), int(self.job.get("height", 720))
        if (w, h) != img.size:
            img = img.crop((0, 0, min(w, img.width), min(h, img.height)))
        img.save(self.job["out"])
        print(json.dumps({"out": self.job["out"], "ok": True, "ms": round(self.elapsed() * 1000),
                          "settled": settled, "width": img.width, "height": img.height}), flush=True)
        GLib.idle_add(self.next)

    def finish(self, ok, why):
        self.failures += 1
        print(json.dumps({"out": self.job["out"], "ok": ok, "error": why}), flush=True)
        GLib.idle_add(self.next)
        return False


def main():
    p = argparse.ArgumentParser(description="screenshot dev-mock pages inside cage")
    p.add_argument("--url")
    p.add_argument("--out")
    p.add_argument("--width", type=int, default=1280)
    p.add_argument("--height", type=int, default=720)
    p.add_argument("--wait", type=float, default=3, help="seconds after the page is ready")
    p.add_argument("--js", action="append", default=[], help="a snippet to run (repeatable)")
    p.add_argument("--step", type=float, default=0.8, help="seconds after each snippet")
    p.add_argument("--expect", help="a JS expression that must be true before the shot")
    p.add_argument("--jobs", help="a file of JSON lines, one shot each")
    p.add_argument("--settle", type=float, default=12, help="most seconds to wait for a still page")
    p.add_argument("--still-for", type=float, default=3, dest="still_for",
                   help="seconds the page must not change before the shot")
    a = p.parse_args()
    if a.jobs:
        with open(a.jobs) as f:
            jobs = [json.loads(line) for line in f if line.strip()]
    elif a.url and a.out:
        jobs = [{"url": a.url, "out": a.out, "width": a.width, "height": a.height,
                 "wait": a.wait, "js": a.js, "step": a.step, "expect": a.expect}]
    else:
        p.error("--url and --out, or --jobs")
    first = grab()  # the output's size (cage: one output, the window fills it)
    shooter = Shooter(jobs, a.settle, a.still_for, first.width, first.height)
    GLib.timeout_add(300, shooter.next)
    Gtk.main()
    sys.exit(1 if shooter.failures else 0)


if __name__ == "__main__":
    main()
