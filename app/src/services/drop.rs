//! Files dropped on the window, and files Komble was opened with (App.svelte:
//! `onDragDropEvent`, `openPath`). An `.AppImage` opens the install wizard,
//! a built package (`*.pkg.tar.*`) the AUR page's package installer; a drop
//! of anything else says what Komble takes.
//!
//! The drops come from libewe's Wayland data device (`ewe::transfer`):
//! Komble takes files anywhere in the window and draws the drop zone over
//! all of it while they hover, so it listens to the window's drag directly
//! (enter / leave / drop) rather than through a `drag_area`, which refuses a
//! drop outside a `drop_target` and does not say when a drag hovers. Every
//! drop is answered to the dragging app as a **copy** (the drag never deletes
//! its source). What happens to the file after is the install's: `pacman -U`
//! reads it, the wizard copies an AppImage into the AppImage folder — but
//! with eep ready the wizard's `eep add` **moves** it into Applications, as
//! 0.28 did (the wizard says so: "It moves into Applications…").

use std::path::PathBuf;

use ewe::iced::Subscription;
use ewe::transfer::{self, Action, DropEvent, Response};

/// What a file handed to Komble opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// The install wizard for this AppImage.
    Wizard(String),
    /// The AUR page with this package file in its installer.
    Package(String),
}

/// One path: an AppImage or a package file, else nothing (`openPath`).
pub fn open_path(path: &str) -> Option<Open> {
    let low = path.to_lowercase();
    if low.ends_with(".appimage") {
        Some(Open::Wizard(path.to_string()))
    } else if low.contains(".pkg.tar") {
        Some(Open::Package(path.to_string()))
    } else {
        None
    }
}

/// What a drop does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// An AppImage or a package file among the files (the first AppImage wins).
    Open(Open),
    /// Files came and none is either: the toast says what Komble takes.
    Other,
    /// Nothing came.
    Nothing,
}

/// What a drop of `paths` does: the first AppImage wins over the first
/// package file.
pub fn dropped(paths: &[PathBuf]) -> Dropped {
    let names: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let first = |appimage: bool| {
        names
            .iter()
            .filter_map(|p| open_path(p))
            .find(|o| matches!(o, Open::Wizard(_)) == appimage)
    };
    match first(true).or_else(|| first(false)) {
        Some(o) => Dropped::Open(o),
        None if names.is_empty() => Dropped::Nothing,
        None => Dropped::Other,
    }
}

/// The toast a drop of something else gets.
pub const OTHER: &str = "Drop an .AppImage or a package file (.pkg.tar.zst) to install it.";

/// The window's drag and drop: enters, leaves and drops.
pub fn subscription() -> Subscription<DropEvent> {
    transfer::drops()
}

/// A drag hovers: take it here, as a copy (never a move: the file stays put).
pub fn accept() {
    transfer::respond(Response::accept(Action::Copy));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn an_appimage_wins_then_a_package_then_the_toast() {
        assert_eq!(
            dropped(&p(&[
                "/d/notes.txt",
                "/d/paru-2.1-1-x86_64.pkg.tar.zst",
                "/d/Zed.AppImage"
            ])),
            Dropped::Open(Open::Wizard("/d/Zed.AppImage".into()))
        );
        assert_eq!(
            dropped(&p(&["/d/notes.txt", "/d/paru-2.1-1-x86_64.PKG.TAR.ZST"])),
            Dropped::Open(Open::Package("/d/paru-2.1-1-x86_64.PKG.TAR.ZST".into()))
        );
        assert_eq!(dropped(&p(&["/d/notes.txt"])), Dropped::Other);
        assert_eq!(dropped(&[]), Dropped::Nothing);
    }

    #[test]
    fn a_path_opens_by_its_kind() {
        assert_eq!(
            open_path("/d/x.appimage"),
            Some(Open::Wizard("/d/x.appimage".into()))
        );
        assert_eq!(open_path("/d/x.tar.gz"), None);
    }
}
