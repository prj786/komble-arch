//! What the AUR page and the install wizard ask the back end, as `Task`s
//! (services/backend.rs's pattern: [`Backend::Real`] calls komble-core,
//! [`Backend::Demo`] answers what dev-mock.html answers). Questions only:
//! the AUR RPC search, a PKGBUILD and its .SRCINFO (read, never run), what
//! an AppImage file is. The installs are in [`super::ops_shim`].

use ewe::iced::Task;
use komble_core::pacman::{self, AurMeta};
use komble_core::{appimage, store as kstore};
use serde_json::Value;

use super::backend::Backend;
use crate::model::aur::AurHit;
use crate::model::wizard::FileInfo;

/// The mock's PKGBUILD (dev-mock.html `aur_pkgbuild`).
pub const DEMO_PKGBUILD: &str = "# Maintainer: someone <someone@example.org>\npkgname=visual-studio-code-bin\npkgver=1.104.0\npkgrel=1\npkgdesc=\"Visual Studio Code (vscode)\"\narch=('x86_64')\nurl=\"https://code.visualstudio.com/\"\nlicense=('custom: commercial')\ndepends=('libxkbfile' 'gnupg' 'gtk3' 'libsecret' 'nss' 'gcc-libs' 'libnotify' 'libxss' 'glibc' 'lsof' 'shared-mime-info' 'xdg-utils' 'alsa-lib')\nsource_x86_64=(code_x64_${pkgver}.tar.gz::https://update.code.visualstudio.com/${pkgver}/linux-x64/stable)\nsha256sums_x86_64=('SKIP')\n\npackage() {\n  install -d \"${pkgdir}/opt/${pkgname}\"\n  cp -r \"${srcdir}/VSCode-linux-x64\"/* \"${pkgdir}/opt/${pkgname}\"\n}\n";

/// The mock's signing key (`aur_srcinfo`).
pub const DEMO_KEY: &str = "BC528686B50D79E339D3721CEB3E94ADBE1229CF";

/// The AppImage the demo's wizard opens (the mock's Cursor, in a neutral home).
pub const DEMO_APPIMAGE: &str = "/home/you/Downloads/Cursor-1.6.27-x86_64.AppImage";

/// The demo's AUR hits (dev-mock.html `aur_search`).
pub fn demo_hits() -> Vec<AurHit> {
    vec![
        AurHit {
            name: "zen-browser-bin".into(),
            summary: "Performance-oriented Firefox-based browser".into(),
            version: "1.15b-1".into(),
            installed: true,
        },
        AurHit {
            name: "visual-studio-code-bin".into(),
            summary: "Visual Studio Code (vscode)".into(),
            version: "1.104.0-1".into(),
            installed: false,
        },
    ]
}

/// The demo's `appimage_file_info` for any path.
pub fn demo_file_info(path: &str) -> FileInfo {
    let path = if path.is_empty() { DEMO_APPIMAGE } else { path };
    FileInfo {
        path: path.to_string(),
        name: "Cursor".into(),
        version: "1.6.27".into(),
        size: 214_958_080,
        eep: false,
    }
}

impl Backend {
    /// Search the AUR's RPC (network) for `query`.
    pub fn aur_search(&self, query: String) -> Task<Result<Vec<AurHit>, String>> {
        match self {
            Backend::Real(_) => Task::perform(pacman::aur_search(query), |r| {
                r.map(|items| {
                    items
                        .into_iter()
                        .map(|p| AurHit {
                            name: p.name,
                            summary: p.summary,
                            version: p.version,
                            installed: p.installed,
                        })
                        .collect()
                })
            }),
            Backend::Demo(_) => Task::done(Ok(demo_hits())),
        }
    }

    /// A package's PKGBUILD, verbatim, to be read before anything runs.
    pub fn aur_pkgbuild(&self, name: String) -> Task<Result<String, String>> {
        match self {
            Backend::Real(_) => Task::perform(pacman::aur_pkgbuild(name), |r| r),
            Backend::Demo(_) => Task::done(Ok(DEMO_PKGBUILD.to_string())),
        }
    }

    /// A package's .SRCINFO facts (its signing keys); `None` when it could
    /// not be read — informational, it never blocks the review.
    pub fn aur_srcinfo(&self, name: String) -> Task<Option<AurMeta>> {
        match self {
            Backend::Real(_) => Task::perform(pacman::aur_srcinfo(name), Result::ok),
            Backend::Demo(_) => Task::done(Some(AurMeta {
                validpgpkeys: vec![DEMO_KEY.into()],
                ..AurMeta::default()
            })),
        }
    }

    /// What an AppImage file is: its suggested name and version, its size,
    /// whether eep takes it.
    pub fn appimage_file_info(&self, path: String) -> Task<Result<FileInfo, String>> {
        match self {
            Backend::Real(_) => Task::perform(appimage::appimage_file_info(path), |r| {
                r.map(|v| FileInfo::from_json(&v))
            }),
            Backend::Demo(_) => Task::done(Ok(demo_file_info(&path))),
        }
    }

    /// Where AppImages go (Settings' `appimageDir`; none: the default).
    pub(crate) fn appimage_dir(&self) -> Option<String> {
        match self {
            Backend::Real(ctx) => kstore::get(ctx, "settings.json", "appimageDir")
                .and_then(|v| v.as_str().map(String::from))
                .filter(|d| !d.trim().is_empty()),
            Backend::Demo(_) => None,
        }
    }
}

/// `install_local_appimage`'s answer as the wizard needs it.
pub(crate) fn unit(r: Result<Value, String>) -> Result<(), String> {
    r.map(|_| ())
}
