//! komble-core — Komble's back end, with no UI toolkit in it. The Tauri app
//! (`src-tauri`, until 0.28) and now the libewe app (`app/`) build on it.
//!
//! - [`catalog`] — the AM AppImage catalog and GitHub releases, cached.
//! - [`appimage`] — AppImage installs, removals, updates, the run dirs, the
//!   menu entries; through eep when eep takes AppImages.
//! - [`pacman`] — the repositories (browse, info, install, remove, the system
//!   upgrade and its conflict and restart answers) and the AUR (search,
//!   PKGBUILD review, build, upgrade). Privileged steps go through
//!   `/usr/lib/komble/komble-helper` under pkexec.
//! - [`eep`] — eep apps (`eep available`, `list`, `add`, `remove`, `update`).
//! - [`first_party`] — ewe's own apps and the desktop itself.
//! - [`plugins`] — shell plugins through `ewe-plugin`.
//! - [`de`] — the desktop around Komble: `user-theme.json`, `ewe-theme show`,
//!   the bar's updates poke, the `apps.installed` manifest through `ewe-conf`.
//! - [`launch`] — the launch flags and files (public API: other programs call them).
//! - [`picks`] — apps picked while installing ewe (`install-picks.json`).
//! - [`needs`] — what an installed app still needs.
//! - [`registry`], [`store`] — Komble's own JSON stores (tauri-plugin-store's
//!   format, the same files the Tauri build kept).
//! - [`system`], [`notify`], [`util`].
//!
//! Every command that took Tauri's `AppHandle` takes a [`Ctx`]: the folders
//! and an event callback ([`Emit`]). Async work runs on the caller's tokio
//! runtime or the crate's own ([`rt`]).

pub mod appimage;
pub mod catalog;
pub mod ctx;
pub mod de;
pub mod eep;
pub mod first_party;
pub mod launch;
pub mod needs;
pub mod notify;
pub mod pacman;
pub mod picks;
pub mod plugins;
pub mod registry;
pub mod rt;
pub mod store;
pub mod system;
pub mod util;

pub use ctx::{Ctx, Dirs, Emit};
