//! The parts every page is made of (Page.svelte, Group.svelte, `.ewe-list`):
//! the reading column, a group, its header, its list well, a note. One copy
//! for For you, Installed, Updates, the AUR page, Plugins (and its sheet) and
//! Settings.

use ewe::iced::widget::{Column, container, row, space};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::typography::styled;

use crate::app::Message;

/// A Group's header (`.ewe-section` with the overline title): an optional
/// small action at the bottom right, at least `control-sm` tall.
pub(crate) fn group_head<'a>(
    title: String,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut line =
        row![container(styled(Type::Overline, title).class(TextClass::Muted)).width(Length::Fill)]
            .spacing(s.space_s)
            .align_y(Alignment::End);
    if let Some(a) = action {
        line = line.push(a);
    }
    // iced has no min-height: a strut beside the line (no spacing slot of its
    // own). Flush with the well's edge: Group.svelte's `.ewe-section` has no
    // inset (libewe's overline section header has 8px).
    row![space().height(s.control_sm), line]
        .align_y(Alignment::End)
        .width(Length::Fill)
        .into()
}

/// A list well (`.ewe-list` inside the pane): `surface-overlay`, 1px
/// `border-subtle`, `rounded`, 4px inside the border, rows 2px apart, no
/// dividers; arrows move the focus along its rows.
pub(crate) fn well<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    container(
        ewe::focus::group(
            Column::with_children(rows)
                .spacing(s.space_xxs)
                .width(Length::Fill),
        )
        .axis(ewe::focus::Axis::Vertical),
    )
    .padding(s.space_xs + t.shape.border_1)
    .width(Length::Fill)
    .class(Container::List)
    .into()
}

/// `.group`: 16px above it (8 more than the page's gap).
pub(crate) fn group<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(content)
        .padding(Padding {
            top: s.space_md - s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .into()
}

/// A `.group` of blocks 8px apart (its header, its well, what goes after
/// it); `first`: it follows the page's header and keeps no gap of its own.
pub(crate) fn group_of<'a>(first: bool, blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let col = Column::with_children(blocks)
        .spacing(s.space_s)
        .width(Length::Fill);
    if first { col.into() } else { group(col) }
}

/// `.note`: an explanatory line under a group, 8px in.
pub(crate) fn note<'a>(words: &'static str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(ewe::typography::caption(words).class(TextClass::Muted))
        .padding(Padding::from([0.0, s.space_s]))
        .into()
}

/// `.page`: a reading column at most 720px wide, 24px sides, 32px under,
/// blocks 8px apart, scrolling (`id`: the `-end` scenes scroll it).
pub(crate) fn page<'a>(
    id: &'static str,
    blocks: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    page_with(id, blocks, false, false)
}

/// [`page`], `wide`: the whole pane (`.page--wide`); `beside`: a sheet is
/// open and the column keeps out of its way (`.page.has-sheet`).
pub(crate) fn page_with<'a>(
    id: &'static str,
    blocks: Vec<Element<'a, Message>>,
    wide: bool,
    beside: bool,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut col = Column::with_children(blocks)
        .spacing(s.space_s)
        .width(Length::Fill);
    if !wide {
        // panel-lg + 5 × space-lg
        col = col.max_width(s.panel_lg + 5.0 * s.space_lg);
    }
    let side = s.space_md + s.space_s;
    let body = container(col).padding(Padding {
        top: 0.0,
        right: side
            + if beside {
                s.panel_md + s.window_gap
            } else {
                0.0
            },
        bottom: s.space_lg,
        left: side,
    });
    ewe::iced::widget::scrollable(body)
        .id(id)
        .direction(ewe::iced::widget::scrollable::Direction::Vertical(
            ewe::iced::widget::scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
