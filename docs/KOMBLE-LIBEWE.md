# Komble on libewe — the port (2026-12-06)

Owner, 2026-12-06: "start doing same for sync and komble. same libewe builds".

**Switched in 0.29.0-beta (2026-12-07):** `komble` is the libewe app; src-tauri and the Svelte
page are gone (their last commit is the tag `tauri-final`). The sections below are the port's
record; "Status" has the switch.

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
   inventory is below; until the switch the new binary was `komble-next` so it never took the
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
app/                the libewe app: package and binary `komble` (App::ID "komble"; it was
                    `komble-next` until the switch). libewe pinned by rev (both lines + the
                    workspace's iced_tiny_skia patch): b5d53c629f1a… since the switch.
scripts/            shot.sh, shots.sh, side.py, measure.sh (start-up + memory of any build);
                    mock-shot.py and mock-shots.sh (the Tauri page's reference shots) went with
                    the page — at `tauri-final`. src-tauri (the Tauri build) went at the switch.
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
| 3 | merge (`int/komble-phase2`): the four slices in one app, one ops for every page, parity shots of every scene in both themes beside 0.28.0, flows across pages, measurements, the switch checklist ("Phase 4"); PKGBUILD + CI wait for the switch | lead (Opus), 2026-12-06 |
| 4 | the switch: src-tauri and the Svelte page removed (`src/lib/curated.js` stays), `app/` built as `komble` with App::ID `komble`, release — owner 2026-12-07: "Switch Komble over and release it" | lead, 2026-12-07 (0.29.0-beta) |

## Architecture (merged, phase 3)

### The module map (`app/src`)

```
main.rs              trace mark "main", tiny-skia unless ICED_BACKEND says otherwise, ewe::app::run
lib.rs               the modules (no catalogue yet: phase 2 "words")
app.rs               Komble (the App): Store, the page, every page's state, the app page (Detail),
                     icons, toasts, the launch; Message + update; route(); go(); load();
                     shortcuts (Ctrl+1…7, Esc); subscriptions; --shot= scenes (scene_start, shot)
ops.rs               every install, update and removal (the ops API below), the toasts (say),
                     the dialogs' state, the window's life, the six-hourly check, the stand-in
aur_shots.rs         the AUR page's, the wizard's and the drops' --shot scenes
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
  installed.rs       Installed + InstalledLists: the lists, the tiles, the menu, the needs
  updates.rs         Updates: the check, the run of Jobs (one at a time, through ops), the log
  aur.rs             the AUR page's state; the review gate (can_build / start_build)
  wizard.rs          the AppImage wizard's state
  plugins.rs         Plugins + the sheets: entries, the ewe-plugin calls (Call → execute)
  plugins_demo.rs    the dev mock's plugins and its state verbs
  settings.rs        Settings: settings.json (Prefs; `prefs.saved` is what ops reads), checks
services/
  backend.rs         Backend::Real(Ctx) | Demo; one method per question, each a Task<Reply>
  aur.rs             the AUR page's and the wizard's questions (search, PKGBUILD, .SRCINFO, file)
  drop.rs            what a drop or a path opens; the window-wide drop subscription
  events.rs          the core's Emit → a channel → Message::Event
  icons.rs           app icons: fetch / decode / resize on workers, bounded cache, disk cache
  launch.rs          Args → Launch { route, open, shot, shot_width, shot_height }
  trace.rs           start-up marks for perf (EWE_APPS_TRACE=1)
  trim.rs            malloc_trim after the catalog's read (the freed parse goes back)
view/
  mod.rs             the window and its layers: app_shell(rail, page) → the app page (modal_card)
                     → ops' dialogs → the wizard + drop zone → the plugin sheet → the toasts;
                     the root sized to --shot-width/height; Layout; glyph() (icons.js names)
  parts.rs           every page's parts: page / page_with, group, group_of, group_head, well, note
  rail.rs            Sidebar.svelte
  discover.rs        Discover.svelte: header, toolbar (wraps like the CSS), Popular, the grid
  foryou.rs          ForYou.svelte
  detail.rs          AppDetail.svelte (+ AppNeeds)
  card.rs            AppCard.svelte, CuratedCard.svelte, the skeleton card
  icon.rs            AppIcon.svelte
  installed.rs       Installed.svelte, AppTile, InstalledLists.svelte; windowed blocks
  updates.rs         Updates.svelte
  aur.rs             AurInstall.svelte (AurMsg, update, review(), take_package(), event())
  wizard.rs          InstallWizard.svelte, the drop zone (WizardMsg, open(), dropped(), layers())
  plugins.rs         Plugins.svelte + PluginRow
  plugin_sheet.rs    PluginSheet, Add plugin, New plugin (their layer)
  settings.rs        Settings.svelte
  dialogs.rs         ConflictDialog, RestartDialog (ops' dialog)
  style.rs           the looks app.css had and no card has (cards on surface-overlay, the tile,
                     the log, the floating wizard, the drop zone, the file box)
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
Message::Ops(Op)                     // every install, update and removal (ops.rs, the table below)
Message::Installed(installed::Msg) | Updates(updates::Msg)
Message::Aur(AurMsg) | Wizard(WizardMsg) | Drop(DropEvent)
Message::Plugins(plugins::Msg) | Prefs(settings::Msg)
Message::Link(url) | Opened          // a homepage in the browser (ewe::desktop::open)
Message::Activated(Launch)           // a second launch (its route, its file)
Message::Painted | Shot(ShotStep) | Rescaled | Toast | Focused
```

### How to…

- **Ask the back end.** Add a method on `Backend` returning `Task<Reply>` (Real: `Task::perform`
  over the core's async fn, or `ewe::desktop::blocking` for a sync one; Demo: the mock's answer
  from `model/demo.rs`), a `Reply` variant, its arm in `Komble::reply`. Never call the core, the
  disk or a process from `update`, `view` or `init`.
- **Run an operation**: `app.op(Op::…)` (or `Op::Then(op, msg)` for a step that must hear when
  it is over); never the core's transaction from a page. "The ops API" below lists them; a new
  one is an `Op` variant, a `Job` (`real()` = komble-core, `fake()` = the stand-in), and a `Done`
  arm — a page's own answer goes back through `Back`.
- **Say something**: `app.say(words, Say::…, ms)` — the one toast helper (it returns a `Task`:
  keep it; a "…" line's timeout is that task).
- **Add a page part**: `view/parts.rs` first (the reading column, a group, its well).
- **Add a look.** A libewe component first; a Komble-only look is a `Button::custom` /
  `Container::custom` in `view/style.rs` from `t.tokens()`. A pixel value a stylesheet stated is
  token arithmetic (`7.0 * s.control_md`), never a literal.
- **Test it.** `Komble::new(Backend::Demo(..), Launch::default()).with_demo_data()` builds the
  window with every answer in and no task run; `test::app(&a, &core)` for clicks and `has_text`;
  `a.shortcuts().dispatch(&key, mods, false)` for keys; `a.update(&core, msg)` for the rest;
  `a.ops.take_asked()` is what was asked of ops, `a.ops.said` the last toast's words. A flow
  across pages: `tests/flows.rs`' `Runner` drives every task `update` returns (iced's task
  streams on a tokio runtime), so the demo's stand-in answers as the window would see it.

## Shots (the recipe)

```sh
S=<scratch folder>      # holds theme-dark/ theme-light/ (XDG_CONFIG_HOMEs) ref/ new/ side/ home/
for v in dark light; do mkdir -p $S/theme-$v/quickshell
  ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v \
    --json $S/theme-$v/quickshell/theme-tokens.json --css /dev/null; done
# the old page (Komble 0.28.0) from the dev mock in WebKitGTK, headless — mock-shots.sh at
# the tag `tauri-final` (since the switch: an older build's shots.sh output as ref/ instead)
scripts/mock-shots.sh $S/ref
# the app: every --shot scene in both themes (the eep icons from the dev mock's folder)
cargo build --profile fast -p komble
KOMBLE_DEMO_ICONS=.dev-mock/eep/icons scripts/shots.sh target/fast/komble $S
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

Since the merge `scripts/shots.sh` with no scene list shoots all 115 scenes (phase 1's, then
plugins/settings, the ops', Installed/Updates', the AUR page's, the wizard's and the drops'; ~8
minutes). The references are the union of the phase-0 set and each slice's extra states
(`mock-shots.sh` with the page's stores set as the slice's scene sets them): in phase 3 they sat
in `scratchpad/komble-port/ref` + `p2-*/ref*`, merged into `p3/ref`. A merge can be checked
against each slice's own shots before looking at the references: a scene that is pixel-identical
to its slice's shot carries the slice's review over (phase 3's `vs_slices.py` in the scratch
folder).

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
raw and plain — and the feed's parse transient in glibc's per-thread arenas). Phase 3 took the
easy part (moved strings, one description, `malloc_trim`, two arenas): "Measured (phase 3)".

## Measured (phase 3, the merged app, 2026-12-06)

The same method as phase 1 (`scripts/measure.sh`: release build, headless cage, Ewe Dark,
1280×720, one warm-up + 7 runs, medians, PSS/RSS of the app and every process under it at +5 s),
back to back with the installed 0.28.0 in one quiet window (load average 1.2–2.4, one other
agent on the box). "Real" is the real back end in a throwaway home with the AM catalogue cached
(10 711 AppImages, a day fresh) and logging stubs: `PERF_STUBS` on PATH (pacman's and eep's
read-only verbs pass, every other verb and pkexec, sudo, makepkg, git, qs, notify-send, xdg-open
refused) and the home's `bin/ewe-conf`, `bin/ewe-plugin` (komble-core's own lookup). "Mock" is
`--shot=discover` (the dev mock's nine apps). "After every page": the window at +6 s, then
Ctrl+2 … Ctrl+7, Ctrl+1 through `wtype`, 3 s a page, PSS 2 s after the last (3 runs, median).

|                                   | Komble 0.28.0 (`/usr/bin/komble`) | komble-next, merged | komble-next, final |
| --------------------------------- | --------------------------------- | ------------------- | ------------------ |
| first frame (real)                | 471 ms                            | 149 ms              | **149 ms**         |
| painted, the catalog drawn (real) | 717 ms                            | 166 ms              | **165 ms**         |
| PSS at +5 s (real)                | 389.8 MB (komble 155.6 + WebKitWebProcess 213.6 + WebKitNetworkProcess 20.6) | 65.8 MB | **57.9 MB** |
| RSS at +5 s (real)                | 581.4 MB                          | 72.7 MB             | **64.7 MB**        |
| PSS at +5 s (mock)                | —                                 | 23.6 MB             | **23.6 MB**        |
| PSS after every page (real)       | 465.8 MB (454–495)                | —                   | **71.5 MB** (69.6–73.9) |
| processes                         | 3                                 | 1                   | 1                  |

"Final" is the merged app with the catalogue's easy wins (phase 3): each `Item` moves the
core's strings instead of cloning them; an AM description is kept once (81 of 10 711 carry
markup); `malloc_trim(0)` after the read; two malloc arenas (`mallopt(M_ARENA_MAX, 2)` in
`main`). An `smaps` of a run before the arena limit (69 MB) had ~14 MB of the binary's pages,
~7 MB of softbuffer (the window's pixels, two buffers), ~0.5 MB of fonts and ~47 MB of heap and
arenas; the final 58 MB leaves ~36 MB there: the catalogue's ~10 MB of `Item`s and strings, the
rest the parse's and the workers' leftovers. The next steps, not easy wins: a smaller `Item` for AM entries (most of its 19
strings are empty for them), a compact copy of the catalogue after its parse.

## Known differences from 0.28.0 (final, after the merge)

Every scene of every slice (115, both themes, the 700/560 px ones) was shot from the merged build
and looked at beside 0.28.0; what is left is below. None is a missing feature or wrong words.

**Text and metrics** (iced + cosmic-text against WebKit)

- Text sits 1–2 px higher at the same line height (titles, card names); Geist sets a few px wider,
  so a long line wraps a word earlier (the conflict dialog's and the wizard's descriptions); a Geist
  Mono span in rich text (the signing key) is followed by ~4 px more; the Segmented control's
  items are ~1 px narrower (the search field ~7 px wider at 1280 px). A placeholder too long for
  its field is clipped, not ellipsized.
- Installed sorts names as a person reads them (case aside, numbers by value); the references
  were shot under `LANG=C.UTF-8`, where WebKit put every capital before "ewe". Dates read in UTC.

**Controls**

- Scroll areas (the PKGBUILD box too) show libewe's thin scrollbar while they can scroll;
  WebKit's overlay bar faded out. The build log cannot be selected (WebKit's `pre` could).
- A button at work is libewe's loading button, "busy, not disabled": Refreshing…, the app page's
  Updating… N%, the wizard's Installing…, Updates' Checking… and Update all's Updating…; the page
  drew them disabled. For you's banner "Install N" looks disabled while an install runs (the
  page kept the hero look). The skip-signature checkbox looks disabled while a build runs.
- The Step indicator's 1 px lines land on a half pixel (two lighter rows).
- Installed: the ⋯ menu opens at the button's left (0.28: aligned at its end); the ⋯ shows on
  hover only, so the keyboard reaches no tile menu. Plugins' switches have no accessible name; ⋯
  buttons carry libewe's tooltip.
- The app page's screenshots strip is not drawn (the AM catalog has none today).

**Toasts** — one helper for every page (`Komble::say`: stores.js `toast()`, the close button,
`alert-circle` for a failure, 5 s / 8 s / its own time):

- no 2 px timer line (libewe draws it only on a toast with an action); the busy spinner is
  neutral (0.28: accent); one line with an ellipsis (0.28 clamped a makepkg or pacman failure to
  three lines); a busy "…" toast goes after its time through a task, so a hover does not hold it.

**Plugins and Settings**

- The sheet does not slide in (built app-side: libewe's sheet has no lead tile or subtitle); a
  click a control takes (the filter, a header button) leaves a sheet open, where bits-ui closed
  it on any press outside; an option's pick shows at once (0.28 waited for the re-read); a typed
  number or text is written on Enter or when its sheet closes or switches (0.28: on blur); a
  colour option's swatch opens a popover with its `#rrggbb` (WebKit opened GTK's chooser); New
  plugin's "Created …" toast stays (0.28 replaced it at once with "Done"); Show advanced options
  keeps the fields' unsaved edits; the Kinds checkboxes wrap to a third line at 400 px.
- For you's install note is libewe's inline alert (its title in the tone colour; 0.28: body
  text).

**Kept on purpose** (sturdier, same words)

- A second press on an AppImage's Install while its release resolves does nothing (0.28 started
  a second download); a transaction's answer marks the cards at once before the lists are read
  again; "Relaunch Komble" execs `komble --updates`; a window brought back by a second launch
  keeps the app's state and opens on Discover or the launch's page; a page chosen again from the
  rail stays as it is (0.28's `$route` did not mount it again) — Installed and Updates included;
  an AppImage's Update in Updates turns into "Updating…" at the press (0.28 kept the button live
  until the first progress — seconds, a second press started a second download); Installed's
  list rows say "Removing…" while their removal runs and Settings' Install fuse2 waits while
  pacman runs (0.28 left them pressable);
  a failed desktop step in Updates drops the desktop's other steps (0.28's one `try`); Plugins'
  filter applies at once (0.28's applied at the next re-read, a Svelte reactivity slip).
- Strings are in code, not a Fluent catalogue (the "words" slice did not run); Komble had no
  Georgian.

## Gotchas (phases 1–3)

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

- **(phase 3) libewe's `modal` layer fills what it is given, dialog or none.** Sizing only the
  shell for `--shot-width` left every layer above it (the wizard, the drop zone) spread over
  cage's 1280 px after the merge; `view::window` sizes the whole root last.
- **(phase 3) One scroll-to-end for scenes** (`plugins::to_end`): the pause, the snap, then a
  no-op message, or the headless window keeps the unscrolled frame (plugins-none, settings-end).
- **(phase 3) komble-core never looks up `ewe-conf`, `ewe-plugin` or `ewe-theme` on PATH**:
  `$HOME/.config/quickshell/../../bin/<tool>` first, then `/usr/bin`. Logging stubs on PATH do
  not catch them — a measuring or test home needs them in its own `bin/`
  (`scripts/measure.sh`'s `PERF_STUBS` covers the PATH ones: pacman, eep, makepkg, git, …).
- **(phase 3) `say()` returns the busy toast's timeout task**: batch it beside the next step,
  never `chain` after it (the step would wait 5 s).
- **(phase 3) Flows need the tasks run**: `ewe::test` runs none, so an `Op::Then`'s message or a
  stand-in's events never come unless the test sends them; `tests/flows.rs`' `Runner` drives
  them (`iced_runtime::task::into_stream`). A stand-in held halfway (`Demo::hold`) keeps
  `util::working()` true until the runner is dropped.
- **(phase 3) Installed reads the demo's lists, which never move**: after a stand-in install,
  opening Installed sets `store.appimages` back to the demo's list; a flow test hands Installed
  the back end's answer itself.
- **(phase 3 review) A job is not "working" until its future runs**: komble-core's
  `util::Working` begins inside the core fn, after the task's first poll, and a run's next step
  starts only when its `then` message is handled — between the two nothing is working. A
  windowless Komble that asked `util::working()` alone quit in that gap (the rest of Update
  all never ran, or a pkexec'd pacman was orphaned on its prompt). Count jobs from the op
  (`ops.inflight`) and ask the pages whether a run is under way (`ops::may_exit`).
- **(phase 3 review) `exec` in place does not free the single-instance name at once**: the
  bus drops the old connection's name only when it notices the closed socket; a relaunched
  Komble that claims it first forwards its arguments to nobody and runs without being the one
  instance. The new process waits for the name (`KOMBLE_RELAUNCHED`, `ops::after_relaunch`,
  3 s at most); the bus-name rule is copied from libewe's `single.rs`.
- **(phase 3 review) A button that starts a transaction must read the state the op guards
  on**, and the op must guard anyway: an install-progress event can be seconds away (a GitHub
  resolve) and a keyboard press or a stale frame can still deliver a second message.
- **(phase 3) The hooks of this box** stop a Bash call that holds `rm -rf`, `kill` or
  `git checkout --`, even inside a heredoc: write scripts with the editor, move with `mv`, undo
  with `git apply -R` of a saved patch.

## libewe: what Komble needed and built app-side (deduplicated, phases 1–3)

No libewe change was made; the build patches libewe locally with the menu-row centring fix
(`.wt/libewe-fix`, `.cargo/config.toml`, never committed) — it must land in libewe main and the
app's pin move to it before the switch. Candidates, most useful first:

1. **A custom card in the modal Layer** (`modal_with(base, Option<Element>, on_close)` with the
   Layer's Esc / outside-click / focus): the app page (`view::modal_card`) and the floating
   wizard build it from `stack` + `opaque` + a scrim. And the Layer's size = its base's (it
   fills today, see the gotcha).
2. **Toast**: the timer line on every timed toast; a busy toast that times out (and pauses on
   hover); the spinner in `accent`; up to three lines; `toaster` the same widget shape with and
   without toasts (today the root changes type, so the window's state is rebuilt).
3. **The runtime**: a window of kind `MAIN` opened after the main one closed becomes the main
   window (`core.window`, `window_size`, the raise on `activate`).
4. **`inline_alert`**: a description without a title (For you's note) and `.content(element)`
   (the PGP alert with code spans, a build log).
5. **Sheet** with `lead(..)` and `subtitle(..)`, rows outside it that switch it without the
   outside-click closing it (`plugin_sheet::card` and its layer).
6. **Install wizard** `floating()` (content height, `shadow-float`) with the app's footer actions;
   `file_row` without a remove button; `file_drop_zone` that fills its parent; a window-wide drop
   with a hover callback (`drag_area` answers "no drop" outside a `drop_target`; Komble listens
   to `transfer::drops()`); Step indicator lines snapped to whole pixels.
7. **Buttons**: a ghost button in the danger tone (Installed, Plugins); a loading button that can
   look disabled; a full-width button with its label at the start (`.folder-btn`).
8. **Menu**: an item's forced hover (the armed Remove); `MenuAt::Widget` aligned at the widget's
   end. **Focus**: a focusable's focus as state or a message (focus-within: ⋯ and the Menu key).
9. **Fields**: `text_field(..).on_blur(..)`; a colour field (`#rrggbb`, swatch, picker);
   `switch(..)` with an accessible name only (`.label` draws a visible one).
10. **Lists**: a virtual section inside a page that scrolls as a whole (Installed windows its
    blocks behind `sensor`); `list_in` with the `.ewe-list` inset (1 + 4 px) and a 2 px row gap
    (`view::parts::well`).
11. **Cards and badges**: `app_card(..).width(Fill)` with a footer override (Komble's states);
    `side_nav`'s count as a solid accent badge with a dot below 720 px; `empty_state` with a
    spinner in the disc ("Searching…", "Reading your plugins…").
12. **Widget operations that redraw** (`snap_to_end` today needs a no-op message after it).
13. **Single instance**: the bus-name rule as API (`ewe::app::bus_name(id)`) and a relaunch
    that releases the name before `exec` (or a claim that waits for a dying owner): Komble
    copies the rule and polls `NameHasOwner` after a relaunch (`ops::after_relaunch`).
14. **test-utils**: `has_text` over rich text (a toast's `**bold**` spans); a task runner (what
    `tests/flows.rs` builds on `iced_runtime`); `click_text` with an index or a scope (the
    Step indicator says "Install" too).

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
| `Review(pkg)` | anything AUR | the one review path: `view::aur::review(app, pkg, queue)` — the app page closes, the AUR page opens the PKGBUILD; from For you the file's other missing AUR apps (or the other AUR picks, for a pick) queue behind it (`app.aur.queue`), elsewhere the queue stays |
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
| `InstallFirstParty { pkg, latest }`, `UpdateEwe`, `UpdateEweInTerminal` | Updates' desktop steps | "Updating **ewe Settings** to x…" → "Updated …"; "Updating the ewe desktop…" (`ewe_update`, its `ewe-update` lines Updates' log) → "…The shell restarts by itself."; "needs-terminal" → the 7 s warning and `updates::Msg::DesktopFailed(true)`; any failed desktop step → `DesktopFailed(false)` (the desktop's other steps go, as updateDesktop's one `try`) |
| `InstallPacmanContrib` | Updates | "Installing **pacman-contrib**…", then "…Checking for system updates…" |
| `InstallFuse2` | Settings' system check | `install_fuse2`; the answer is `settings::Msg::FuseDone` |
| `AurBuild { pkg, skip_pgp }`, `InstallFile(path)` | the AUR page (only after the review gate) | `aur_install` / `install_package_file`; the answers are `AurMsg::Built` / `AurMsg::LocalInstalled` |
| `InstallLocalAppImage { path, name, version }` | the wizard | `install_local_appimage` into `prefs.saved.appimage_dir`; the answer is `WizardMsg::Installed` |
| `InstallPlugin { id, ok }` | Plugins' Install | `plugin_install` (its missing packages through pacman first); the answer is `plugins::Msg::Ran { ok, .. }` (the demo answers from Plugins' own copy) |

- **Store fields ops fills** (read them, don't keep copies): `busy_pkgs`,
  `eep_busy` ("eep:<id>" → install | update | remove | hide), `progress` (id →
  `Progress { downloaded, total, integrating, stage }`, from `install-progress`;
  `stage` is the AUR build's and first-party's), `removing` (AppImage ids),
  `fixing`, `upgrading`, `restart_need` (`Restart { level, reasons, packages }`;
  Updates' alert reads it). The pages keep no copy: Installed's `removing` / `fixing`,
  Updates' `restart` and its own `restart_state` read, ops' `aur_review` / `aur_queue` /
  `build_log` / `ewe_log` went at the merge (the AUR page keeps the open review's log and
  queue, Updates update.sh's lines).
- **Settings** a transaction needs (the GitHub token, the AppImage folder, the update
  notification) are `app.prefs.saved` — settings.json as read at the start and saved;
  no op reads the file again.
- **Toasts**: `self.say(words, Say::Info | Success | Warning | Error, ms)` is
  stores.js `toast()` for every page: one at a time, the close button, `alert-circle` for
  a failure, 5 s, 8 s for a failure, or `ms`; an info line ending in "…" shows the
  spinner and still goes after its time (the returned `Task`). `ops.said` keeps the last
  words (tests: a toast's `**bold**` spans are not one text to `has_text`).
- **Events**: `Message::Event` goes to `Updates::event` (`ewe-update`), `aur::event`
  (the review's stage and `install-log`), `wizard::event` (`integrating`) and
  `ops::event` (`install-progress` → `store.progress`, `eep-changed`).
- **What was asked**: `ops.asked`, the last 32 page-facing ops as one line each
  ("remove_package yt-dlp", "eep Update firefox,libreoffice") — the tests' view.
- **One transaction per app at a time**: an op on something already at work starts nothing
  and sends its `then` at once (a run goes on): `appimage_busy(id)` (`ops.starting` — asked
  for, its release still resolving — `progress`, `removing`) for AppImage installs, updates
  and removals; `busy_pkgs` for package removals, first-party updates and the one-click fixes
  (`fuse2`, `pacman-contrib`); For you's AppImage picks share `starting` with Discover;
  `eep_busy` per eep app (a batch drops the busy ones);
  `store.upgrading` for `-Syu`; `starting` `plugin:<id>` for a plugin. The buttons read the
  same state (Updates' AppImage row is "Updating…" from the press, Installed's list rows say
  "Removing…", Settings' Install fuse2 waits).
- **The process's life**: `ops.inflight` counts jobs from `job()` to their `Done` (a job is
  not yet in komble-core's `Working` until its future is first polled), and `ops::may_exit`
  lets a windowless Komble quit only with nothing in flight and no run with a step to come
  (Updates' queue, For you, an upgrade, a build, the wizard, a plugin command, a fix).
- **Chained ops**: `Op::Then` inside an `Op::Then` sends both messages, its own first
  (`Op::Send`).
- **Settings** (again): until Settings' read of settings.json lands (`prefs.loaded`), a
  transaction reads the file itself (`Knobs::from_file`).
- **Dialogs**: `view/dialogs.rs` (conflict, restart) over the window; the toasts
  over every layer, on a layer of their own (`view::window`).
- **Scenes**: `ops::scene` runs before phase 1's scenes in `shot()`; the demo's
  stand-in (`ops::fake`, `Demo { hold, fail, conflict, restart }`) answers every
  transaction with dev-mock.html's events — nothing is installed in a test or a
  shot.

### aur + wizard + drops (`komble/aur`): what it is and what the merge must know (done in phase 3)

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
app a drag hovers. The drop is answered as a copy (the dragging app never deletes its source);
after it, `pacman -U` reads a package file and the wizard copies an AppImage into the AppImage
folder — except with eep ready, where `eep add` moves it into Applications, as 0.28 did (the
wizard's words say so).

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

## Phase 4: the switch — what changes (done 2026-12-07, 0.29.0-beta)

The merged app is `komble-next` beside the Tauri build. The switch makes it `komble` in the
same package (`komble-arch`), with the same contracts (the inventory above). In order:

**Before**

1. libewe main gets the menu-row centring fix this build takes from `.wt/libewe-fix`
   (`.cargo/config.toml`, local only, never committed); `app/Cargo.toml` (both lines) and the
   workspace `[patch.crates-io] iced_tiny_skia` move to that rev, `Cargo.lock` with them.
2. ~~A real pass on a throwaway VM~~ **done 2026-12-06** (Status): everything passed against the
   real back end but a dropped AppImage (only `komble <file>` ran) and `registry.json` (with eep
   present no AppImage goes there). Merge `komble/vm-fixes` into the switch branch.
2a. **ewe must depend on `fakeroot`** (and the ISO's `packages/common.list` list it):
   `checkupdates` aborts without it, so on an install without base-devel Komble's Updates, the
   bar's count (`updates-check.sh`) and the Welcome screen say "up to date" with updates pending.
   Komble's PKGBUILD has it since `komble/vm-fixes`; ewe's does not yet.
2b. On the VM after the switch: a fresh install's Updates shows a non-zero count.
3. Optional first: the "words" slice (Fluent catalogue, Georgian drafts).

**The package** (`PKGBUILD`)

- `build()`: `cargo build --release --locked -p komble` from the workspace root — no `npm ci`,
  no Tauri CLI (the "Build through the Tauri CLI" comment goes). Keep `options=(!lto !debug)`
  (ring's assembly under makepkg's C LTO; Rust LTO stays in `[profile.release]`).
- `package()`: `install -Dm755 target/release/komble "$pkgdir/usr/bin/komble"`; the helper, the
  polkit policy and `packaging/komble.desktop` as they are. The PNG icons come from
  `src-tauri/icons/{32,64,128,256}x*.png` today: move them to `packaging/icons/` first.
- `depends`: drop `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator` (no tray since the
  contract says none); add `wayland` and `libxkbcommon` (winit opens them with dlopen, as ewe
  Files' PKGBUILD lists them); keep `polkit`, `pacman`; `optdepends` unchanged.
- `makedepends`: `rust cargo git` (libewe is a git dependency) — no `nodejs`, `npm`.
- `release.yml`: the Arch container's `pacman -S` list loses `nodejs npm webkit2gtk-4.1 gtk3
  libayatana-appindicator`; the `_tag`/`pkgver` rewrite and the upload stay.

**CI** (`.github/workflows/ci.yml`): no apt WebKit/appindicator stack and no Node; from the
workspace root `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked --
-D warnings`, `cargo test --workspace --locked` (the UI tests need no display), the token lint
(`cargo ewe lint` from libewe), `bash -n PKGBUILD packaging/komble-helper`; keep
`scripts/check-curated.mjs` (Node only for it) or port it to a Rust test over
`model/curated.rs`.

**The names**

- `app/Cargo.toml`: package and `[[bin]]` `komble-next` → `komble` (the lib is already
  `komble`); `app.rs` `App::ID` `"komble-next"` → `"komble"` — the Wayland app id =
  `StartupWMClass=komble` the shell focuses by, and the single-instance bus name.
- The scripts' `target/*/komble-next` (shots.sh, measure.sh usage, this doc's recipes).

**What goes, what stays**

- Goes: `src-tauri/` (and the workspace's `exclude`), the Svelte page (`src/` but one file),
  `index.html`, `package.json`, `package-lock.json`, `vite.config.js`, `svelte.config.js`,
  `jsconfig.json`, `components.json`; `dev-mock.html` and `scripts/mock-shots.sh` with the page
  (the 0.28 references stay in the scratch folders; tag the last Tauri commit first).
- **Stays at `src/lib/curated.js`**: the ewe installer copies this exact path
  (`ewe-os/installer/scripts/sync-curated.sh`: `${komble}/src/lib/curated.js`), the app
  `include_str!`s it (`model/curated.rs`), `scripts/check-curated.mjs` validates it. Moving it
  means changing ewe-os' script in the same wave.
- `packaging/komble.desktop` unchanged (`Exec=komble %F`, `Icon=komble`, the three AppImage
  MIME types, `StartupWMClass=komble`); only its comment's "lib.rs (openable_path)" becomes
  `services/drop.rs`.

**Callers that must keep working** (none changes; check each on the VM after the switch)

| caller | what it does |
|---|---|
| ewe shell (`Globals.qml`, `Bar.qml`, `AppChooser.qml`, `AppStore.qml`, `Shell.qml`, `IpcHub.qml`) | `command -v komble`; `focusAppWindow(["komble"])` / `focusWindowByClass("komble")` / `markLaunch("komble")` (app id); `komble`, `komble --updates`, `komble --search=<q>`, `komble --<page>` (an unknown page ignored); the dock pin `komble.desktop` |
| ewe packaging | `warmup.sh` pre-reads `/usr/bin/komble`; the PKGBUILD depends on `komble-arch`; `ewe-setup` makes `komble.desktop` the AppImage default; `ewe.install`'s gnome-software stand-in runs `komble --search` |
| ewe Settings | `addons.rs`: `/usr/bin/komble --addons`, `--options=<id>`; `language.rs`: `/usr/bin/komble --search=<pkg>` |
| ewe-apps (Files) | `komble` on PATH: `komble <file>` (Install with Komble: `.AppImage` → the wizard, `.pkg.tar.*` → the AUR page), `komble` (Get apps…), the file picker's "Find an app in Komble…" |
| ewe Mobile | `/usr/bin/komble --search=…` |
| Shaun (ewe-companion) | `komble --updates / --plugins / --settings / --search=… / --options=…` |
| eep | `system.rs` takes a `komble-*.desktop` entry for an AppImage (appimage.rs keeps that name) |
| ewe-os | `sync-curated.sh` copies `src/lib/curated.js`; the helper writes `install-picks.json` For you reads |
| ewe-repo | `publish.yml` downloads `komble-arch`'s release `*.pkg.tar.zst` (the name stays) |

Files on disk (`io.github.komble.arch`: settings.json, registry.json, packages.json, the caches),
the polkit action and helper, `ewe-conf` writes and the shell pokes are komble-core's and do not
change.

## Status

- 2026-12-07: **the switch, 0.29.0-beta** (the owner: "Switch Komble over and release it, with
  the four fixes"). On `feat/libewe-switch` off `komble/vm-fixes`: the four VM-pass fixes;
  `komble-next` → `komble` (package, binary, App::ID; bus name `org.ewe.komble`); libewe pinned
  to main `b5d53c6` (the menu-row fix upstream, no local patch); src-tauri, the Svelte page, the
  dev mock and its shot scripts removed (tag `tauri-final` = `e1dce6f`, the last commit with
  them); `src/lib/curated.js` kept; PKGBUILD, release.yml and ci.yml native (Phase 4 above);
  README rewritten where it described the Tauri build. **Checks**: fmt, clippy `-D warnings`,
  239 tests, the token lint (48 files); all 206 shots of the reviewed build (`komble/vm-fixes`
  with the local libewe patch) against the switched build (libewe main): identical but for the
  version line, spinner/progress frames — and LM Studio's For you icon, which showed Spotify's
  in the old run: **the icon disk cache's race** (every download wrote `.{pid}.tmp`; two
  finishing together renamed one's bytes under the other's name, kept from then on) — fixed,
  `tmp_name()` per download, a test that fails on the old name. The package built by
  `makepkg` in a clean `archlinux:base-devel` container as release.yml does (8.0 MB; the same
  files as 0.28 plus the Geist and Lucide licences; depends wayland, libxkbcommon, polkit,
  pacman, pacman-contrib, fakeroot). **On a VM** (an overlay of the ewe-os 0.18 install,
  `~/vm/komble-switch`, no base-devel): before, `checkupdates` stopped with "Cannot find the
  fakeroot binary" and the bar showed no count; `pacman -U` of the package pulled `fakeroot`;
  then `checkupdates` 65 updates, the bar's `updates-check.sh` `{"repo":65}` and its 9+ badge,
  `komble --updates` "65 updates available" (ewe 0.51 → 0.55.1 listed, Komble up to date);
  `komble --version` JSON; one window, class `komble`, the bar's app chip; a second
  `komble --search=gimp` lands in the first (one process on `org.ewe.komble`); `--plugins`;
  `xdg-mime` AppImage default `komble.desktop`; closing the window ends the process.
  Still open from the VM pass: the conflict dialog's long button, "up to date" when the repo
  check failed, a pkgrel-only update's label, the AUR review card's place, All's ranking.
- 2026-12-06: **the VM pass** (the owner: "do the komble vm pass"), an overlay of the installed
  ewe-os 0.18 disk (`~/vm/komble-pass/`, screens and logs there): Discover/search/Installed on
  real data; Update all with a real `-Syu` of 60 packages (linux 7.3.7, ewe 0.55, komble-arch
  0.28); the conflict dialog and its `--ask 4` rerun (contrived test packages); the restart
  dialog → reboot; Relaunch Komble; the window closed mid-upgrade (the process stays, then
  exits); a second launch while running (a new window on "Updating…"); polkit through the
  shell's agent; repo, AUR (pfetch), catalogue AppImage (qView via eep), eep (duf) and plugin
  (Insomnia) install and remove; `komble <file.AppImage>` to the running instance → the wizard;
  the Tauri 0.28 reads the `packages.json` komble-next wrote. Five bugs, four fixed on
  `komble/vm-fixes` (`.wt/komble-vm`, local): `8c41d5d` the updates check needs `fakeroot`
  (PKGBUILD: `pacman-contrib`, `fakeroot`), a failed run's `error:` lines first in its reason,
  the restart table names `komble-arch` (Relaunch was never offered); `71ab892` a catalogue
  AppImage eep keeps reads as installed; `aac8c3f` the plugin sheet under the wizard and the
  ops' dialogs (new in the port). Bugs 1–4 are in 0.28 too. The fifth is ewe's (2a above).
  Design questions left: the conflict dialog's long primary button overflows; "You're up to
  date" when the repo check failed; a pkgrel-only update reads "0.28.0beta→0.28.0beta"; the AUR
  review card opens below the list; All lists 1,673 fuzzy AppImages before the real package.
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
- 2026-12-06: **phase 3 — the merge** on `int/komble-phase2` (off `feat/komble-libewe`; libewe
  patched locally with the menu-row centring fix, `.cargo/` and the lock lines it causes never
  committed). The four slices merged in order — ops, installed, aur, plugins — one commit each,
  then one ops for every page:
  - **No shim left**: Installed's and Updates' calls are `Op`s (`Op::Then` for the run's next
    step); ops gained `InstallFirstParty`, `UpdateEwe` ("needs-terminal" →
    `updates::Msg::DesktopFailed(true)`, any failed desktop step drops the others),
    `UpdateEweInTerminal`, `InstallPacmanContrib`, `InstallFuse2`, `AurBuild`, `InstallFile`,
    `InstallLocalAppImage`, `InstallPlugin`; a page's own transaction answers as its message
    (`Back`: `AurMsg::Built`, `AurMsg::LocalInstalled`, `WizardMsg::Installed`,
    `plugins::Msg::Ran`, `settings::Msg::FuseDone`).
  - **One copy of each state**: `store.restart_need` (Updates' `restart` and its own
    `restart_state` read went; Updates opens with `Op::RestartState`), `store.removing`,
    `store.fixing` (Installed's copies went), Updates' `ewe_log` and the AUR page's log and
    queue (ops' `build_log`, `ewe_log`, `aur_review`, `aur_queue` went), `app.prefs.saved` for
    the token, the AppImage folder and the notification switch (`app.github_token`, the start's
    second settings.json read and the per-job reads went).
  - **One review path** (`view::aur::review(app, pkg, queue)` from `Op::Review`, an AUR pick,
    an AUR card); **one toast helper** (`Komble::say`; aur's `success/danger/info`, plugins'
    `say` and the bare libewe toasts went); **one set of page parts** (`view/parts.rs`: For
    you's, Plugins', the AUR page's and Installed's copies went); **the layers** page → app
    page → ops' dialogs → wizard + drop zone → plugin sheet → toasts, the root sized for
    `--shot-width` last; Esc closes the top one; events to Updates, the AUR page, the wizard
    and ops. The placeholder page went (every page is ported).
  - **Parity**: all 115 scenes (both themes, the 700/560 px ones; 206 shots) side by side with
    the union of the references, every scene looked at in dark and the layered ones in light;
    before that each merged shot was diffed against its slice's own: identical but for the
    unified toasts and four merge regressions, fixed (the narrow drop zone and wizard spread
    over 1280 px; plugins-none and settings-end not scrolled; the ops' Updates scenes over an
    empty Updates; the demo's eep count with eep down).
  - **Flows** (`tests/flows.rs`, every task driven): an AppImage from Discover with its
    progress on the card and the app page, then listed by Installed; Update all through ops then
    a check; an AUR review then build; a dropped AppImage through the wizard; a plugin from ewe
    with its packages first; a system upgrade asking for a restart (the dialog once, the alert
    kept); the window closed mid-install, a second launch reopening on its page.
  - **Tests**: komble-core 80 (1 ignored), the app's unit tests 54, UI and flow tests 90 (aur 9,
    flows 7, installed 28, ops 17, plugins 17 + 1 end to end, ui 11); clippy `-D warnings`,
    fmt, the token lint (48 files) clean.
  - **Measured** ("Measured (phase 3)"): painted 165 ms vs 717 ms, 57.9 MB vs 389.8 MB PSS,
    71.5 MB vs 465.8 MB after every page; the catalogue's easy wins took 7.9 MB.
  - **Next**: "Phase 4: the switch" (its checklist), only when the owner says; before it the
    libewe fix upstream and a VM pass with the real back end (no real transaction has run).
    Nothing is pushed or released.
- 2026-12-06: **phase 3 — the review's fixes** (the coordinator's read-only review of
  `172b6e9`, "fix first"), on the same branch, each with a test:
  - HIGH — one transaction per app: Updates' AppImage Update no longer starts twice in the
    seconds before its first progress (`ops.starting` from the press, the row "Updating…"); the
    same guard for AppImage installs (Discover's and For you's alike) and removals
    (`appimage_busy`), package removals,
    first-party updates, eep per app, `-Syu`, plugins, fuse2 and pacman-contrib; Installed's
    list rows and Settings' Install fuse2 read it (tests: `a_transaction_on_one_app_never_starts_twice`,
    `updates_shows_an_appimage_busy_from_the_press_and_its_button_goes`).
  - MEDIUM — a windowless Komble quits only when `ops::may_exit`: no job between `job()` and
    its `Done` (`ops.inflight`), komble-core not working, no run with a step to come
    (`flows::a_windowless_komble_waits_for_the_next_step_of_a_run`).
  - MEDIUM — the icon disk cache is pruned at the start, on a worker: `.miss` markers older
    than a day, crash leftovers, then the least recently used icons above 64 MB (a hit renews
    a file's time) (`icons::the_disk_cache_keeps_its_bounds…`).
  - LOW — `Op::Then` inside `Op::Then` sends both (`Op::Send`); a restart need while pacman's
    question is open waits for the answer (it no longer replaces the conflict dialog and
    strands `upgrading`); a transaction before Settings' read reads settings.json itself;
    "Relaunch Komble" marks the new process, which waits for the old bus name before it
    claims it; the words on drops (the drop is a copy, eep's wizard moves the file).
  - Tests: komble-core 80, unit 55, UI and flows 99 (aur 10, flows 11, installed 28, ops 21,
    plugins 17 + 1, ui 11); clippy, fmt, the token lint clean; the 30 scenes the changed views
    draw shot again: identical but for spinner frames.
