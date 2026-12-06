//! The window (App.svelte): the rail on the window ground, the pane with the
//! page, the app page over it, the toasts. Every look is a libewe component
//! or, where Komble's stylesheet had its own (the rail's count badge, the
//! cards on the pane's `surface-overlay`), a class in [`style`] built from
//! tokens.

pub mod aur;
pub mod card;
pub mod detail;
pub mod dialogs;
pub mod discover;
pub mod foryou;
pub mod icon;
pub mod installed;
pub mod parts;
pub mod plugin_sheet;
pub mod plugins;
pub mod rail;
pub mod settings;
pub mod style;
pub mod updates;
pub mod wizard;

use ewe::iced::widget::{container, mouse_area, opaque, space, stack};
use ewe::prelude::*;
use ewe::widget::shell::RAIL_COMPACT_BELOW;
use ewe::widget::toaster;

use crate::app::{Komble, Message};
use crate::model::Page;

/// The Lucide name of a glyph of the old page's icon table
/// (`components/ui/icons.js`), the names curated.js uses for its categories.
pub fn glyph(name: &str) -> &'static str {
    match name {
        "compass" => "compass",
        "user" => "user",
        "download" => "download",
        "package" => "package",
        "refresh" => "refresh-cw",
        "puzzle" => "puzzle",
        "sliders" => "sliders-horizontal",
        "fileCode" => "file-code",
        "terminal" => "terminal",
        "git" => "git-branch",
        "sparkles" => "sparkles",
        "book" => "book-open",
        "eye" => "eye",
        "hardDrive" => "hard-drive",
        "search" => "search",
        "alert" => "alert-circle",
        "warning" => "alert-triangle",
        "success" => "check-circle-2",
        "history" => "history",
        "external" => "external-link",
        "trash" => "trash-2",
        "check" => "check",
        "info" => "info",
        _ => UNKNOWN_GLYPH,
    }
}

/// What [`glyph`] answers for a name it does not know.
pub const UNKNOWN_GLYPH: &str = "circle-help";

/// The sizes a view lays out for: the window's, or `--shot-width/height`'s root.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// Below 720px the rail shows icons only.
    pub compact: bool,
}

impl Layout {
    pub fn of(app: &Komble, core: &ewe::app::Core) -> Layout {
        // the window there is: a window made again after the first one
        // closed (ops::reopen) is not the runtime's `window_size`
        let size = core.windows.first().map_or(core.window_size, |w| w.size);
        let width = app.launch.shot_width.unwrap_or(size.width);
        let height = app.launch.shot_height.unwrap_or(size.height);
        Layout {
            width,
            height,
            compact: width < RAIL_COMPACT_BELOW,
        }
    }

    /// The pane's inner width (the rail and the pane's inset taken off).
    pub fn pane_width(&self) -> f32 {
        let s = ewe::theme::tokens().size;
        let rail = if self.compact {
            s.control_2xl
        } else {
            7.0 * s.control_md
        };
        (self.width - rail - s.space_s - 2.0 * ewe::theme::tokens().shape.border_1).max(0.0)
    }

    /// A page's content width (its 24px sides off the pane).
    pub fn content_width(&self) -> f32 {
        let s = ewe::theme::tokens().size;
        (self.pane_width() - 2.0 * (s.space_md + s.space_s)).max(0.0)
    }
}

/// The whole window.
pub fn window<'a>(app: &'a Komble, core: &'a ewe::app::Core) -> Element<'a, Message> {
    app.icons.begin_pass();
    let layout = Layout::of(app, core);
    let page: Element<'a, Message> = match app.page {
        Page::Discover => discover::view(app, &layout),
        Page::ForYou => foryou::view(app, &layout),
        Page::Installed => installed::view(app, &layout),
        Page::Updates => updates::view(app, &layout),
        Page::Aur => aur::view(app, &layout),
        Page::Plugins => plugins::view(app, &layout),
        Page::Settings => settings::view(app, &layout),
    };
    let shell = ewe::widget::app_shell(rail::view(app, &layout), page);
    let shell = match &app.detail {
        Some(d) => modal_card(shell, detail::view(app, d, &layout), Message::CloseDetail),
        None => shell,
    };
    // the plugin sheet (Plugins only), under every dialog: a second launch's
    // wizard and the ops' conflict and restart dialogs come over it, as they
    // did in 0.28 (the last one opened on top) — drawn above them, the sheet
    // covered the wizard's Install button
    let shell = plugin_sheet::layer(app, shell, &layout);
    // the ops' dialogs (conflict, restart) over the page and the app page
    let shell = ewe::widget::modal(shell, dialogs::layer(app));
    // the install wizard, and the drop zone while files hover
    let shell = wizard::layers(app, &layout, shell);
    // the toasts over every layer (App.svelte: `.toasts` is the top layer, over
    // its dialogs), on a layer of their own so the window's widgets keep their
    // state when a toast comes or goes
    let toasts = toaster(
        space().width(Length::Fill).height(Length::Fill),
        &app.toasts,
        Message::Toast,
    );
    // `.toasts { bottom: space-s + space-xs }`: the toaster stands at
    // `window-gap`, the page's toasts stood that much higher
    let s = ewe::theme::tokens().size;
    let lift = (s.space_s + s.space_xs - s.window_gap).max(0.0);
    let toasts = container(toasts).padding(Padding {
        bottom: lift,
        ..Padding::ZERO
    });
    let root: Element<'a, Message> = stack![shell, toasts].into();
    // `--shot-width/height`: the whole window at that size, every layer in it
    // (the dialogs' layer fills what it is given)
    match (app.launch.shot_width, app.launch.shot_height) {
        (None, None) => root,
        (w, h) => container(root)
            .width(w.map_or(Length::Fill, Length::Fixed))
            .height(h.map_or(Length::Fill, Length::Fixed))
            .into(),
    }
}

/// `card` centred over a scrim that covers `base`: the app page is a large
/// Dialog (bits-ui: Esc and a click outside close it; nothing under it is
/// reachable). Esc is the shortcut map's (app.rs). libewe's `modal` takes only
/// its own Dialog card; this is the same layer for a card of the app's.
pub fn modal_card<'a>(
    base: Element<'a, Message>,
    card: Element<'a, Message>,
    on_close: Message,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let scrim = mouse_area(
        container(ewe::iced::widget::space())
            .width(Length::Fill)
            .height(Length::Fill)
            .class(ewe::theme::Container::Scrim),
    )
    .on_press(on_close);
    let top = container(opaque(ewe::focus::scope(card)))
        .center(Length::Fill)
        .padding(s.space_md);
    stack![base, opaque(scrim), top].into()
}
