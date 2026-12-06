//! Plugins (Plugins.svelte, PluginRow.svelte): the header with Add plugin…
//! and ⋯, the filter, then three groups of one row anatomy — the icon tile,
//! the name and one line, then the trail: what it still needs, its category,
//! the one control (the switch when installed, Install when not), and ⋯. A
//! row opens the plugin's sheet ([`super::plugin_sheet`]); the controls in the
//! trail never do.
//!
//! The page's parts (a group, its list well, the reading column) are every
//! page's (`view::parts`).

use ewe::focus::{Ring, focusable};
use ewe::iced::widget::{
    Column, Row, button as iced_button, column, container, opaque, row, space,
};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass};
use ewe::typography::styled;
use ewe::widget::menu::{menu, menu_button, menu_item};
use ewe::widget::segmented::Segment;
use ewe::widget::{
    Variant, badge, button, ellipsis, empty_state, header_bar, icon_button, inline_alert,
    segmented, spinner, switch, tag, tooltip,
};

use super::Layout;
use super::parts::{group_head, group_of, page_with, well};
use crate::app::{Komble, Message};
use crate::model::Page;
use crate::model::plugins::{Entry, Filter, GUIDE, Msg, State, Where};

/// The page's scroll area (the `-end` scenes scroll it to the bottom).
pub const SCROLL: &str = "plugins-page";

pub(crate) fn m(msg: Msg) -> Message {
    Message::Plugins(msg)
}

/// `.ewe-empty` with a spinner in the disc (the page waiting for its list).
pub(crate) fn waiting<'a>(title: &'static str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        column![
            container(
                container(spinner().size(IconSize::Xl))
                    .center(s.control_2xl)
                    .class(Container::Disc(Tone::Neutral))
            )
            .padding(Padding {
                bottom: s.space_xs,
                ..Padding::ZERO
            }),
            styled(Type::H4, title).class(TextClass::Primary),
        ]
        .spacing(s.space_s)
        .align_x(Alignment::Center),
    )
    .padding(Padding::from([s.space_lg, s.space_md]))
    .center_x(Length::Fill)
    .into()
}

/// "Working…" with a small spinner (a row's or the sheet's command running).
pub(crate) fn working<'a>() -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    row![
        spinner().size(IconSize::Md),
        ewe::iced::widget::text("Working…")
            .size(s.font_s)
            .line_height(ewe::iced::Pixels(s.line_s))
            .class(TextClass::Muted)
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center)
    .into()
}

/// The plugin's icon tile (`.ewe-row__lead--tile`): 32px, `primary` corners,
/// `surface-hover`; turned on, the accent wash; dim when it does not load.
pub(crate) fn tile<'a>(glyph: &'static str, lit: bool, dim: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let g = ewe::icon::icon(glyph).class(if dim {
        TextClass::Disabled
    } else {
        TextClass::Inherit
    });
    container(g)
        .center(s.control_lg)
        .class(Container::Tile { accent: lit })
        .into()
}

/// The ⋯ of a row: Options…, Update (from a git address), Remove….
fn more<'a>(e: &'a Entry) -> Option<Element<'a, Message>> {
    if e.state != State::Installed {
        return None;
    }
    let mut items = menu().item(
        menu_item("Options…")
            .icon("sliders-horizontal")
            .on_press(m(Msg::Open(e.id.clone()))),
    );
    if e.place == Where::Git {
        items = items.item(
            menu_item("Update")
                .icon("refresh-cw")
                .on_press(m(Msg::Update(e.id.clone()))),
        );
    }
    items = items.divider().item(
        menu_item("Remove…")
            .icon("trash-2")
            .danger()
            .on_press(m(Msg::RemoveFromMenu(e.id.clone()))),
    );
    let trigger = icon_button("ellipsis", format!("More for {}", e.name)).size(ControlSize::Sm);
    Some(menu_button(trigger, items).into())
}

