//! The pages phase 2 ports (AUR, Installed, Updates, Plugins, Settings): their
//! header as the old page had it, and a word that this build does not have
//! them yet. `komble-next` is a development build beside the Tauri app; the
//! switch waits until every page is here (docs/KOMBLE-LIBEWE.md).

use ewe::iced::widget::{Column, container};
use ewe::prelude::*;
use ewe::widget::{empty_state, header_bar};

use crate::app::Message;
use crate::model::Page;

/// Each page's title and description, as the Svelte page wrote them.
fn words(page: Page) -> (&'static str, &'static str, &'static str) {
    match page {
        Page::Aur => (
            "AUR",
            "Build packages from the Arch User Repository. Komble clones the package, runs makepkg as you (never as root), then installs the result with pacman.",
            "download",
        ),
        Page::Installed => (
            "Installed",
            "Every app on this computer, as in Applications",
            "package",
        ),
        Page::Updates => ("Updates", "Checking…", "refresh-cw"),
        Page::Plugins => (
            "Plugins",
            "Extras for your desktop, from ewe or from a git address.",
            "puzzle",
        ),
        Page::Settings => (
            "Settings",
            "How Komble behaves, where it gets apps from, and what it needs from the system",
            "sliders-horizontal",
        ),
        Page::Discover | Page::ForYou => ("", "", "package"),
    }
}

pub fn view<'a>(page: Page) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let (title, desc, glyph) = words(page);
    let col = Column::new()
        .spacing(s.space_s)
        .push(header_bar(title).page().subtitle(desc))
        .push(empty_state(glyph, "Not in this build yet").description(
            "komble-next has Discover, For you and the app page so far. The rest is on its way.",
        ));
    container(col)
        .padding(Padding {
            top: 0.0,
            right: s.space_md + s.space_s,
            bottom: s.space_lg,
            left: s.space_md + s.space_s,
        })
        .width(Length::Fill)
        .into()
}
