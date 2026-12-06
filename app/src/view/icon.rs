//! The app icon (AppIcon.svelte): the app's own artwork, else the package glyph
//! for a repository package, else its initial on the neutral tile. The
//! artwork comes from [`crate::services::icons`] (fetched and decoded off the
//! UI thread, at the device pixels it is drawn at); until it is ready — or when
//! there is none — the tile shows, so nothing jumps when it lands.

use ewe::iced::widget::{container, image, text};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;

use super::style;
use crate::app::{Komble, Message};

/// The sizes the page used: `sm` 32 (list rows), the card's 48, `xl` 64 (the
/// app page).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Sm,
    Lg,
    Xl,
}

impl Side {
    pub fn px(self) -> f32 {
        let s = ewe::theme::tokens().size;
        match self {
            Side::Sm => s.control_lg,
            Side::Lg => s.icon_3xl,
            Side::Xl => s.icon_4xl,
        }
    }
    /// The initial's size: `font-size-s`, `-lg`, `-2xl`.
    fn font(self) -> (f32, f32) {
        let s = ewe::theme::tokens().size;
        match self {
            Side::Sm => (s.font_s, s.line_s),
            Side::Lg => (s.font_lg, s.line_lg),
            Side::Xl => (s.font_2xl, s.line_2xl),
        }
    }
}

/// The icon of an app called `name` whose artwork is at `src` ("" = none);
/// `package` draws the package glyph instead of the initial.
pub fn app_icon<'a>(
    app: &Komble,
    name: &str,
    src: &str,
    package: bool,
    side: Side,
) -> Element<'a, Message> {
    app_icon_on(app, name, src, package, side, false)
}

/// [`app_icon`] on something hovered (Installed's tile): the initial's tile
/// one step further (`surface-pressed`), so it does not melt into the hover.
pub fn app_icon_on<'a>(
    app: &Komble,
    name: &str,
    src: &str,
    package: bool,
    side: Side,
    hovered: bool,
) -> Element<'a, Message> {
    let px = side.px();
    let device = (px * app.scale).round().max(1.0) as u32;
    if let Some(handle) = app.icons.show(src, device) {
        // `.ewe-appicon--img`: no tile, the picture contained
        return container(image(handle).width(px).height(px))
            .width(px)
            .height(px)
            .into();
    }
    let inner: Element<'a, Message> = if package {
        ewe::icon::icon("package")
            .px(px * 0.55)
            .class(TextClass::Primary)
            .into()
    } else {
        let (size, line) = side.font();
        let initial: String = name
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "?".into());
        text(initial)
            .size(size)
            .line_height(ewe::iced::Pixels(line))
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .into()
    };
    container(inner)
        .center(px)
        .class(style::app_tile(px, hovered))
        .into()
}