/// One plugin, one row (PluginRow.svelte).
pub fn plugin_row<'a>(app: &'a Komble, e: &'a Entry) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let p = &app.plugins;
    let busy = p.busy == e.id;
    let selected = p.selected() == Some(e.id.as_str());
    let broken = e.broken();

    let mut texts = Column::new().width(Length::Fill).push(
        ellipsis(e.name.clone())
            .style(Type::BodyStrong)
            .class(if broken {
                TextClass::Disabled
            } else {
                TextClass::Primary
            }),
    );
    let desc = e.desc();
    if !desc.is_empty() {
        texts = texts.push(ellipsis(desc).style(Type::Caption).class(if broken {
            TextClass::Tone(Tone::Danger)
        } else {
            TextClass::Muted
        }));
    }

    // the trail: what it needs, its tag, one column for the control and one
    // for ⋯, so switches and Install line up down the list
    let mut trail = Row::new().spacing(s.space_s).align_y(Alignment::Center);
    let needs = e.needs_label();
    if !needs.is_empty() {
        trail = trail.push(tooltip(
            badge(needs).tone(Tone::Warning),
            "Installed first, with your password",
        ));
    }
    let tg = e.tag();
    if !tg.is_empty() {
        trail = trail.push(tag::<Message>(tg));
    }
    let ctl: Option<Element<'a, Message>> = if busy {
        Some(working())
    } else if e.state == State::Installed {
        let id = e.id.clone();
        Some(
            switch(e.enabled)
                .on_toggle_maybe((!broken).then_some(move |v| m(Msg::SetEnabled(id.clone(), v))))
                .into(),
        )
    } else if e.can_install() {
        Some(
            button("Install")
                .variant(Variant::Primary)
                .size(ControlSize::Sm)
                .on_press(m(Msg::Install(e.id.clone())))
                .into(),
        )
    } else {
        None
    };
    let ctl_min = 2.0 * s.control_md;
    trail = trail.push(match ctl {
        Some(c) if busy => c,
        Some(c) => container(c).width(ctl_min).align_x(Alignment::End).into(),
        None => space().width(ctl_min).into(),
    });
    let dots: Element<'a, Message> = match more(e).filter(|_| !busy) {
        Some(d) => d,
        None => space().width(s.control_sm).into(),
    };
    trail = trail.push(container(dots).width(s.control_sm).center_x(s.control_sm));

    let inner = row![tile(e.icon, e.lit(), broken), texts, opaque(trail)]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    // min-height 48: a strut beside the content (no spacing slot)
    let line =
        row![space().height(s.control_2xl - 2.0 * s.space_xs), inner].align_y(Alignment::Center);
    let open = m(Msg::Open(e.id.clone()));
    let btn = iced_button(line)
        .padding(Padding::from([s.space_xs, s.space_s]))
        .width(Length::Fill)
        .class(BtnClass::Row { selected })
        .on_press(open.clone());
    let row: Element<'a, Message> = focusable(btn)
        .on_activate(open)
        .ring(Ring::Inside)
        .radius(t.shape.secondary)
        .into();
    if e.lit() || selected {
        return row;
    }
    // an off tile wears `surface-hover`, the hovered row's own fill: one step
    // further keeps it visible (`.ewe-row--interactive:hover … --tile`). The
    // same tile, a step darker, over the row while the pointer is on it; it
    // takes no input, so the row and its trail work as ever.
    let pressed = container(ewe::icon::icon(e.icon).class(if broken {
        TextClass::Disabled
    } else {
        TextClass::Inherit
    }))
    .center(s.control_lg)
    .class(Container::custom(|th: &ewe::Theme| {
        let tk = th.tokens();
        let c = &tk.color;
        ewe::iced::widget::container::Style {
            background: Some(ewe::theme::bg(c.surface_pressed)),
            text_color: Some(ewe::theme::color(c.text_primary)),
            border: ewe::iced::Border {
                radius: tk.shape.primary.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }));
    let over = container(pressed)
        .padding(Padding {
            left: s.space_s,
            ..Padding::ZERO
        })
        .height(Length::Fill)
        .center_y(Length::Fill);
    ewe::iced::widget::hover(row, over)
}

fn rows<'a>(app: &'a Komble, list: &[&'a Entry]) -> Element<'a, Message> {
    well(list.iter().map(|e| plugin_row(app, e)).collect())
}

/// The page.
pub fn view<'a>(app: &'a Komble, _layout: &Layout) -> Element<'a, Message> {
    let p = &app.plugins;
    let dots = menu_button(
        icon_button("ellipsis", "More: new plugin, open the guide"),
        menu()
            .item(
                menu_item("New plugin…")
                    .icon("file-code")
                    .on_press(m(Msg::OpenNew)),
            )
            .item(
                menu_item("Open the guide")
                    .icon("book-open")
                    .on_press(Message::Link(GUIDE.into())),
            ),
    );
    let header = header_bar("Plugins")
        .page()
        .subtitle("Extras for your desktop, from ewe or from a git address.")
        .action(
            button("Add plugin…")
                .icon("plus")
                .variant(Variant::Primary)
                .on_press_maybe(p.error.is_empty().then_some(m(Msg::OpenAdd))),
        )
        .action(dots);
    let mut blocks: Vec<Element<'a, Message>> = vec![header.into()];

    if !p.loaded {
        blocks.push(waiting("Reading your plugins…"));
        return page_with(SCROLL, blocks, false, p.sheet.is_some());
    }
    let Some(l) = &p.listing else {
        blocks.push(
            empty_state("puzzle", "Plugins need ewe 0.14 or newer")
                .description(p.error.clone())
                .action(button("Check for updates").on_press(Message::Go(Page::Updates)))
                .into(),
        );
        return page_with(SCROLL, blocks, false, p.sheet.is_some());
    };

    if l.safe_mode {
        blocks.push(
            inline_alert(Tone::Warning, "Safe mode: this session loaded no plugins")
                .description(format!(
                    "The shell restarted three times within a minute. Turned on at the time: {}. Turn the culprit off and the rest come back at the next start.",
                    l.suspects.join(", ")
                ))
                .into(),
        );
    }

    let segs: Vec<Segment<'a, Filter>> = Filter::ALL
        .iter()
        .map(|f| Segment::new(*f, f.label()))
        .collect();
    blocks.push(
        row![
            segmented(segs, p.show)
                .size(ControlSize::Sm)
                .on_change(|f| m(Msg::Show(f)))
        ]
        .into(),
    );

    let (ewe, others, elsewhere) = p.shown();
    if ewe.is_empty() && others.is_empty() && elsewhere.is_empty() {
        let on = p.show == Filter::On;
        blocks.push(
            empty_state(
                "puzzle",
                if on {
                    "No plugin is on"
                } else {
                    "Every plugin is installed"
                },
            )
            .description(if on {
                "Turn one on with its switch, or install one from ewe."
            } else {
                "Add one from a git address with Add plugin…"
            })
            .action(
                button("Show all plugins")
                    .size(ControlSize::Sm)
                    .on_press(m(Msg::Show(Filter::All))),
            )
            .compact()
            .into(),
        );
    }

    if !ewe.is_empty() {
        blocks.push(group_of(
            false,
            vec![
                group_head(format!("From ewe · {}", ewe.len()), None),
                rows(app, &ewe),
            ],
        ));
    }

    let installed_word = if l.has_catalog {
        "Other plugins"
    } else {
        "Installed"
    };
    if !others.is_empty() {
        blocks.push(group_of(
            false,
            vec![
                group_head(format!("{installed_word} · {}", others.len()), None),
                rows(app, &others),
            ],
        ));
    } else if p.show == Filter::All {
        // nothing from a git address yet: the next step, not an empty box
        let empty = empty_state(
            "git-branch",
            if l.has_catalog {
                "No plugins from a git address yet"
            } else {
                "No plugins yet"
            },
        )
        .description("Add one by its git address, or start your own from the reference plugin.")
        .action(
            button("Add plugin…")
                .icon("plus")
                .size(ControlSize::Sm)
                .on_press(m(Msg::OpenAdd)),
        )
        .action(
            button("New plugin…")
                .variant(Variant::Ghost)
                .size(ControlSize::Sm)
                .on_press(m(Msg::OpenNew)),
        )
        .compact();
        blocks.push(group_of(
            false,
            vec![
                group_head(installed_word.to_string(), None),
                well(vec![empty.into()]),
            ],
        ));
    }

    if !elsewhere.is_empty() {
        let n = l.fetchable();
        let restore = (n > 1).then(|| {
            button(if p.busy == "restore" {
                "Cloning…".to_string()
            } else {
                format!("Restore all ({n})")
            })
            .size(ControlSize::Sm)
            .on_press_maybe(p.busy.is_empty().then_some(m(Msg::RestoreAll)))
            .into()
        });
        blocks.push(group_of(
            false,
            vec![
                group_head(
                    format!("From your other machine · {}", elsewhere.len()),
                    restore,
                ),
                rows(app, &elsewhere),
            ],
        ));
    }
    page_with(SCROLL, blocks, false, p.sheet.is_some())
}
