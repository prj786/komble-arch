# Komble (Arch)

A compact app store for **Arch Linux** — your repositories, the **AUR**, and
**AppImages**, in one window.

Built with **Tauri v2** (Rust) + **Svelte 5 + Tailwind 4**, so it ships as a
small native binary rather than a browser in a trenchcoat.

> This is the Arch build. It shares its AppImage half with an earlier
> Debian-targeted version, but everything that touches packaging is rewritten —
> Arch is not Debian with different command names, and the differences are
> structural rather than cosmetic. See below.

## Status

**Early.** The frontend builds and the Rust type-checks, but this has not yet
been run against a live pacman. Treat it as a working skeleton.

## What it does

- **Repositories** — browse and search everything in your enabled repos, filter
  by repo (core/extra/multilib/…), install and remove.
- **AUR** — search, **read the PKGBUILD**, then build. `makepkg` runs as *you*;
  only the final `pacman -U` is privileged.
- **AppImages** — the AppImageHub catalog (~1600 apps), per-user installs into
  `~/.local/share/appimages` with menu integration, no root at any point.
  Since 0.22 each one is also unpacked once into `.komble-run/<id>/` beside
  it and the menu entry starts that copy: no FUSE mount and no decompression
  on every launch (Google Chrome's first window: 1.2 s → 0.5 s). It costs
  about twice the AppImage's size on disk; an AppImage that refuses to
  unpack keeps running from its file. Older installs are unpacked in the
  background the first time Komble starts. Since 0.22.1 the menu entry
  keeps the AppImage's own `StartupWMClass`, so the desktop matches its
  window to the app (the right icon, and a click focuses it instead of
  starting a second copy).
- **eep apps** — where ewe's `eep` is on PATH: apps in `/Applications`, one
  `<Name>.eep` folder each, delivered from Arch's repositories (`arch`), the
  makers' AppImage or the Nix cache. They show in Discover (source "eep"),
  Installed and Updates; install, update and remove run `eep`, which asks
  for the password itself through polkit (`src-tauri/src/eep.rs`). An app
  of eep's catalog found anywhere else goes through eep too: a repository
  package eep lists as an `arch` app is `eep install <id>`, not `pacman -S`;
  an AppImage is `eep install` when eep has the app, else Komble's download
  (or a dropped file) is handed to `eep add`; removing an app eep installed
  is `eep remove`. Libraries, AUR builds and system updates stay with
  pacman and `komble-helper`, and so does everything while eep is missing or
  `eep doctor` is not ready for that source; with updates waiting, eep
  refuses an `arch` app and Komble says to update first. Every eep command
  prints one JSON object and exits 0, so Komble reads the reply
  (`{"ok":false,"error":…}` is the failure, never the exit status); the
  progress bar is eep's activity file (`$XDG_RUNTIME_DIR/eep/activity.json`),
  and the update count is `eep updates --count`. Without eep none of it
  shows and nothing is spawned. Mock: `dev-mock.html` (`?noeep`,
  `?eepdown`, `?eepfail=install`).
- **Installed** — every app on the computer, the way ewe Files shows
  `/Applications`: a grid of icons with the name under each and one quiet
  line (Comes with ewe, eep, AppImage, Repository, AUR, Steam, Added by
  you…), sorted by name, with a search field. It is `eep list --all` — eep's
  own apps and every app eep found (pacman's, AppImages, Steam games, the
  person's own launcher entries) — each with the icon embedded in its card
  (`icon_type` + `icon_data`; a folder card's `card.toml`), read by
  `eep_apps` in `src-tauri/src/eep.rs`. A click starts the app (`eep run
  <id>`, what its launcher entry runs; eep's own words when it can't). ⋯ and
  a right-click offer Open and Remove, which takes two presses and goes the
  way that app came: eep's own apps through `eep remove`, an AppImage
  Komble installed through Komble, another package with pacman; a package
  ewe depends on (or one of ewe's own) has no Remove, and an app eep only
  found (Steam, an entry of your own) is **Hide** — `eep remove sys-…`
  takes it out of the launcher, nothing is uninstalled. Packages Komble
  installed that have no app of their own (libraries, command-line tools)
  stay a list under the grid, "Other packages". Without eep, or when eep
  can't list Applications, the page keeps its four lists (ewe apps, eep
  apps, AppImages, packages). Mock: `dev-mock.html?pane=Installed`
  (`&noeep`, `&nocards`, `&eepfail=start`).
- **Updates** — repo, AUR, AppImage and eep updates in one view. The bar's
  update indicator is the desktop's own (it counts with `checkupdates`
  whether or not Komble runs); Komble pokes it after every transaction.
  Komble quits when its window closes — a transaction in flight (a pacman
  run, a makepkg build, an AppImage download) finishes first, windowless,
  and a second launch meanwhile brings the window back.
- **The one file** — every install and removal is recorded in
  `~/.config/ewe/ewe.conf` under `[apps.installed]` (through `ewe-conf`, as
  you, no root), with its source: `repo`, `aur` or `first-party`. **For you**
  reads that list back and offers whatever another ewe machine recorded that
  is missing here. Komble never syncs, fetches or restores the file itself —
  the account and the restore live in the desktop's Settings (RFC-005); a
  restore done there shows up in For you on the next look.
- **Apps picked while installing ewe** — the ewe installer (ewe-os 0.17) has
  an Apps screen built from this app's curated list (`src/lib/curated.js`,
  copied verbatim into `ewe-os/installer/src/lib/`). It installs the repo apps
  with the system but never builds from the AUR or fetches an AppImage: those
  picks — and any repo app that did not install — wait in the new user's
  `~/.local/state/ewe/install-picks.json` (`$XDG_STATE_HOME`). Komble shows
  them first on **For you**, "Apps you picked while installing ewe", with an
  Install button (repo, AppImage) or **Review…** (AUR: the PKGBUILD review
  gate as everywhere; the other AUR picks queue behind it) and Dismiss; the
  rail counts them and Komble opens on For you while any wait (unless it was
  started for something else). An installed pick leaves the file on the next
  read, a dismissed one at once, the last one takes the file with it. The
  format, tiny on purpose (`src-tauri/src/picks.rs`):

  ```json
  {"version": 1, "at": "2026-11-21T12:00:00Z",
   "picked": [{"pkg": "spotify", "source": "aur"},
              {"pkg": "lmstudio", "source": "appimage"},
              {"pkg": "vlc", "source": "repo"}]}
  ```

  `source` is `aur`, `appimage` (the AM slug the curated list uses) or `repo`;
  names, lines and icons come from the curated list (a name it no longer has
  shows as itself). Komble only removes entries; the installer's helper (verb
  `apps`) writes the file. Mock: `dev-mock.html?picks` (`&nomanifest`).

