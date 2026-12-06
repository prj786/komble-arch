# Komble on libewe — the port (2026-12-06)

Owner, 2026-12-06: "start doing same for sync and komble. same libewe builds".

Komble (`komble`, package `komble-arch`) leaves Tauri + WebKitGTK + Svelte and becomes a native
Rust app on **libewe** (ewe's iced 0.14 toolkit, `github.com/prj786/libewe`, RFC-014) — the way
ewe Files was ported (`ewe-apps/docs/FILES-LIBEWE.md`, shipped in ewe-apps 0.8.0-beta). The Rust
back end stays; the page (`src/App.svelte`, `src/lib/components/*.svelte`, `app.css`,
`components.css`, `tokens.css`) becomes `view` + `update`.

## The three rules of this port

1. **The design does not change.** Same layout, sizes, spacing, colours (tokens), words, icons,
   states, keys and behaviour as Komble 0.28.0-beta. The old page is the spec: `src/` at
   `v0.28.0-beta` (= origin/main `b23a337`), its stylesheets and `curated.js`. English strings are
   copied verbatim. Reference screenshots of 0.28.0 (dark + light, 1280×720, every page and state,
   plus 700 and 560 px wide) are made from the dev mock (`scripts/mock-shots.sh`, "Shots" below);
   compare the new app's shot of the same scene side by side (`scripts/side.py`) before calling a
   part done. Every look is a libewe component or a class in `app/src/view/style.rs` built from
   tokens — no raw colour, size or duration (house rule 8; `cargo ewe lint` is clean).
2. **Faster and sturdier, measured.** No web view, no IPC, no JS. Nothing blocks the UI thread:
   every back-end call is a `Task` (iced's tokio runtime: the network, pacman, eep, `ewe-conf`);
   package searches wait as the page did and only the newest answer lands; the 10 000-app AM
   catalog's grid is virtual (only the rows in view are built); app icons are fetched, decoded and
   resized on workers into a cache bounded by bytes. Measured against the installed Tauri build
   (`/usr/bin/komble`) back to back: "Measured" below.
3. **Same contracts.** Binary `komble`, app id / `StartupWMClass` `komble`, the same desktop
   entry, every launch flag, single instance, the same files on disk, the same polkit action and
   helper, the same `ewe-conf` writes. Nothing in ewe, the shell or other apps changes. The
   inventory is below; until the switch the new binary is `komble-next` so it never takes the
   installed Komble's name.

## The contract inventory (who calls Komble, what it reads and writes)

Checked 2026-12-06 with `git grep komble` in ewe, ewe-apps, ewe-settings, ewe-sync, ewe-os,
ewe-browser, ewe-companion, ewe-mobile, ewe-safe, eep, ewe-repo.

**The binary and the window**

| contract | who relies on it | the libewe app |
|---|---|---|
| `/usr/bin/komble` (package `komble-arch`) | ewe Settings (`addons.rs`, `language.rs`: checks the path exists), ewe Mobile (`adb.rs`), ewe's `warmup.sh` (pre-reads it), ewe's PKGBUILD depends, ewe-repo's publish | binary renamed `komble-next` → `komble` at the switch; PKGBUILD installs `target/release/komble` |
| Wayland app id = `StartupWMClass` = `komble` | the shell: `Globals.focusAppWindow(["komble"])`, `focusWindowByClass("komble")`, `markLaunch("komble")` (Bar, AppStore, AppChooser, Shell, IpcHub), the dock pin `komble.desktop` (`pinned-apps.json.default`) | `App::ID` = `"komble"` at the switch (libewe sets the app id from it) |
| desktop entry `komble.desktop`: `Exec=komble %F`, `Icon=komble`, `MimeType=` the three AppImage types | ewe-setup `_mime komble.desktop application/vnd.appimage …` (the default for AppImages) | unchanged file |
| one instance: a second launch hands its argv to the first, which shows its window | every caller below (they never check whether Komble runs) | libewe's single instance (`App::activate`) |
| quits when its window closes, unless a transaction is in flight (`util::Working`): the window goes, the process finishes the pacman run / build / download, and a second launch brings the window back | the bar's indicator assumes no resident Komble | phase 2 (ops): `Settings::exit_on_close = false` + `window_closed` keeps the process while `util::working()`; `activate` opens a main window when there is none |
| no tray icon, no autostart; any autostart entry an old version made is removed (`plugin-autostart` `disable()`) | the bar's indicator is the shell's own | phase 2: remove `~/.config/autostart/Komble.desktop` once at start |
| `--version` | nobody yet (the Tauri build had none) | new: libewe prints `{"ok":true,"name","product","version","toolkit"}` (house rule 5) |

**Launch flags** (public API, house rule 4; parsing lives in `komble_core::launch` for both builds)

| flag | page | callers |
|---|---|---|
| `komble` | Discover (For you while installer picks wait) | shell `openStore()`, ewe Files "Get apps…" (`misc::open_komble`), Shaun |
| `--updates` | Updates | the bar's updates indicator (`Bar.qml`), Shaun |
| `--settings` | Settings | Shaun |
| `--addons`, `--plugins` | Plugins | `Shell.openStore("addons")`, ewe Settings `open_addons`, the Welcome screen, Shaun |
| `--options=<id>`, `--options <id>` | Plugins with that plugin's sheet | ewe Settings ("Dock options"), Shaun |
| `--search=<words>`, `--search <words>` | Discover, the box filled | the shell's AppChooser, the gnome-software stand-in (`/usr/local/bin/gnome-software`, ewe.install: GTK's "Find New Applications"), the file picker's "Find an app in Komble…" (RFC-011), ewe Settings (dictionaries), ewe Mobile, Shaun |
| `--<anything else>` | ignored | `Shell.openStore(page)` forwards `--<page>` blindly |
| `komble <file.AppImage>` / `file://…` | the install wizard | the desktop entry `%F` (double-click), ewe Files "Install with Komble" (`misc::komble_install`) |
| `komble <file.pkg.tar.*>` | the AUR page's local-package installer | ewe Files |

**Files on disk** (`komble_core::ctx::Dirs` keeps Tauri's folders: identifier `io.github.komble.arch`)

| file | what |
|---|---|
| `$XDG_DATA_HOME/io.github.komble.arch/registry.json` (`appimages`), `packages.json` (`packages`) | Komble's registries; tauri-plugin-store's format, read and written by `komble_core::store` |
| `…/settings.json` | the settings: `githubToken`, `appimageDir`, `notifyUpdates`, `advancedMode`, `hintShown`, `theme` |
| `$XDG_CACHE_HOME/io.github.komble.arch/am-apps.json` (a day), `releases/` (6 h), `aur/<pkg>/`, `first-party/` | catalog, GitHub releases, AUR clones, first-party downloads |
| `…/icons/` (new) | downloaded app icons (WebKit's HTTP cache did this before); `<hash>.miss` remembers a 404 for a day |
| `~/.local/share/appimages/`, `.komble-run/<id>/`, `~/.local/share/applications/komble-<id>.desktop`, icons | AppImage installs (appimage.rs) |
| `~/.config/ewe/ewe.conf` `[apps.installed]` | written only through `ewe-conf set --no-hooks apps.installed` (rule 1), read with `ewe-conf get` |
| `$XDG_STATE_HOME/ewe/install-picks.json` | apps picked in the ewe installer (written by ewe-os' helper; Komble only removes entries) |
| `src/lib/curated.js` | the curated "Popular" list; **ewe-os copies this exact file** (`installer/scripts/sync-curated.sh`), `scripts/check-curated.mjs` validates it, the libewe app reads it at build time (`include_str!` + JSON5). It must stay at this path through the switch (or ewe-os' script moves with it) |

**Privilege, other programs, the desktop**

- polkit action `io.github.komble.arch.helper` authorises `/usr/lib/komble/komble-helper` (verbs
  `install-repo`, `install-file`, `remove`, `sysupgrade`, `sysupgrade-remove-conflicts`), run with
  `pkexec`. Unchanged; the back end builds every argv.
- `makepkg` as the user with `PACMAN_AUTH=pkexec`; `checkupdates` (never `pacman -Sy`); `expac`;
  `pacman -Qq/-Si/-Qi`; `eep` (`available`, `list`, `add`, `remove`, `update`, `updates
  --count`, `doctor`, `run`; `KOMBLE_EEP` names another); `ewe-plugin` (Plugins); `ewe-conf`
  (`KOMBLE_EWE_CONF`); `ewe-theme show` (the Tauri page's theme — the libewe runtime reads
  `theme-tokens.json`, the same generator's output, and follows it live).
- The shell: `qs ipc call updates refresh` after every transaction (`de::poke_updates`) and
  `updates working true|false` during one; never with the shell's runtime dir missing.
- Notifications: "updates are ready" (`notify.rs`, `org.freedesktop.Notifications` over zbus)
  from the 6-hourly check that runs while Komble runs (`notifyUpdates`), first 5 min after start.
- ewe-repo publishes the `komble-arch` package from this repo's GitHub releases (PKGBUILD,
  `release.yml`): the switch changes the build (cargo, no npm, no webkit2gtk/gtk3/appindicator
  depends) but not the package name.
- Dialogs the page owns: the conflict dialog (pacman's "remove Y?" → `system_upgrade_accept_removals`,
  i.e. `--ask 4` in the helper), the restart-needed dialog (`restart_state` / `restart_action`,
  "komble" = restart Komble itself — the core now answers `Ok(true)` and the app restarts), the
  AppImage install wizard, drag and drop (an `.AppImage` → wizard, a `.pkg.tar.*` → AUR page,
  anything else → the toast "Drop an .AppImage or a package file (.pkg.tar.zst) to install it.").

## Layout

```
Cargo.toml          the native workspace: crates/komble-core + app (src-tauri excluded: its own
                    lock and target, so the Tauri CLI, the PKGBUILD and CI are unchanged until the
                    switch). [patch.crates-io] iced_tiny_skia = libewe's patched copy, same rev.
crates/komble-core  komble-core: the back end, no UI toolkit. Moved out of src-tauri/src with
                    git mv (tests with them): catalog, appimage, pacman, eep, first_party, plugins,
                    de, picks, needs, registry, system, notify, util; new: ctx (folders + events),
                    store (tauri-plugin-store's files), rt (a tokio runtime when the caller has
                    none), launch (the flags, shared by both builds).
src-tauri           the Tauri build until the switch: commands.rs wraps every core function under
                    its old command name and parameters (the page invokes them); lib.rs manages
                    the Ctx (Tauri's dirs, events → app.emit).
app/                the libewe app: package and binary `komble-next` (App::ID "komble-next") until
                    the switch, then `komble`. libewe pinned by rev 60830c325c3b… (both lines).
scripts/            shot.sh, shots.sh, side.py (the new app), mock-shot.py, mock-shots.sh (the old
                    page's reference shots), measure.sh (start-up + memory of either).
```

## What is new underneath

- **The back end has no Tauri.** Every command that took `AppHandle` takes a `komble_core::Ctx`:
  `Ctx::system(emit)` resolves the same XDG folders Tauri did for `io.github.komble.arch`; events
  (`install-progress`, `install-log`, `eep-changed`, `ewe-update`) go to the callback. The Tauri
  app forwards them with `app.emit`; the libewe app puts them on a channel that a subscription
  turns into `Message::Event`.
- **The stores without the plugin.** `komble_core::store` reads and writes the
  tauri-plugin-store JSON files (pretty JSON object, one key per entry, written whole through a
  temp file + rename). Both builds share `registry.json`, `packages.json` and `settings.json`.
- **App icons natively** (`app/src/services/icons.rs`): https (the AM icon set, the curated
  list), `data:` URLs (eep's icons, PNG or SVG), files (the demo); a download semaphore (6); decode
  + Lanczos resize to the device pixels the card draws at, or resvg for SVG, on blocking workers;
  the asks travel from the view through a channel (no message per frame); the in-memory cache is
  bounded at 24 MB of pixels and never lets go of what the latest pass drew (ewe Files' lesson).
- **The curated list is curated.js**, parsed as JSON5 at first use (`model/curated.rs`): one source
  for the Tauri page, the libewe app and the ewe installer.

## Phases

| phase | what | who |
|---|---|---|
| 0 | this plan, the contract inventory, reference shots of 0.28.0 (both themes, every page and state, narrow), the measuring scripts, worktree `.wt/komble-libewe` (`feat/komble-libewe`) | agent (Opus), 2026-12-06 |
| 1 | foundation: komble-core split (Tauri build still on top of it), the libewe app skeleton `komble-next` — window, rail, Discover (search, sources, categories/repositories, Popular, the virtual grid, skeleton, every empty/error state), For you (picks, banner, missing, installed, empty states), the app page (details, release, package info, needs, links), icons, live theme, single instance, launch flags, `--version`, `--shot=` scenes, tests | agent (Opus), 2026-12-06 |
| 2 | in parallel on branches off phase 1 (the split is below, "Phase 2"): **ops** (installs, removals, updates, progress, the Working guard and window-close behaviour, toasts, the conflict and restart dialogs, notifications, shell pokes); **installed + updates**; **AUR + wizard + drops** (the PKGBUILD review, makepkg log, local packages, the AppImage wizard, drag and drop, `komble <file>`); **plugins + settings**; **words** (the catalogue: every string through `tr!`, English verbatim, Georgian drafts) | agents |
| 3 | merge, review (read-only), parity shots of every scene in both themes beside 0.28.0, measurements, PKGBUILD (cargo, no npm/webkit), CI, docs, vault | lead |
| 4 | the switch: src-tauri and the Svelte page removed (`src/lib/curated.js` stays), `app/` built as `komble` with App::ID `komble`, release — only when the owner says | lead |

## Architecture (phase 1)

### The module map (`app/src`)

```
main.rs              trace mark "main", tiny-skia unless ICED_BACKEND says otherwise, ewe::app::run
lib.rs               the modules (no catalogue yet: phase 2 "words")
app.rs               Komble (the App): Store, the page, Discover, For you, the app page (Detail),
                     icons, toasts, the launch; Message + update; route(); load(); the Ops seam;
                     shortcuts (Ctrl+1…7, Esc); subscriptions; --shot= scenes (scene_start, shot)
model/
  item.rs            Item: an app as every page knows it (kind AppImage | Pkg | Eep), built from
                     a catalog entry, a search hit, an eep app, a curated app
  store.rs           Store: the Svelte stores — catalog, eep, installed names, Komble's packages
                     and AppImages, picks, busy sets, progress, the updates count; installed(),
                     curated_installed(), twin() (eepTwins), live()
  discover.rs        Discover: query, source, category, repository, the curated chip, the merged
                     hits (eep, AppImages, packages), schedule() (the package search's pause and
                     sequence), subtitle(), placeholder()
  foryou.rs          For you: the manifest, missing/present, pick rows, the banner's words
  search.rs          fuzzy.js (a substring beats a subsequence; the name weighs 4×)
  curated.rs         curated.js as JSON5
  format.rs          formatBytes, en-US counts, stripHtml
  names.rs           names.js ("ewe + Word")
  demo.rs            dev-mock.html's answers (shots, tests)
services/
  backend.rs         Backend::Real(Ctx) | Demo; one method per question, each a Task<Reply>
  events.rs          the core's Emit → a channel → Message::Event
  icons.rs           app icons: fetch / decode / resize on workers, bounded cache, disk cache
  launch.rs          Args → Launch { route, open, shot, shot_width, shot_height }
  trace.rs           start-up marks for perf (EWE_APPS_TRACE=1)
view/
  mod.rs             the window: app_shell(rail, page), the toaster, the app page over a scrim
                     (modal_card); Layout (the window or --shot-width); glyph() (icons.js names)
  rail.rs            Sidebar.svelte
  discover.rs        Discover.svelte: header, toolbar (wraps like the CSS), Popular, the grid
  foryou.rs          ForYou.svelte
  detail.rs          AppDetail.svelte (+ AppNeeds)
  card.rs            AppCard.svelte, CuratedCard.svelte, the skeleton card
  icon.rs            AppIcon.svelte
  placeholder.rs     the pages phase 2 ports: their header and "Not in this build yet"
  style.rs           the looks app.css had and no card has (cards on surface-overlay, the tile)
```

### The Message tree

```rust
Message::Go(Page) | Shortcut(Page)   // the rail, Ctrl+1 … Ctrl+7
Message::Discover(DiscoverMsg)       // Query, Source, Category, Repo, Curated, Refresh, Retry…, Search(seq)
Message::ForYou(ForYouMsg)           // ReadAgain, DismissError
Message::Open(Box<Item>) | CloseDetail | Escape | Disarm   // the app's page
Message::Reply(Box<Reply>)           // the back end answered (services/backend.rs)
Message::Event(Event)                // the back end spoke (install-progress, eep-changed …)
Message::IconsWanted / Icon          // the icon cache
Message::Ops(Op)                     // ---- the phase-2 seam: Install, Update, Remove, Review,
                                     //      InstallPick, DismissPick, InstallMissing,
                                     //      InstallManifest, FixNeed ----
Message::Link(url) | Opened          // a homepage in the browser (ewe::desktop::open)
Message::Activated(Launch)           // a second launch
Message::Settings | Painted | Shot(ShotStep) | Rescaled | Toast
```

### How to…

- **Ask the back end.** Add a method on `Backend` returning `Task<Reply>` (Real: `Task::perform`
  over the core's async fn, or `ewe::desktop::blocking` for a sync one; Demo: the mock's answer
  from `model/demo.rs`), a `Reply` variant, its arm in `Komble::reply`. Never call the core, the
  disk or a process from `update`, `view` or `init`.
- **Run an operation** (phase 2): `Op` is the seam. Install = the core's install fn in a Task with
  the busy/progress state in `Store` (`busy_pkgs`, `eep_busy`, `progress` — the shared sets the
  page had, so a card and the app page agree), toasts as `actions.js` words them, `refresh` after.
  `install-progress` events update `Store.progress` (`Message::Event`).
- **Add a page.** A `view/<page>.rs` with `view(app, layout)`, its state in `model/`, its
  messages in an arm of `Message`, its `Page` already exists; replace its `placeholder` arm.
- **Add a look.** A libewe component first; a Komble-only look is a `Button::custom` /
  `Container::custom` in `view/style.rs` from `t.tokens()`. A pixel value a stylesheet stated is
  token arithmetic (`7.0 * s.control_md`), never a literal.
- **Test it.** `Komble::new(Backend::Demo(..), Launch::default()).with_demo_data()` builds the
  window with every answer in and no task run; `test::app(&a, &core)` for clicks and `has_text`;
  `a.shortcuts().dispatch(&key, mods, false)` for keys; `a.update(&core, msg)` for the rest.

## Shots (the recipe)

```sh
S=<scratch folder>      # holds theme-dark/ theme-light/ (XDG_CONFIG_HOMEs) ref/ new/ side/ home/
for v in dark light; do mkdir -p $S/theme-$v/quickshell
  ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v \
    --json $S/theme-$v/quickshell/theme-tokens.json --css /dev/null; done
# the old page (Komble 0.28.0) from the dev mock in WebKitGTK, headless — see mock-shots.sh
scripts/mock-shots.sh $S/ref
# the new app: every --shot scene in both themes (the eep icons from the dev mock's folder)
cargo build --profile fast -p komble-next
KOMBLE_DEMO_ICONS=.dev-mock/eep/icons scripts/shots.sh target/fast/komble-next $S
python3 -I scripts/side.py $S            # $S/side/<scene>-<theme>.png: old | new
```

`--shot=<scene>` runs the app on the dev mock's answers (`model/demo.rs`, the same data
`dev-mock.html` gives the page) and sets the scene up the way `mock-shots.sh` clicks it, 600 ms
after the start: `discover`, `discover-popular` (Code editors), `discover-search` (`editor`),
`discover-loading`, `discover-empty` (`photoshop` in AppImages), `discover-empty-all` (`0`),
`discover-repos`, `discover-aur`, `discover-eep`, `discover-eepdown`, `discover-noeep`, `detail`
(the first card), `detail-repo`, `detail-needs` (Stremio Enhanced), `foryou`, `foryou-picks`,
`foryou-picks-nomanifest`, `foryou-empty`; `narrow-700-<scene>` / `narrow-560-<scene>` lay the
root out at that width (`--shot-width`) inside cage's 1280 px output and side.py crops them.
`scripts/shot.sh` gives every run a throwaway `HOME` with `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
`XDG_STATE_HOME` under it, a private bus (`dbus-run-session`) and a short runtime dir in headless
cage — nothing reaches the owner's screen, config or session.

## Measured (phase 1, 2026-12-06)

Release build (`opt-level "s"`, fat LTO, tiny-skia at 3 — the workspace profile ewe Files uses),
headless cage (pixman), the real back end in a warm throwaway home (`$S/home`: the AM catalog
cached, 10 699 AppImages), Ewe Dark, 1280×720, `scripts/measure.sh` (one warm-up, then 7 runs,
medians; "painted" = the first frame within 2 % of the settled frame at +5 s, by `grim` polling,
16 ms resolution; PSS/RSS = the app and every process under it at +5 s). The box was shared with
two other agents' builds (load average 5–12), so the two builds were measured back to back:

|                                   | Komble 0.28.0 (Tauri + WebKitGTK, `/usr/bin/komble`) | komble-next (libewe, tiny-skia) |
| --------------------------------- | ---------------------------------------------------- | ------------------------------- |
| first frame                       | 600 ms                                               | **185 ms**                      |
| painted (the catalog grid drawn)  | 1045 ms (701 ms on a quieter run)                    | **212 ms**                      |
| PSS, total                        | 338.9 MB (komble 145 + WebKitWebProcess 177 + WebKitNetworkProcess 16) | **65 MB** (69 MB while `checkupdates` still runs) |
| RSS, total                        | 585 MB                                               | 72 MB                           |
| processes                         | 3                                                    | 1                               |

`EWE_APPS_TRACE=1` marks (ewe-apps' `scripts/perf.sh`, medians of 7): `main` 2 ms, `window` 4,
`catalog` 143 (the 10 699-entry catalog read from the cache, parsed and mapped on a worker),
`painted` 155. With the dev mock's nine apps (`--shot`), the same build holds 31 MB PSS: most of
the 65 MB is the AM catalog (every entry an `Item` of owned strings, the description twice —
raw and plain — and the feed's parse transient in glibc's per-thread arenas). Phase 3: shared
strings, one description, `malloc_trim` after the parse.

## Known differences from 0.28.0 (phase 1)

The app's doing, to settle in phase 2/3:

- Text sits 1–2 px higher in iced than in WebKit at the same line height (titles, card names); the
  Segmented control's items are ~1 px narrower each (text metrics), so the search field is ~7 px
  wider at 1280 px. A placeholder too long for its field is clipped, not ellipsized.
- Scroll areas show libewe's thin scrollbar (the Scrollbar card) while they can scroll; WebKit's
  overlay bar faded out.
- "Refreshing…" (the catalog loading) is libewe's loading button: a spinner on the button at rest;
  the page dimmed the whole button (disabled).
- The pages phase 2 ports show their header and "Not in this build yet".
- The app page's screenshots strip (`item.screenshots`) is not drawn: the AM catalog has none
  today; phase 2 can draw it with the icon service at `3 × control-2xl` tall.
- Strings are in code, not a Fluent catalogue (phase 2 "words"); Komble had no Georgian.

The ops (phase 2), against the 15 ops scenes:

- **Toasts**: no 2 px timer line (libewe draws it only on a toast with an action; the page drew
  it on every toast); the busy spinner is neutral (the page's was `accent`); one line with an
  ellipsis (the page clamped at three: a pacman log tail shows its first line). A busy toast
  ("…") goes after its time like the page's, but the dismissal is a task (`Op::ToastOut`), so a
  hover does not hold it.
- The app page's "Updating… N%" is libewe's loading button (the primary at rest with a spinner);
  the page's was a disabled primary with a spinner — the same call as phase 1's "Refreshing…".
- For you's install note (view/foryou.rs, phase 1): libewe's inline alert always has a title in
  the tone colour, so the note reads as an info-coloured title; the page's was body text in
  `text-primary`. Its banner's "Install N" looks disabled while an install runs (the page's CSS
  kept the hero button's look although it was disabled).
- The text of the conflict dialog's description wraps one word earlier (iced's text is a little
  wider than WebKit's, as in phase 1).
- Kept on purpose (sturdier, same words): a second press on an AppImage's Install while its
  release is resolved does nothing (the page started a second download); a transaction's answer
  marks the cards at once (eep's changed apps, the package) before the lists are read again;
  "Relaunch Komble" execs `komble --updates` (Tauri's restart repeated the launch's arguments);
  a window brought back by a second launch keeps the app's state and opens on Discover or the
  launch's page (the page was built anew).
- (aur + wizard + drops) "Installing…" in the wizard's footer is libewe's loading button
  (the primary fill with an on-accent spinner, "busy, not disabled" per the Button card);
  the page drew it disabled. A toast is one line with an ellipsis (libewe's Toast); the
  page clamped a long one (a makepkg failure) to three lines. In `rich_text` a span in
  Geist Mono (the signing key, `gpg --recv-keys`) is followed by ~4 px more than WebKit
  leaves. The Step indicator's 1 px lines land on a half pixel (two lighter rows). The
  PKGBUILD box shows libewe's scrollbars while it can scroll; the log text cannot be
  selected (WebKit's `pre` could). The skip-signature checkbox is drawn disabled while a
  build runs (the page disabled it but its checkbox did not look it). Geist sets a few px
  wider in iced, so the wizard's 15 px description wraps a word earlier.

## Gotchas met in phase 1

- **A strut is a child, so it takes a spacing slot.** `row![space().height(32), lead, …].spacing(12)`
  puts 12 px after the invisible strut; libewe's list row nests the content in its own row
  (`row![strut, inner]` with no spacing). Same for a group header's `control-sm` minimum.
- **CSS is border-box, iced's padding is inside the border.** The App card's 12 px padding is
  13 px from the edge in the page (1 px border + 12); a list well's 4 px is 5. Add
  `t.shape.border_1` to the padding or the content sits 1 px off and the card is 2 px too tall
  inside.
- **The eep source exists only once eep answered.** `Discover::refresh` drops a source the store
  does not offer (the page's `$: if (source === "eep" && !$eepOn) source = "all"`), so a launch or
  a scene that wants the eep source must set it after the eep reply.
- **`ewe::typography::overline` upper-cases.** Komble's group headings and the rail's headings are
  sentence case ("an overline: spaced letters, never uppercased (Georgian)"): use
  `styled(Type::Overline, …)`.
- **Inside the pane Komble's cards sit on `surface-overlay`** (`.ewe-appwin__pane .ewe-appcard`);
  libewe's `Button::Card` is `surface-raised`, the pane's own fill — `style::card()`.

- **komble-core's eep start test times itself** (`start_as` must answer in under 2 s): moved as it
  was, it failed once in ~10 workspace runs while the box was at load 12 (two other agents
  building). Not a regression; a candidate for a looser bound.

- **libewe's runtime keeps `core.window` = the first window's id after it closed.** With
  `exit_on_close` off, a window made again with `Core::open_window(WindowSpec::new(MAIN))` is not
  the main one: `core.window_size` and `compact()` stay at the old window's, and the runtime's
  raise on `activate` targets the dead id. `view::Layout::of` reads `core.windows.first()`, and
  `ops::reopen` raises the new window itself.
- **`toaster(content, …)` is `content` while no toast shows and a stack while one does**: the
  root widget changes type and iced builds the whole widget tree again (scroll offsets, focus)
  each time a toast comes or goes. The toasts are a layer of their own over a `space`
  (`view::window`). The app page's `modal_card` changes the root the same way (phase 1).
- **The demo's lists never move**: reading them again after a stand-in transaction would undo
  what it marked, so the ops skip the refresh on the demo back end (`refresh_installed`).
- **`util::working()` is one count for the process**: a test that holds `util::Working` changes it
  for every test running beside it — only one test holds it.
- **bash**: `${2:-new Promise(() => {})}` ends at the first `}`; mock-shots.sh's `hang` sets its
  default on a line of its own.
- **(phase 2, aur) A widget operation neither relayouts nor redraws.** `snap_to_end` on
  the page's scrollable (the `-end` scenes) moved the offset but the headless window kept
  the old frame until something else redrew; a no-op message after the operation
  (`Message::Painted`) makes the runtime draw it.
- **(phase 2, aur) `click_text` finds the first match.** The Step indicator says
  "Install" and "Done" too, so the wizard's footer button has an id
  (`view::wizard::PRIMARY`) and tests click that.
- **(phase 2, aur) A `drag_area` is not a window-wide drop.** With `on_drop_files` and no
  `drop_target` under the pointer it answers "no drop", and it has no hover callback;
  Komble listens to `ewe::transfer::drops()` itself (services/drop.rs).

## libewe: gaps met (no libewe change was needed for phase 1)

- `modal` takes only libewe's own `Dialog` card; the app page is a custom card (icon, meta,
  actions over a line, a scrolling body), so the app builds the same layer from `stack` +
  `opaque` + a scrim `mouse_area` + `focus::scope` (`view::modal_card`), Esc through the shortcut
  map. Candidate libewe API: `modal_with(base, Option<Element>, on_close)` with the Layer's Esc /
  outside-click / focus semantics.
- `app_card` follows the App card's newer states (Open / Update / Remove, size in the meta);
  Komble's are "Installed" badge, "Review…" for the AUR, eep "Update", "Unavailable", the
  progress label's words, the card filling its grid cell. Built app-side from libewe parts
  (`view/card.rs`); candidate: `app_card(..).width(Fill)` + a footer override.
- `side_nav`'s count badge is neutral and has no collapsed dot; Komble's is the solid accent badge
  with a dot on the icon below 720 px. Built app-side (`view/rail.rs`) from `Button::Nav`,
  `focusable`, `badge(..).tone(Accent).solid()`, `badge_dot(..).ring()`.
- `empty_state` takes a glyph name only; the "Searching…" state has a spinner in the disc (built
  app-side).
- `list_in` pads 4 px inside the border (CSS: 1 + 4) and has no row gap (CSS: 2 px); For you builds
  its well (`view/foryou.rs` `well`).
- (ops) Toast: the timer line on every timed toast, a busy toast that still times out (and pauses
  on hover), the spinner in `accent`, up to three lines. `toaster` the same widget shape with and
  without toasts.
- (ops) The runtime: a window of kind `MAIN` opened after the main one closed should become the
  main window (`core.window`, `window_size`, the raise on `activate`).
- (ops) `inline_alert` with a description and no title (For you's install note).

- (aur + wizard + drops) `inline_alert` takes its body as a string; the PGP alert (code
  spans) and the build-failure alert (a log) build the same layout app-side
  (`view::aur::alert`). Candidate: `inline_alert(..).content(element)`. `install_wizard`
  fills its parent and its footer is Back / Continue with an arrow; the floating wizard
  with Cancel / Install (a leading icon) / Done is built app-side from `step_indicator`,
  `shell::mark` and buttons. Candidates: `install_wizard(..).floating()` (content height,
  `shadow-float`) and footer actions the app gives. `file_row` always draws a remove
  button; the wizard's file (`.ewe-file`, none) is app-side. `file_drop_zone` cannot fill
  its parent's height; the window-wide zone is a container with the Dragging look
  (`style::drop_zone_over`). A loading button cannot look disabled. The Step indicator's
  lines are not snapped to whole pixels.

## Phase 2: the split

Each slice on its own branch off `feat/komble-libewe`, touching its own files; `app.rs` gets one
arm each (the seams are in: `Message::Ops`, `Page::*`, `Reply`, `Store`).

| slice | files | what |
|---|---|---|
| **ops** | `app/src/ops.rs` (new), `app.rs` (the `Op` arm, `Event`), `model/store.rs`, `view/card.rs` + `detail.rs` (progress states already drawn) | installs/updates/removals for every source through the core (repo, first-party, AUR hand-off, AppImage, eep), busy + progress, the toasts of `actions.js`/AppCard, refresh after; `install-progress`/`eep-changed`; the Working guard + window close (exit_on_close off, `activate` reopens), the 6-hourly update check + notification, the shell pokes; the conflict dialog and the restart-needed dialog (`restart_action` → re-exec); remove's two-step arm already in |
| **installed + updates** | `view/installed.rs`, `view/updates.rs`, `model/installed.rs`, `model/updates.rs` | Installed.svelte (the Applications grid with AppTile + its menu, the lists fallback, needs), InstalledLists.svelte, Updates.svelte (system upgrade, AUR rebuilds, AppImages, eep, ewe itself, first-party) |
| **aur + wizard + drops** | `view/aur.rs`, `view/wizard.rs`, `services/drop.rs` | AurInstall.svelte (search, the PKGBUILD review gate, .SRCINFO keys, the build log, the review queue, local package files), InstallWizard.svelte, drag and drop over the window (`drag_area().on_drop_files`), `komble <file>` (`Launch.open`) |
| **plugins + settings** | `view/plugins.rs`, `view/plugin_sheet.rs`, `view/settings.rs`, `model/plugins.rs`, `model/settings.rs` | Plugins.svelte + PluginRow + PluginSheet (`--options=<id>` opens its sheet), Settings.svelte (writes settings.json through `komble_core::store`, system checks, eep doctor, the manifest copy) |
| **words** | `app/i18n/en/komble.ftl`, `ka/`, `lib.rs`, every `view/*.rs` | every string through `tr!` (English verbatim, Georgian drafts marked `# TODO: native review`), the catalogue test |

Then phase 3 (lead): merge, parity shots of every scene, review, measurements, PKGBUILD + CI.

### The ops API (`app/src/ops.rs`): what the other pages call

A view sends `Message::Ops(op)`; a page's `update` arm runs one itself with
`self.op(op)` (it returns the `Task`). `Op::Then(Box::new(op), Box::new(msg))`
sends `msg` when `op` is over, whatever came of it (Updates' "check again",
`updateAll`'s next step). Every op keeps the shared busy state in `Store`, says
what the 0.28 component said in a toast and reads what changed again (the real
back end; the demo's lists never move, so a stand-in transaction leaves what it
marked).

| op | from | does (the 0.28 spec) |
|---|---|---|
| `Install(item)`, `InstallCurated(item)`, `Update(item)`, `Remove(item)` | cards, the app page | AppCard / CuratedCard / AppDetail: eep → `eepRun`; AUR → `Review`; a repository or ewe package → pacman / first-party under `busy_pkgs`; an AppImage → `installFromItem`, its `progress` the card's state; `Remove` arms first (4 s) |
| `Review(pkg)` | anything AUR | `store.aur_review = Some(pkg)` (For you also fills `store.aur_queue`), the app page closes, page = Aur. **The AUR page takes `store.aur_review` (`Option::take`) and opens that review.** |
| `Eep(EepVerb::{Install, Update, Remove, Hide}, vec![EepApp { eep, name }])` | Installed (remove / hide), Updates (eep updates) | `actions.js` `eepRun`: `eep_busy["eep:<id>"]`, the toasts, eep's words on a failure, `eep available` again |
| `RemovePackage { pkg, name }` | Installed's tiles and lists | `busy_pkgs`, "Removing **name** (pkg)…", "Removed **pkg**", the lists again |
| `RemoveAppImage { id, name }` | Installed | `store.removing` (the tile's "Removing…"), "Removed **name**" |
| `UpdateAppImage { id, name, latest }` | Updates | `progress[id]` from `install-progress`, "Updated **name** to latest" |
| `UpgradeSystem { repo, aur }` | Updates' `systemUpgradeAll` | the toast, `-Syu`, pacman's question as the conflict dialog (yes → the rerun with `--ask 4`, no → "Update canceled. Nothing was changed."), the restart dialog, then the AUR rebuilds, "System updated"; `store.upgrading` while it runs |
| `RestartState` | Updates, when it opens | `restart_state` → `store.restart_need` (Updates' alert) and the dialog, once |
| `Restart(kind)` | Updates' alert button | `restart_action`; "komble" execs the new Komble (`--updates`) once no work is in flight |
| `PokeShell` | Updates, after its check | `de::poke_shell_updates` (every privileged run pokes by itself) |
| `FixNeed { need, app, key }` | the app page, Installed's needs | `store.fixing` ("Getting it…", every fix button waits), "Done. Restart **app** to use it.", `needs(key)` again (`Reply::Needs`) |
| `InstallPick`, `DismissPick`, `InstallMissing`, `InstallManifest` | For you | ForYou.svelte's flows (`ensureCurrent` first, `install_note`, `install_error`, the picks read again) |

- **Store fields ops fills** (read them, don't keep copies): `busy_pkgs`,
  `eep_busy` ("eep:<id>" → install | update | remove | hide), `progress` (id →
  `Progress { downloaded, total, integrating, stage }`, from `install-progress`;
  `stage` is the AUR build's and first-party's), `removing` (AppImage ids),
  `fixing`, `upgrading`, `restart_need` (`Restart { level, reasons, packages }`),
  `aur_review`, `aur_queue`, `build_log` (`install-log`: package → log), `ewe_log`
  (`ewe-update` lines as Updates formatted them, the last 400).
- **Toasts**: `self.say(words, Say::Info | Success | Warning | Error, ms)` is
  stores.js `toast()`: one at a time, the close button, 5 s, 8 s for a failure, or
  `ms`; an info line ending in "…" shows the spinner and still goes after its time.
- **Events**: `Message::Event` is `ops::event` (`install-progress`, `install-log`,
  `eep-changed`, `ewe-update`).
- **Dialogs**: `view/dialogs.rs` (conflict, restart) over the window; the toasts
  over every layer, on a layer of their own (`view::window`).
- **Scenes**: `ops::scene` runs before phase 1's scenes in `shot()`; the demo's
  stand-in (`ops::fake`, `Demo { hold, fail, conflict, restart }`) answers every
  transaction with dev-mock.html's events — nothing is installed in a test or a
  shot.
### aur + wizard + drops (`komble/aur`): what it is and what the merge must know

**Files.** `view/aur.rs` (AurInstall.svelte: the page, `AurMsg`, `update`, `review()`,
`take_package()`, `event()`), `model/aur.rs` (its state; **the review gate**:
`Aur::can_build` / `start_build` — nothing builds unless a PKGBUILD is open, its text is
in and nothing else runs; the Build message is refused otherwise), `view/wizard.rs` +
`model/wizard.rs` (InstallWizard.svelte, `WizardMsg`, the drop zone layer, `open()` for a
handed-over file, `escape()`, `dropped()`), `services/drop.rs` (what a drop or a path
opens), `services/aur.rs` (the questions: AUR RPC search, PKGBUILD, .SRCINFO, AppImage
file info, Real + Demo), `services/ops_shim.rs` (**a stand-in**: the three installs this
slice starts — `aur_install`, `install_package_file`, `install_local_appimage` — as the
core runs them), `aur_shots.rs` (the scenes), `tests/aur.rs`. Shared files: one arm each
in `app.rs` (`Message::{Aur, Wizard, Drop}`, the fields `aur`, `wizard`, `drag_hover`,
the drop subscription, `Event` → `aur::event` + `wizard::event`, `Activated` / `init` →
`wizard::open(launch.open)`, Esc → `wizard::escape` first, `shot()` → `aur_shots::scene`),
`view/mod.rs` (the Aur page arm; the wizard + drop layers; **the toaster moved above
every layer**, App.svelte's `.toasts` z-index 60), `view/style.rs` (a block at the end:
`log_on_alert`, `wizard_floating`, `drop_zone_over`, `file_box`).

**Drops** come from `ewe::transfer::drops()` (enter / motion → `respond(accept Copy)` +
the zone; leave; drop → the paths), not a `drag_area`: Komble takes files anywhere in the
window, and a `drag_area` answers "no drop" outside a `drop_target` and does not tell the
app a drag hovers. Always a copy: the file stays where it was.

**Merging with ops** (`komble/ops` has `Op::Review` → `store.aur_review` /
`store.aur_queue` → `Go(Aur)`, `ops::event`, `self.say(..)`):

- Keep one review path: ops' `review()` calls `crate::view::aur::review(self, pkg,
  queue)` (`Some(queue)` from For you — the file's other missing AUR apps, or the other
  AUR picks for a pick; `None` elsewhere: a Discover review leaves the queue as it is),
  and `store.aur_review` / `store.aur_queue` go (the page keeps its queue in
  `app.aur.queue`); or keep ops' fields and have `go(Page::Aur)` take them into
  `aur::review`. This branch's guarded arms (`Op::Review`, `Op::InstallPick(_, "aur")`,
  `Op::InstallManifest(aur app)` in `Komble::op`, `aur_queue_for`) then go.
- The ops API has no op for an AUR build, a package file or a local AppImage: move
  `services/ops_shim.rs`'s three into ops as ops (`AurBuild { pkg, skip_pgp }`,
  `InstallFile(path)`, `InstallLocalAppImage { path, name, version }`), keeping the
  answers the page needs (`AurMsg::Built`, `AurMsg::LocalInstalled`,
  `WizardMsg::Installed`); the core already holds `util::Working` during each and pokes
  the shell after the privileged run, so ops' window-close behaviour covers them.
- `Message::Event`: call `aur::event` and `wizard::event` beside `ops::event` (the page's
  stage and log follow the review's package; the wizard's "Adding it to your app menu…"
  follows `install-progress` phase `integrating` for its slug).
- Toasts: `aur::{success, danger, info}` are stores.js `toast()` as ops' `say()` is;
  switch to `say` at the merge.
- `view::window` (both changed it): shell → app page → ops' dialogs → the wizard and the
  drop zone → the toasts on top.

## Status

- 2026-12-06: **phase 0 + 1** on `feat/komble-libewe`: the plan and inventory; 112 reference shots
  of 0.28.0 from the dev mock (56 scenes, both themes, 700/560 px) and the measuring scripts;
  `komble-core` (80 tests: the moved ones + ctx, store, rt, launch) with the Tauri build on top of
  it (clippy `-D warnings`, fmt); `komble-next` — window, rail, Discover, For you, the app page,
  icons, launch flags, single instance (a second `--search=` lands in the first), `--version`,
  18 `--shot=` scenes + 3 narrow ones — 26 unit + 11 UI tests, clippy `-D warnings`, fmt, the token
  lint; 42 side-by-side pairs (old | new) in both themes, every one looked at: layout, words, sizes
  and tokens match within the "Known differences". Painted in 212 ms vs 1045 ms, 65 MB PSS vs
  339 MB, back to back ("Measured"). **Next**: the phase-2 slices; nothing is pushed or released.
- 2026-12-06: **phase 2, ops** on `komble/ops` (to merge): `app/src/ops.rs` — every install,
  update and removal of the 0.28 page through komble-core (repository, first-party, the AUR
  hand-off, AppImages, eep), the busy state in `Store`, the toasts, `install-progress` /
  `install-log` / `eep-changed` / `ewe-update`, the conflict and restart dialogs
  (`view/dialogs.rs`, "Relaunch Komble" execs the new binary), remove's two presses, For you's
  flows, AppNeeds' fix, the window closing while a transaction finishes and a second launch
  bringing it back, the six-hourly check and its notification, the start's manifest mirror and
  autostart clean-up; the API the other pages call is "The ops API" above. A stand-in for the
  demo back end (`ops::fake`) sends dev-mock.html's events, so `--shot` scenes and tests run the
  real flow and nothing is installed. 17 flow tests (`tests/ops.rs`; 80 + 26 + 11 more in the
  workspace), clippy `-D warnings`, fmt, the token lint. 15 ops scenes (`ops-*`, `conflict`,
  `restart`) beside 0.28 in both themes — 13 new reference scenes in `mock-shots.sh` (the page's
  stores set as a transaction sets them) — every pair looked at: the words, states and layout
  match within "Known differences" (ops). Not run: a real transaction, the notification on a
  live bus, the relaunch (all behind the stand-in by design).
- 2026-12-06: **phase 2, installed + updates** (`komble/installed`): `model/installed.rs` +
  `view/installed.rs` — the Applications grid (AppTile: no fill at rest, the hover fill, ⋯ while
  pointed at, a click starts the app through `eep run`, "Opening…", the ⋯ / right-click menu held
  in state with `menu_at`: Open, then Remove or Hide on two presses, armed 4 s, the menu kept open
  on the armed item), what still needs something (needs.rs, the one-click fix), the search, the
  other packages (two-press Remove), "Nothing installed yet", and without eep's cards the four
  lists (InstalledLists); the lists read on open and again when `Store`'s installed sets move
  (`installed::follow` after every reply). `model/updates.rs` + `view/updates.rs` — Refresh lists /
  Check again / Update all, the restart alert, the ewe desktop group (its foot, "Update in a
  terminal…", update.sh's log), AppImages, eep apps, the system packages, pacman-contrib, the
  warnings; the check is one task; an update is a run of `Job`s one at a time (as the page awaited
  them) ending in a check; the rail's count follows the check. 16 scenes (`installed`,
  `-needs`, `-empty`, `-nocards`, `-menu`, `-menu-armed`, `-busy`, `-many` (322 tiles, scrolled to
  the end), `toast-error`, `updates`, `-end`, `-uptodate`, `-checking`, `-nocontrib`, `-restart`,
  `-busy`) + 4 narrow; 22 pairs beside 0.28.0 in both themes, all looked at. 10 unit + 28 UI tests
  (`app/tests/installed.rs`), clippy, fmt, the token lint.
  - **The ops calls** go through `app/src/ops_shim.rs` until the merge (each records itself for the
    tests, toasts "not in this build" and sends its `then`); its doc maps every call onto ops' `Op`
    (sent as `Op::Then(op, then)`). Ops has no op yet for the desktop's own steps
    (`install_first_party`, `ewe_update` + "needs-terminal" → `updates::Msg::NeedsTerminal`,
    `ewe_update_terminal`) nor `install_pacman_contrib`. State both slices keep: the restart
    (`app.updates.restart` here, ops' `store.restart_need`), an AppImage being removed
    (`installed.removing` / `store.removing`), the need being fixed (`installed.fixing` /
    `store.fixing`) — keep ops', point the views at it.
  - **Shared files touched**, each a contiguous hunk: `app.rs` (two fields, two `Message` arms,
    `go()` opens the pages, the `Reply` arm adds `installed::follow`, the `Event` arm feeds
    `Updates::event`, `UpdatesCount` adds `checked_extra()`, the scenes), `model/demo.rs`
    (`no_cards`, `up_to_date`, `fail_start`; `?uptodate` leaves eep and the count at nothing),
    `view/foryou.rs` (`group_head`, `well`, `group`, `note` are `pub(crate)`), `view/icon.rs`
    (`app_icon_on`: a hovered tile's initial steps to `surface-pressed`), the module lists.
  - **Still different**: names sort as a person reads them (case aside, numbers by value) — the
    references were shot under `LANG=C.UTF-8`, where WebKit put every capital before "ewe";
    every Komble toast is libewe's (no close button, `x-circle` for a failure; 0.28 had a close
    button, `alert-circle` and the timer line) — one helper for the lead; the ⋯ menu opens at the
    button's left (0.28: aligned at its end); the ⋯ shows on hover only, so the keyboard reaches no
    tile menu; dates read in UTC (no zone database); the Checking… button keeps its look (busy, not
    disabled).
  - **Gotchas**: a virtual list cannot live inside a page that scrolls as a whole, so long lists
    (the grid, the system packages) are blocks of rows behind iced's `sensor`
    (`view::installed::windowed`): one row height, a block more than a screen away is a space as
    tall as its rows, the first screen and a half always built (no empty first frame). A pointer
    moving back a tile sends the next tile's enter before the last one's leave: a leave clears only
    its own tile. A menu the app holds that must stay open after an item (the armed Remove)
    ignores the `on_close` that follows the item's message (`keep_menu`). `Task::batch` of
    ready answers has no order: the start's count can land after a check, so it adds what only
    the check knows. A toast's `**bold**` spans are not `has_text`'s to find.
  - **libewe, wanted**: a menu item's forced hover (the armed item); `MenuAt::Widget` aligned at
    the widget's end; a focusable's focus as state or a message (focus-within: ⋯ and the Menu
    key); a ghost button in the danger tone (built here, `view::installed::ghost_danger`); a
    virtual section inside a scrolling page; `has_text` over rich text.
- 2026-12-06: **phase 2, aur + wizard + drops** on `komble/aur` (the section above): the
  AUR page (search, the PKGBUILD review gate, .SRCINFO keys, skip-signature, the build's
  stage and log, a failed build kept on the card, the restore queue, the package-file
  installer with the portal's Browse…), the AppImage wizard (Details → Install → Done,
  eep's variant, the name check, the failure), drops over the window and `komble <file>`
  (cold start and a second launch). 29 scenes (`aur*`, `wizard*`, `drop*`, narrow 700/560
  of the page, the review, the wizard and the zone) side by side with 0.28 in dark and
  light, every pair looked at — the states the phase-0 set lacked were shot from the
  dev mock with its invoke patched in the page (scratch `p2-aur/scripts/extra_jobs.py`);
  9 UI tests (the gate, the wizard's steps, drops, `komble <file>`, the queues) + 10 unit
  tests; clippy `-D warnings`, fmt, the token lint. The real back end opened a file given
  on the command line in headless cage with logging stubs (only read-only calls ran).
  Installs go through `services/ops_shim.rs` until the merge.
- 2026-12-06: **phase 2 — plugins + settings** on `komble/plugins`: Plugins.svelte, PluginRow,
  PluginSheet (with Add plugin and New plugin) and Settings.svelte. Files: `view/plugins.rs` (the
  page, the row, the page helpers this slice shares), `view/plugin_sheet.rs` (the three sheets and
  their layer), `view/settings.rs`, `model/plugins.rs` (entries, `Call`, `update`, scenes),
  `model/plugins_demo.rs` (the dev mock's plugins and its state verbs), `model/settings.rs`;
  `app.rs` got `Message::Plugins` / `Message::Prefs`, the `plugins` / `prefs` fields and one call
  each in `go`, `route` (`--options=<id>`), `init` (settings.json + the system check), `Focused`,
  `Escape`, `subscription` and `shot()`; `view/mod.rs` the two pages and `plugin_sheet::layer`
  under the toaster. Every write is the call 0.28 made: `Call` → `plugins::execute` → komble-core
  `plugins.rs` → `ewe-plugin` (which alone writes `[plugins]` through `ewe-conf`); option changes
  settle 350 ms and are written one after another; settings.json goes through `settings::write`
  (`komble_core::store`, the six keys persist.js wrote). 17 UI tests (`tests/plugins.rs`), one end
  to end (`tests/plugins_stub.rs`: every call through komble-core against a logging `ewe-plugin`
  / `ewe-conf` in a throwaway HOME, argv compared), 7 model tests; clippy, fmt, token lint clean.
  Scenes: `plugins`, `-end`, `-none`, `-on`, `-off`, `-oldewe`, `-add`, `-new`, `-safemode`,
  `-error`, `-loading`, `-sheet-<id's last part>` (`-dock-armed`: Remove pressed once),
  `settings`, `-end`, `-eepnotready`, `-advanced`, narrow 700/560; `mock-shots.sh` got the 12
  states the first reference set lacked. 46 pairs side by side (22 scenes × 2 themes + narrow),
  every one looked at.
  - **The ops seam.** Installing a plugin from ewe (its missing packages through pacman first)
    and Settings' Install fuse2 go through `ops_shim::install_plugin` (`model/plugins.rs`) and
    `ops_shim::install_fuse2` (`model/settings.rs`): shims of the shape ops is expected to offer
    (`async fn(id) -> Result<_, String>`), calling komble-core as 0.28 did (the core holds the
    Working guard over the pacman run). Point them at `ops.rs` when it lands. `settings.saved`
    (`app.prefs.saved`) is what the file holds: `appimage_dir`, `notify_updates` and the token
    for ops; saving also sets `app.github_token`.
  - **Differences left**: the sheet does not slide in (libewe's `with_sheet` does, but its header
    has no lead tile or subtitle, so the card and its layer are built here); a click a control
    takes (the filter, a header button) leaves a sheet open, where bits-ui closed it on any press
    outside; an option's pick shows at once (0.28 waited for the re-read); a typed number or text
    is written on Enter or when its sheet closes or switches (0.28: on blur — iced has no blur);
    a colour option's swatch opens a popover with its `#rrggbb` (WebKit opened GTK's chooser); the
    filter applies at once (0.28's applied at the next re-read: `keep` closed over `show`, a
    Svelte reactivity slip — the "plugins-on/-off" references show it unfiltered); New plugin's
    "Created …" toast stays (0.28 replaced it at once with "Done"); Show advanced options keeps
    the fields' unsaved edits (0.28's store re-sync dropped them); switches have no accessible
    name; the Kinds checkboxes wrap to a third line at 400 px (each label ~1 px wider); ⋯ buttons
    carry libewe's tooltip.
  - **Gotchas**: `switch(..).label(..)` draws a visible label beside the switch. A toast's
    `**bold**` parts are spans `ui.has_text` cannot find as one text (this slice keeps its last
    words in `plugins.said` for tests). In a scene, `listed.chain(Task::future(pause).then(
    snap_to_end))` never scrolled; a `Task::batch` with its own pause does (`plugins::to_end`).
    The sheet card needs `opaque`, or a click on its empty body falls through to the row under
    it (a stack levitates the cursor only over an interactive child); the outside-close is a
    `mouse_area` around the window, which fires only when no control took the press. The
    token lint reads `// ewe-lint: allow (` as a rule list: give the reason after a dash. A test
    running core calls: make the async fn public and `komble_core::rt::block_on` it, with the
    stub at `$HOME/.config/quickshell/../../bin/<tool>` (komble-core's `ewe_bin`) asserted
    before the first call — otherwise `/usr/bin/ewe-plugin`, the real one, runs.
  - **libewe**: `sheet(..)` with a `lead(..)` and `subtitle(..)` (and rows outside that switch it
    without the outside-click closing it) would replace `plugin_sheet::card` and its layer;
    `switch(..)` with an accessible name only; a ghost danger button (Remove at rest: built with
    `Button::custom`); a colour field (`#rrggbb`, swatch, picker); a full-width button with its
    label at the start (`.folder-btn`); `text_field(..).on_blur(..)`.
