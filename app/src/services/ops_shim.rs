//! **A stand-in for the ops slice** (docs/KOMBLE-LIBEWE.md, phase 2): the
//! three installs the AUR page and the wizard start, with the shape they
//! have in the core — a `Task` with the core's own answer. The ops slice
//! (`app/src/ops.rs`) owns installing: at the merge these calls move to its
//! entry points (busy sets, toasts, the Working guard and window close are
//! its business). The core already does the rest a transaction needs:
//! `util::Working` while it runs, `pacman -U` through the polkit helper, the
//! shell poked afterwards (`de::poke_updates`).
//!
//! Demo (shots, tests): nothing runs; each answers "done" after a moment.

use std::time::Duration;

use ewe::iced::Task;
use komble_core::{appimage, pacman};

use super::aur::unit;
use super::backend::Backend;

fn later<T: Send + 'static>(v: T) -> Task<T> {
    Task::future(async move {
        tokio::time::sleep(Duration::from_millis(800)).await; // ewe-lint: allow
        v
    })
}

impl Backend {
    /// Clone, build as the person (makepkg, never root) and install an AUR
    /// package — only ever after its PKGBUILD review (model/aur.rs).
    pub fn aur_install(&self, name: String, skip_pgp: bool) -> Task<Result<String, String>> {
        match self {
            Backend::Real(ctx) => {
                let ctx = ctx.clone();
                Task::perform(pacman::aur_install(ctx, name, Some(skip_pgp)), |r| r)
            }
            Backend::Demo(_) => later(Ok(String::new())),
        }
    }

    /// `pacman -U` a package file (the AUR page's "Install a package file").
    pub fn install_package_file(&self, path: String) -> Task<Result<String, String>> {
        match self {
            Backend::Real(ctx) => {
                let ctx = ctx.clone();
                Task::perform(pacman::install_package_file(ctx, path), |r| r)
            }
            Backend::Demo(_) => later(Ok(String::new())),
        }
    }

    /// Install a local AppImage as `name` (`version`: "" = "local") into the
    /// AppImage folder Settings names, or through `eep add`.
    pub fn install_local_appimage(
        &self,
        path: String,
        name: String,
        version: String,
    ) -> Task<Result<(), String>> {
        match self {
            Backend::Real(ctx) => {
                let ctx = ctx.clone();
                let b = self.clone();
                Task::perform(
                    async move {
                        // settings.json is read here, off the UI thread
                        let dir = tokio::task::spawn_blocking(move || b.appimage_dir())
                            .await
                            .ok()
                            .flatten();
                        let version = (!version.is_empty()).then_some(version);
                        appimage::install_local_appimage(ctx, path, name, version, dir).await
                    },
                    unit,
                )
            }
            Backend::Demo(_) => later(Ok(())),
        }
    }
}
