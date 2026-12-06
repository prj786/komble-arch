//! The few looks of Komble's stylesheet (`app.css`) no design-system card has,
//! from tokens only. Each is a `Button::custom` / `Container::custom` closure
//! over the theme's colours and shapes.

use ewe::iced::Shadow;
use ewe::iced::widget::button;
use ewe::theme::{Button, Container, Theme, bg, color, outline};

/// `.ewe-appwin__pane .ewe-appcard`: inside the pane a card sits on
/// `surface-overlay` (the pane itself is `surface-raised`), `surface-hover` on
/// hover, `surface-pressed` pressed, a 1px `border-subtle`, `rounded`.
pub fn card() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            button::Status::Hovered => c.surface_hover,
            button::Status::Pressed => c.surface_pressed,
            _ => c.surface_overlay,
        };
        button::Style {
            background: Some(bg(fill)),
            text_color: color(c.text_primary),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// A card at rest that is not a link (the skeleton): the same surface.
pub fn card_still() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(bg(c.surface_overlay)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            ..Default::default()
        }
    })
}

/// `.ewe-appicon` (the placeholder tile: an initial or the package glyph):
/// `surface-hover`, a 1px `border-subtle`, 22 % corners; on a hovered card one
/// step further (`surface-pressed`) so it does not melt into the card.
pub fn app_tile(side: f32, hovered: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(bg(if hovered {
                c.surface_pressed
            } else {
                c.surface_hover
            })),
            border: outline(c.border_subtle, tk.shape.border_1, side * 0.22),
            text_color: Some(color(c.text_primary)),
            ..Default::default()
        }
    })
}

/// `pre.log`: what pacman, makepkg or eep printed, on `surface-sunken` with
/// a 1px `border-subtle`, `primary` corners, `text-secondary`; inside an
/// alert (`.ewe-alert .log`) on `surface-base` in `text-primary`.
pub fn log(in_alert: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(bg(if in_alert {
                c.surface_base
            } else {
                c.surface_sunken
            })),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.primary),
            text_color: Some(color(if in_alert {
                c.text_primary
            } else {
                c.text_secondary
            })),
            ..Default::default()
        }
    })
}

// ── aur + wizard + drops ────────────────────────────────────────────────────

/// `.ewe-wizard.is-floating`: the Install wizard's frame (`surface-base`,
/// 1px `border-subtle`, `rounded`) lifted over the scrim with `shadow-float`.
pub fn wizard_floating() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        let f = tk.shadow.float;
        ewe::iced::widget::container::Style {
            background: Some(bg(c.surface_base)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            text_color: Some(color(c.text_primary)),
            shadow: ewe::theme::shadow(f),
            ..Default::default()
        }
    })
}

/// `.ewe-drop.is-dragover`: the File drop zone while files are dragged over
/// it — `accent-subtle` with a solid 1px `focus-ring`, `rounded`.
pub fn drop_zone_over() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(bg(c.accent_subtle)),
            border: outline(c.focus_ring, tk.shape.border_1, tk.shape.rounded),
            text_color: Some(color(c.text_secondary)),
            ..Default::default()
        }
    })
}

/// `.ewe-file`: a file in a form — `surface-raised`, 1px `border-subtle`,
/// `primary` radius.
pub fn file_box() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(bg(c.surface_raised)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.primary),
            ..Default::default()
        }
    })
}