## Four things Arch forced, which are not stylistic choices

If you are comparing this to the Debian build, these are the real differences.

**1. There is no per-package upgrade.** Upgrading one package against a newer
sync database is a *partial upgrade*, which is unsupported on a rolling release
and the most common way to break an Arch install. The Updates view lists what is
out of date and offers exactly one action: upgrade the system. There is no
per-row Update button, and the backend has no command that could implement one.

**2. Nothing here ever runs `pacman -Sy`.** Refreshing the database without
upgrading leaves the system in precisely that partial-upgrade state. The update
list comes from `checkupdates` (pacman-contrib), which syncs into a private
temporary database and leaves the real one alone. "Refresh lists" therefore
costs nothing and touches nothing — it just drops the in-memory index.

**3. `makepkg` refuses to run as root**, so an AUR build cannot be a privileged
verb like every other action. Komble clones into its cache, builds as the
invoking user with `PACMAN_AUTH=pkexec` (so makepkg's own dependency installs
elevate properly instead of hanging on a `sudo` prompt with no terminal), and
then hands the built `*.pkg.tar.zst` to the privileged helper.

**4. A PKGBUILD is a shell script that runs with your privileges.** So the review
step is mandatory, not a setting: Komble fetches and displays the PKGBUILD, and
the build button does not exist until you have it on screen. That is the whole
security model for the AUR path.

## Privilege model

One polkit action, authorising one **path**:

```
/usr/lib/komble/komble-helper      ← polkit authorises this
```

The helper's `case` statement is therefore the complete definition of what
Komble may do as root: `install-repo`, `install-file`, `remove`, `sysupgrade`.
Every branch `exec`s, every branch puts `--` before user data so a package named
`-Qi` cannot become a flag, and arity is checked before validation. Package
names and file paths are validated in Rust *and* again in the helper.

Nothing is ever passed through a shell. Commands are built as argv vectors, so
there is no interpolation and no metacharacter surface.

The manifest write (`ewe-conf set --no-hooks apps.installed`) runs as the
user, after the privileged step has returned, and is the only thing Komble
writes outside its own registry — no account, no network, no secrets.

Without the helper installed (e.g. `npm run tauri dev`), Komble falls back to
`pkexec pacman …` with a fixed argv — correct, but one auth prompt per action
instead of one per session.

## Build

```bash
npm install
npm run tauri dev        # development
npm run tauri build      # release binary
```

Build dependencies: `rust`, `nodejs`, `npm`, `webkit2gtk-4.1`, `gtk3`,
`libayatana-appindicator`.

## Install

Tauri v2 has no pacman bundler, so the `PKGBUILD` is the packaging path — it
also installs the polkit policy and the helper, which the Debian build carried
inside its `.deb`.

```bash
makepkg -si
```

Runtime optional dependencies, all degraded gracefully:

| Package | Without it |
|---|---|
| `pacman-contrib` | no update checking (`checkupdates` is the only safe way to ask) |
| `expac` | package list still works, but with no descriptions |
| `base-devel`, `git` | AUR builds unavailable |
| `fuse2` | only AppImages that refuse to unpack fail to launch (the rest run from their unpacked copy) |

## Layout

```
src/                  Svelte frontend (views in src/lib/components)
src-tauri/src/        lib.rs (the window, routes, setup), pacman.rs (repos + AUR),
                      catalog.rs + appimage.rs (shared with the Debian build),
                      system.rs, registry.rs, util.rs, picks.rs (apps picked
                      in the ewe installer), eep.rs (eep apps, through eep)
packaging/            komble-helper, polkit policy, .desktop
PKGBUILD              how this is actually installed
```

## Licence

MIT.
