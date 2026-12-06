#!/usr/bin/env bash
# Every page and state of the app, as dev-mock.html shows it, screenshotted in
# both themes at the size of the app's window in cage (1280×720), plus narrow
# windows. These are the reference shots of the WebKit app: the same scenes
# shot from another build are compared with them side by side.
#
#   scripts/mock-shots.sh <out-dir> [dark|light …]
#
# Files: <out-dir>/<scene>-<theme>.png, and <out-dir>/shots.log (one JSON line
# per shot: settled = the page stopped changing in time). Every scene says
# what must be on the page (`expect` below); a shot whose state did not come
# is taken once more in a fresh session, and the run fails if it still did not.
#
# MOCK_SCENES="discover detail" shoots only those scenes. MOCK_STILL_FOR
# (seconds, default 3) is how long a page must not change before its shot;
# MOCK_SHOT_DEBUG=1 logs each change it waited out (.cage-<theme>-<pass>.log).
# MOCK_PORT (default 5191) is the Vite dev server's port: one already
# listening there is used as it is, else one is started for the run
# (scripts/vite.mock.config.js: no file watching, no HMR) and stopped after
# it. A server of your own WITH watching reloads the page whenever something
# in the tree is written, and a shot taken then fails its check.
#
# Needs: `npm ci` (Vite), the git-ignored .dev-mock/ folder (theme replies,
# Geist in .dev-mock/fonts/, the eep data — dev-mock.html's header says what
# each is), cage, grim, dbus-run-session, python3 with GTK 3 + WebKit2 4.1
# (gi) and PIL. Nothing appears on the screen: every theme is one headless
# cage session with its own session bus and a private runtime dir, and the
# page is the mock (no Tauri, nothing installed or changed anywhere).
# scripts/mock-shot.py is the shooter; its header says when a shot is taken.
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: $0 <out-dir> [dark|light …]" >&2; exit 1; }
out=$(realpath -m "$1"); shift
themes=("$@"); [ ${#themes[@]} -gt 0 ] || themes=(dark light)
cd "$(dirname "$0")/.."
repo=$PWD
port=${MOCK_PORT:-5191}
mkdir -p "$out"
[ -d .dev-mock ] || { echo "no .dev-mock/ here (see dev-mock.html)" >&2; exit 1; }
[ -x node_modules/vite/bin/vite.js ] || [ -f node_modules/vite/bin/vite.js ] || { echo "run npm ci first" >&2; exit 1; }

# ── the Vite dev server ──
vite_pid=""
rt_dirs=()
stop() {
  if [ -n "$vite_pid" ]; then kill "$vite_pid" 2>/dev/null || true; wait "$vite_pid" 2>/dev/null || true; fi
  for d in "${rt_dirs[@]}"; do rm -rf "$d"; done
}
trap stop EXIT
up() { curl -s -o /dev/null -f "http://127.0.0.1:$port/dev-mock.html"; }
if ! up; then
  node node_modules/vite/bin/vite.js --config scripts/vite.mock.config.js --port "$port" --strictPort \
    --host 127.0.0.1 > "$out/vite.log" 2>&1 &
  vite_pid=$!
  for _ in $(seq 100); do up && break; sleep 0.2; done
  up || { echo "Vite did not start (see $out/vite.log)" >&2; exit 1; }
  # the first request transforms every module; do it before the clock runs
  curl -s -o /dev/null "http://127.0.0.1:$port/src/main.js" || true
fi

# ── the scenes ──
# scene <name> <query> [width] [js snippet …]
#   query: dev-mock.html's parameters (`still` and the scheme are added);
#   width: the page's width (720 high); js: run in order after the page is
#   ready, 0.8 s apart. The helpers on window.__shot (mock-shot.py):
#   clickText(selector, /regex/), text(selector, /regex/), on(label) /
#   nav(label) for the rail, seg(label) for the chosen Segmented item,
#   scrollEnd().
# expect <name> <js expression>: what must be true before the shot is taken
#   (mock-shot.py fails the shot after 10 s otherwise). A scene opened with
#   pane=<label> also expects that section to be the open one, and clicks it
#   again while it is not (the mock clicks it once, 400 ms after `load`).
names=() queries=() widths=() scripts=()
declare -A expects=()
scene() {
  local n=$1 qy=$2 w=${3:-1280}; shift 3 2>/dev/null || shift $#
  names+=("$n") queries+=("$qy") widths+=("$w")
  local js=""; for s in "$@"; do js+="$s"$'\x1f'; done
  scripts+=("$js")
}
expect() { expects[$1]=$2; }
seg() { echo "__shot.clickText('.ewe-seg__item', /^\\s*$1\\s*\$/)"; }
has() { echo "__shot.text('$1', /$2/)"; }
# the app page of an app the mock's catalog lacks, through the page's own store
# (Vite serves one module per URL, so this is the store the app reads)
stremio="import('/src/lib/stores.js').then((m) => m.selectedApp.set({ id: 'stremio-enhanced', name: 'Stremio Enhanced', description: 'A Stremio client with plugins and themes.', plainDesc: 'A Stremio client with plugins and themes.', categories: ['Video'], kind: 'appimage', source: 'am', icon: '', version: '1.2.1', homepage: '', authors: [] }))"
end="__shot.scrollEnd()"
detail=".ewe-dialog.detail"

# Discover
scene discover ""
expect discover "__shot.on('Discover') && document.querySelector('.popular') && document.querySelectorAll('.ewe-appcard').length > 3"
scene discover-popular "" 1280 "__shot.clickText('.popular__chips .ewe-tag', /Code editors/)"
expect discover-popular "$(has '.popular__chips .is-selected' 'Code editors') && document.querySelector('.popular__grid')"
scene discover-search "type=editor"
expect discover-search "$(has '.ewe-headerbar__subtitle' '^9 results')"
scene discover-loading "loading"
expect discover-loading "document.querySelector('.ewe-skel')"
scene discover-empty "type=photoshop" 1280 "$(seg AppImages)"
expect discover-empty "__shot.seg('AppImages') && $(has '.ewe-empty__title' 'photoshop')"
scene discover-empty-all "type=0"
expect discover-empty-all "__shot.seg('All') && $(has '.ewe-empty__title' 'No apps match')"
scene discover-repos "" 1280 "$(seg Repositories)"
expect discover-repos "__shot.seg('Repositories') && $(has '.ewe-headerbar__subtitle' '3 packages')"
scene discover-aur "" 1280 "$(seg AUR)"
expect discover-aur "__shot.seg('AUR') && $(has '.ewe-empty__title' 'Search the AUR')"
scene discover-eep "" 1280 "$(seg eep)"
expect discover-eep "__shot.seg('eep') && document.querySelectorAll('.ewe-appcard').length > 3"
scene discover-eepdown "eepdown" 1280 "$(seg eep)"
expect discover-eepdown "__shot.seg('eep') && $(has '.ewe-empty__title' 'eep app list')"
scene discover-noeep "noeep"
expect discover-noeep "!$(has '.ewe-seg__item' '^eep$') && document.querySelectorAll('.ewe-appcard').length > 3"
# the app page
scene detail "dialog=detail"
expect detail "$(has "$detail .ewe-dialog__title" 'Calculator')"
scene detail-repo "" 1280 "$(seg Repositories)" "document.querySelector('.ewe-appcard')?.click()"
expect detail-repo "$(has "$detail .ewe-dialog__title" '^gimp$')"
scene detail-needs "needs" 1280 "$stremio"
expect detail-needs "$(has "$detail" 'Needs Stremio')"
# For you
scene foryou "pane=For you"
expect foryou "$(has '.ewe-appwin__pane' 'apps missing from this machine')"
scene foryou-picks "pane=For you&picks"
expect foryou-picks "$(has '.ewe-appwin__pane' 'Apps you picked') && $(has '.ewe-appwin__pane' 'apps missing')"
scene foryou-picks-nomanifest "pane=For you&picks&nomanifest"
expect foryou-picks-nomanifest "$(has '.ewe-appwin__pane' 'Apps you picked')"
scene foryou-empty "pane=For you&nomanifest"
expect foryou-empty "$(has '.ewe-empty__title' 'no app list yet')"
# Installed
scene installed "pane=Installed"
expect installed "document.querySelectorAll('.app-tile').length > 10"
scene installed-needs "pane=Installed&needs"
expect installed-needs "$(has '.ewe-appwin__pane' 'Needs Stremio') && document.querySelectorAll('.app-tile').length > 10"
scene installed-empty "pane=Installed&empty"
expect installed-empty "$(has '.ewe-empty__title' 'Nothing installed yet')"
scene installed-nocards "pane=Installed&nocards"
expect installed-nocards "$(has '.ewe-headerbar__subtitle' 'Apps Komble manages')"
# Updates
scene updates "pane=Updates"
expect updates "$(has '.ewe-headerbar__subtitle' 'updates available')"
scene updates-end "pane=Updates" 1280 "$end"
expect updates-end "$(has '.ewe-headerbar__subtitle' 'updates available')"
scene updates-uptodate "pane=Updates&uptodate"
expect updates-uptodate "$(has '.ewe-headerbar__subtitle' 'up to date')"
# Plugins
scene plugins "pane=Plugins"
expect plugins "$(has '.ewe-appwin__pane' 'From ewe')"
scene plugins-end "pane=Plugins" 1280 "$end"
expect plugins-end "$(has '.ewe-appwin__pane' 'From ewe')"
scene plugins-sheet-dock "pane=Plugins&options=ewe.dock"
expect plugins-sheet-dock "$(has '.ewe-sheet__title' '^Dock$')"
scene plugins-sheet-sysmon "pane=Plugins&options=ewe.sysmon"
expect plugins-sheet-sysmon "$(has '.ewe-sheet__title' '^System monitor$')"
scene plugins-add "pane=Plugins&sheet=add"
expect plugins-add "$(has '.ewe-sheet__title' '^Add plugin$')"
scene plugins-new "pane=Plugins&noplugins&sheet=new"
expect plugins-new "$(has '.ewe-sheet__title' '^New plugin$')"
scene plugins-none "pane=Plugins&noplugins" 1280 "$end"
expect plugins-none "$(has '.ewe-empty__title' 'No plugins from a git address yet')"
# Settings
scene settings "pane=Settings"
expect settings "$(has '.ewe-appwin__pane' 'Privileged helper')"
scene settings-end "pane=Settings" 1280 "$end"
expect settings-end "$(has '.ewe-appwin__pane' 'Privileged helper')"
scene settings-eepnotready "pane=Settings&eepnotready"
expect settings-eepnotready "$(has '.ewe-appwin__pane' 'Not ready')"
# Plugins + Settings, the states the first set left out (phase 2, plugins slice)
for id in acme.clock me.weather acme.notes ewe.vpn ewe.clipboard ewe.passwords ewe.media; do
  scene "plugins-sheet-${id#*.}" "pane=Plugins&options=$id"
  expect "plugins-sheet-${id#*.}" "document.querySelector('.ewe-sheet__title')"
done
scene plugins-sheet-dock-armed "pane=Plugins&options=ewe.dock" 1280 "__shot.clickText('.ewe-sheet__foot .ewe-btn', /Remove/)"
expect plugins-sheet-dock-armed "$(has '.ewe-sheet__foot' 'Remove Dock')"
scene plugins-on "pane=Plugins" 1280 "$(seg On)"
expect plugins-on "__shot.seg('On')"
scene plugins-off "pane=Plugins" 1280 "$(seg 'Not installed')"
expect plugins-off "__shot.seg('Not installed')"
scene plugins-oldewe "pane=Plugins&oldewe"
expect plugins-oldewe "$(has '.ewe-section__title' '^Installed')"
scene settings-advanced "pane=Settings" 1280 "document.querySelector('[aria-label^=Show]')?.click()" "$end"
expect settings-advanced "$(has '.ewe-appwin__pane' 'Copy manifest')"
# AUR
scene aur "pane=AUR"
expect aur "$(has '.ewe-appwin__pane' 'Read the PKGBUILD')"
scene aur-search "pane=AUR&type=code"
expect aur-search "$(has '.ewe-row__title' 'visual-studio-code-bin')"
scene aur-review "pane=AUR&type=code" 1280 "__shot.clickText('.ewe-btn', /Review PKGBUILD/)"
expect aur-review "$(has '.ewe-card__title' 'PKGBUILD of visual-studio-code-bin') && document.querySelector('pre.log')"
scene aur-review-end "pane=AUR&type=code" 1280 "__shot.clickText('.ewe-btn', /Review PKGBUILD/)" "$end"
expect aur-review-end "$(has '.ewe-card__title' 'PKGBUILD of visual-studio-code-bin') && document.querySelector('pre.log')"
# dialogs and toasts
scene wizard "dialog=wizard"
expect wizard "document.querySelector('.ewe-wizard')"
scene conflict "pane=Updates&dialog=conflict"
expect conflict "$(has '.ewe-dialog__title' 'Remove 2 packages')"
scene restart "pane=Updates&dialog=restart"
expect restart "$(has '.ewe-dialog__title' 'Restart to finish updating')"
scene toast-success "pane=Settings" 1280 "__shot.clickText('.ewe-btn', /Save settings/)"
expect toast-success "$(has '.ewe-toast' 'Saved the settings')"
scene toast-error "pane=Installed&eepfail=start" 1280 "document.querySelector('.app-tile__open:not([disabled])')?.click()"
expect toast-error "$(has '.ewe-toast' 'is not installed')"
# ops: installs, updates and removals in flight, done and failed. A state in
# flight is set the way a transaction sets it (the page's own stores, Vite's one
# module per URL); `hang` makes one command of the mock never answer (or fail)
# and keeps For you's ensureCurrent from upgrading first; the disarm of the
# app page's Remove (4 s) is put off so the armed button stays for the shot.
st="import('/src/lib/stores.js').then((m) => {"
hang() {
  local answer=${2:-}
  [ -n "$answer" ] || answer='new Promise(() => {})'
  echo "(() => { const i = window.__TAURI_INTERNALS__, inv = i.invoke; i.invoke = (c, a) => c === 'list_upgradable' ? Promise.resolve([]) : c === '$1' ? $answer : inv(c, a); return true; })()"
}
half="phase: 'downloading', downloaded: 3, total: 6"
firefox="__shot.clickText('.ewe-appcard', /Firefox/)"
scene ops-installing "" 1280 "$st m.progress.set({ 'eep:calculator': { id: 'eep:calculator', $half }, 'eep:firefox': { id: 'eep:firefox', $half } }); m.eepBusy.set({ 'eep:calculator': 'install', 'eep:firefox': 'update' }); m.toast('Updating **Firefox**. You may be asked for your password…', 'info', 600000); })"
expect ops-installing "$(has '.ewe-appcard' 'Installing… 50%') && $(has '.ewe-appcard' 'Updating… 50%') && $(has '.ewe-toast' 'Updating')"
scene ops-installing-appimage "" 1280 "$(seg AppImages)" "$st m.progress.set({ zed: { id: 'zed', phase: 'downloading', downloaded: 42, total: 100 }, kdenlive: { id: 'kdenlive', phase: 'integrating', downloaded: 0, total: 0 } }); })"
expect ops-installing-appimage "__shot.seg('AppImages') && $(has '.ewe-appcard' 'Installing… 42%') && $(has '.ewe-appcard' 'Adding to the app menu')"
scene ops-installing-repo "" 1280 "$(seg Repositories)" "$st m.setPkgBusy('gimp-help-en', true); m.toast('Installing **gimp-help-en**. You may be asked for your password…', 'info', 600000); })"
expect ops-installing-repo "__shot.seg('Repositories') && $(has '.ewe-appcard' 'Installing…') && $(has '.ewe-toast' 'gimp-help-en')"
scene ops-detail-installing "" 1280 "$(seg AppImages)" "document.querySelector('.ewe-appcard')?.click()" "$st m.progress.set({ zed: { id: 'zed', phase: 'downloading', downloaded: 42, total: 100 } }); })"
expect ops-detail-installing "$(has "$detail" 'Downloading')"
scene ops-detail-updating "" 1280 "$firefox" "$st m.progress.set({ 'eep:firefox': { id: 'eep:firefox', $half } }); m.eepBusy.set({ 'eep:firefox': 'update' }); m.toast('Updating **Firefox**. You may be asked for your password…', 'info', 600000); })"
expect ops-detail-updating "$(has "$detail" 'Updating… 50%')"
scene ops-detail-confirm "" 1280 "$firefox" "window.setTimeout = ((t) => (f, ms, ...a) => t(f, ms === 4000 ? 1e8 : ms, ...a))(window.setTimeout)" "__shot.clickText('$detail .ewe-btn', /Remove\\s*\$/)"
expect ops-detail-confirm "$(has "$detail" 'Remove Firefox')"
scene ops-detail-removing "" 1280 "$firefox" "$st m.eepBusy.set({ 'eep:firefox': 'remove' }); m.toast('Removing **Firefox**. You may be asked for your password…', 'info', 600000); })"
expect ops-detail-removing "$(has "$detail" 'Removing…') && $(has '.ewe-toast' 'Removing')"
scene ops-failed "eepfail=install" 1280 "__shot.clickText('.ewe-appcard .ewe-btn', /Install/)"
expect ops-failed "$(has '.ewe-toast' 'nix-store')"
scene ops-installed "" 1280 "__shot.clickText('.ewe-appcard .ewe-btn', /Install/)"
expect ops-installed "$(has '.ewe-toast' 'Installed')"
scene ops-restart-komble "pane=Updates" 1280 "$st m.restartNeed.set({ level: 'komble', reasons: ['komble is this app'], packages: ['komble'] }); })"
expect ops-restart-komble "$(has '.ewe-dialog__title' 'Relaunch Komble')"
scene ops-foryou-installing "pane=For you" 1280 "$(hang install_package)" "__shot.clickText('.ewe-row .ewe-btn', /Install/)"
expect ops-foryou-installing "$(has '.ewe-appwin__pane' 'Installing inkscape')"
scene ops-foryou-failed "pane=For you" 1280 "$(hang install_package "Promise.reject('error: target not found: inkscape')")" "__shot.clickText('.ewe-row .ewe-btn', /Install/)"
expect ops-foryou-failed "$(has '.ewe-appwin__pane' 'target not found')"
scene ops-needs-fixing "needs" 1280 "$stremio" "$(hang fix_app_need)" "__shot.clickText('$detail .ewe-btn', /streaming server/)"
expect ops-needs-fixing "$(has "$detail" 'Getting it')"
# narrow windows: the rail is icons below 720 px
for w in 700 560; do
  scene "narrow-$w-discover" "" "$w"
  expect "narrow-$w-discover" "${expects[discover]}"
  scene "narrow-$w-foryou" "pane=For you" "$w"
  expect "narrow-$w-foryou" "${expects[foryou]}"
  scene "narrow-$w-installed" "pane=Installed" "$w"
  expect "narrow-$w-installed" "${expects[installed]}"
  scene "narrow-$w-updates" "pane=Updates" "$w"
  expect "narrow-$w-updates" "${expects[updates]}"
  scene "narrow-$w-plugins" "pane=Plugins" "$w"
  expect "narrow-$w-plugins" "${expects[plugins]}"
  scene "narrow-$w-detail" "dialog=detail" "$w"
  expect "narrow-$w-detail" "${expects[detail]}"
done

# ── one cage session per theme ──
want=" ${MOCK_SCENES:-} "
log="$out/shots.log"; : > "$log"
fail=0
for theme in "${themes[@]}"; do
  jobs="$out/.jobs-$theme.jsonl"; : > "$jobs"
  for i in "${!names[@]}"; do
    [ -z "${MOCK_SCENES:-}" ] || [[ "$want" == *" ${names[$i]} "* ]] || continue
    url="http://127.0.0.1:$port/dev-mock.html?still&scheme=ewe-$theme${queries[$i]:+&${queries[$i]}}"
    python3 -I -c 'import json, sys, urllib.parse
url, out, width, js, expect = sys.argv[1:6]
job = {"url": url, "out": out, "width": int(width), "height": 720,
       "js": [s for s in js.split("\x1f") if s]}
checks = [expect] if expect else []
pane = urllib.parse.parse_qs(urllib.parse.urlparse(url).query).get("pane")
if pane:
    checks.insert(0, "__shot.on(%s)" % json.dumps(pane[0]))
    job["retry"] = ["__shot.nav(%s)" % json.dumps(pane[0])]
if checks:
    job["expect"] = " && ".join("(%s)" % c for c in checks)
print(json.dumps(job))' \
      "$url" "$out/${names[$i]}-$theme.png" "${widths[$i]}" "${scripts[$i]}" "${expects[${names[$i]}]:-}" >> "$jobs"
  done
  [ -s "$jobs" ] || continue
  # a shot whose state did not come (mock-shot.py says why) gets one more go
  # in a fresh session; the last word on each file is the one that counts
  for pass in 1 2; do
    rt=$(mktemp -d /tmp/ks.XXXXXX); chmod 700 "$rt"; rt_dirs+=("$rt")
    echo "shooting $(wc -l < "$jobs") scenes in $theme…" >&2
    env -i HOME="$rt" PATH=/usr/bin:/bin XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 NO_AT_BRIDGE=1 \
      XDG_CONFIG_HOME="$rt/config" XDG_DATA_HOME="$rt/data" XDG_CACHE_HOME="$rt/cache" \
      WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
      MOCK_SHOT_DEBUG="${MOCK_SHOT_DEBUG:-}" \
      dbus-run-session -- cage -- python3 -I "$repo/scripts/mock-shot.py" --jobs "$jobs" \
      ${MOCK_STILL_FOR:+--still-for "$MOCK_STILL_FOR"} \
      > "$out/.cage-$theme-$pass.log" 2>&1 || true
    grep '^{"out"' "$out/.cage-$theme-$pass.log" >> "$log" || true
    python3 -I -c 'import json, sys
failed = {json.loads(l)["out"] for l in open(sys.argv[2]) if l.startswith("{\"out\"") and not json.loads(l).get("ok")}
for l in open(sys.argv[1]):
    if json.loads(l)["out"] in failed: print(l, end="")' "$jobs" "$out/.cage-$theme-$pass.log" > "$jobs.again"
    mv "$jobs.again" "$jobs"
    [ -s "$jobs" ] || break
  done
  rm -f "$jobs"
done
python3 -I -c 'import json, sys
rows = list({r["out"]: r for r in (json.loads(l) for l in open(sys.argv[1]) if l.strip())}.values())
bad = [r for r in rows if not r.get("ok")]
loose = [r["out"] for r in rows if r.get("ok") and not r.get("settled")]
print(f"{len(rows) - len(bad)} shots in {sys.argv[2]}", file=sys.stderr)
for r in bad: print("FAILED", r["out"], r.get("error"), file=sys.stderr)
for o in loose: print("never still (last grab kept):", o, file=sys.stderr)
sys.exit(1 if bad else 0)' "$log" "$out" || fail=1
exit $fail
