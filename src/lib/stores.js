import { writable, derived } from "svelte/store";

export const route = writable("discover");

export const catalog = writable([]);
export const catalogLoading = writable(true);
export const catalogError = writable("");

/** Installed AppImages (registry entries from the backend). */
export const installed = writable([]);
/** Packages installed through Komble. */
export const trackedPkgs = writable([]);
/** First-party ewe apps pacman has — [{pkg, repo, summary, version}]. */
export const firstPartyPkgs = writable([]);
/** eep apps (eep.rs): `eepOn` once `eep` answered from PATH (the source
 *  shows only then); `eepApps` is Discover's items for `eep available`,
 *  `eepInstalled` the cards `eep list` reads, `eepError` why the list failed. */
export const eepOn = writable(false);
export const eepApps = writable([]);
export const eepInstalled = writable([]);
export const eepError = writable("");
/** Every app in Applications (`eep list --all`, eep.rs `eep_apps`): the
 *  Installed page's grid. undefined = not read yet, null = eep could not
 *  answer (the page shows its lists), [] without eep. */
export const eepCards = writable(undefined);
/** eep apps eep is working on, "eep:<id>" → install | update | remove —
 *  shared like busyPkgs, so a card, the app page and a row agree */
export const eepBusy = writable({});
/** eep's apps by the key a card found elsewhere has: `pkg:<package>` for an
 *  `arch` app, an AppImage's id for the eep app of the same id. The backend
 *  installs and removes these through eep by the same match (eep.rs
 *  `Knows`); a card shows one eep installed as installed (pacman knows it
 *  as `eep-<id>`). */
export const eepTwins = derived(eepApps, (apps) => {
  const m = new Map();
  for (const a of apps) {
    m.set(a.eep, a);
    if (a.source === "arch" && a.package) m.set(`pkg:${a.package}`, a);
  }
  return m;
});
/** Where eep is ready to install from (`eep doctor`): { arch, appimage, nix } */
export const eepReady = writable({});
// names of EVERY installed package (pacman -Qq), not only the ones Komble
// installed — a Set, refreshed with refreshPkgs()
export const installedPkgNames = writable(new Set());

export const DEFAULT_SETTINGS = {
  theme: "system",
  // minimizeToTray: removed with the "Minimize to tray on close" toggle —
  // Komble quits when its window closes (src-tauri/src/lib.rs). Kept out of
  // the defaults so it stops being written back.
  // autostart: removed with the "Start at login" toggle. Kept out of the
  // defaults so it stops being written back; App.svelte clears any entry a
  // previous version created.
  githubToken: "",
  appimageDir: "",
  notifyUpdates: true,
  advancedMode: false,
  hintShown: false
};
export const settings = writable({ ...DEFAULT_SETTINGS });

/** id → { phase, downloaded, total } while an install/update is running. */
export const progress = writable({});

/** Package names (pacman / AUR / first-party) with an install or remove in
 *  flight. ONE shared set — a card and the detail modal must never disagree
 *  about "Installing…" (they used to each keep a private busy flag, so the
 *  modal said "Install" while the card underneath said "Installing"). */
export const busyPkgs = writable(new Set());
export function setPkgBusy(pkg, busy) {
  busyPkgs.update((s) => {
    const n = new Set(s);
    if (busy) n.add(pkg);
    else n.delete(pkg);
    return n;
  });
}

/** Catalog item currently open in the detail modal. */
export const selectedApp = writable(null);

/** True while a file is being dragged over the window (drop overlay). */
export const dragHover = writable(false);
/** Path of a dropped .AppImage → opens the install wizard. */
export const wizardFile = writable(null);
/** Path of a dropped *.pkg.tar.zst → picked up by the AUR/local install view. */
export const droppedPkg = writable(null);
/** AUR package name → the AUR view opens its PKGBUILD review. Installing from
 *  the AUR is never one-click: the review gate is the security model. */
export const aurReview = writable("");
// The rest of a restore's AUR list: after one review+build finishes, the AUR
// view opens the next one ("Review next") so the user walks the list instead
// of hunting each name. Names only; each still gets its own PKGBUILD gate.
export const aurQueue = writable([]);
// Apps picked while installing ewe that still wait ([{pkg, source}]; For you
// shows them, the rail counts them) — refreshed by App.svelte and For you
export const installPicks = writable([]);

// eep: the pending eep updates (Updates' check) and their count — known
// before the list from `eep updates --count` at start
export const updatesInfo = writable({ appimages: [], packages: [], eep: [], eepCount: 0, errors: [], self: null, desktop: 0, checkedAt: 0 });
export const updatesCount = derived(
  updatesInfo,
  (i) => i.appimages.length + i.packages.length + (i.eepCount || 0) + (i.desktop || 0) + (i.self ? 1 : 0)
);

export const systemInfo = writable(null);

export const installedIds = derived(installed, (list) => new Set(list.map((e) => e.id)));

// ---------- toasts ----------

// ── after an upgrade ──
// {level: reboot|logout|shell|komble, reasons: [...], packages: [...]} — the
// RestartDialog shows it; Updates keeps a card until it is acted on
export const restartNeed = writable(null);
// {conflicts: [{keep, remove, reason}], resolve(bool)} — pacman's "Remove Y?"
// question, asked of the person by ConflictDialog instead of failing quietly
export const conflictPrompt = writable(null);
// a search the app was opened INTO (`komble --search=pdf`); Discover consumes it
export const pendingSearch = writable("");
// `komble --options=<id>`: the plugin whose sheet Plugins opens once
// its list is read (ewe-settings' "Dock options", the shell)
export const pendingOptions = writable("");

// The Toast (design/system/components/Toast): one at a time, centered at the
// bottom; a new one replaces the current one. 5 s, 8 s with an action or for
// a failure, or `ms`; Toasts.svelte pauses the timer while it is hovered or
// focused. `message` may name the thing in **bold**. The old type names are
// kept at the call sites: "error" is the danger tone.
export const currentToast = writable(null);
let toastId = 0;
const TONES = { error: "danger", danger: "danger", success: "success", warning: "warning", info: "info" };

export function toast(message, type = "info", ms, action = null) {
  const id = ++toastId;
  const tone = TONES[type] || "info";
  const timeout = ms ?? (action || tone === "danger" ? 8000 : 5000);
  currentToast.set({ id, message: String(message), tone, action, timeout });
  return id;
}

export function dismissToast(id) {
  currentToast.update((t) => (t && (id == null || t.id === id) ? null : t));
}
