//! The rail (Sidebar.svelte, the Side navigation card), grouped by what you
//! came for: getting apps, the apps you have, the desktop itself. Settings sits
//! at the foot with the version. Updates and For you carry a count — the
//! solid accent Badge; in the collapsed rail (below 720px) a dot on the icon.

use ewe::iced::widget::{
    Column, button as iced_button, column, container, row, space, stack, text,
};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Text as TextClass};
use ewe::typography::apply;
use ewe::widget::shell::mark;
use ewe::widget::{badge, ellipsis, tooltip};

use super::Layout;
use crate::app::{Komble, Message};
use crate::model::Page;

struct Item {
    page: Page,
    label: &'static str,
    icon: &'static str,
}

const GROUPS: [(&str, &[Item]); 3] = [
    (
        "Get apps",
        &[
            Item {
                page: Page::Discover,
                label: "Discover",
                icon: "compass",
            },
            Item {
                page: Page::ForYou,
                label: "For you",
                icon: "user",
            },
            Item {
                page: Page::Aur,
                label: "AUR",
                icon: "download",
            },
        ],
    ),
    (
        "Your apps",
        &[
            Item {
                page: Page::Installed,
                label: "Installed",
                icon: "package",
            },
            Item {
                page: Page::Updates,
                label: "Updates",
                icon: "refresh-cw",
            },
        ],
    ),
    (
        "Desktop",
        &[Item {
            page: Page::Plugins,
            label: "Plugins",
            icon: "puzzle",
        }],
    ),
];

const FOOT: Item = Item {
    page: Page::Settings,
    label: "Settings",
    icon: "sliders-horizontal",
};

/// "99+" above 99 (Badge card).
fn count_label(n: usize) -> String {
    if n > 99 { "99+".into() } else { n.to_string() }
}

fn nav_item<'a>(app: &'a Komble, it: &Item, compact: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let selected = app.page == it.page;
    let n = match it.page {
        Page::Updates => app.store.updates_count,
        Page::ForYou => app.store.picks.len(),
        _ => 0,
    };
    let glyph = ewe::icon::icon(it.icon).class(if selected {
        TextClass::Accent
    } else {
        TextClass::Inherit
    });
    let content: Element<'a, Message> = if compact {
        let g: Element<'a, Message> = if n > 0 {
            // the count as a dot on the icon (`.ewe-navitem__dot`)
            let dot = container(badge::badge_dot(Tone::Accent).ring())
                .width(Length::Fill)
                .height(Length::Fill)
                .align_right(Length::Fill)
                .align_top(Length::Fill)
                .padding(s.space_xxs);
            stack![container(glyph).center(Length::Fill), dot].into()
        } else {
            container(glyph).center(Length::Fill).into()
        };
        g
    } else {
        let label = ellipsis(it.label)
            .style(if selected {
                Type::BodyStrong
            } else {
                Type::Body
            })
            .width(Length::Fill);
        let mut r = row![glyph, label]
            .spacing(s.space_s)
            .align_y(Alignment::Center);
        if n > 0 {
            r = r.push(badge(count_label(n)).tone(Tone::Accent).solid());
        }
        container(r).center_y(Length::Fill).into()
    };
    let b = iced_button(content)
        .padding(Padding::from([0.0, if compact { 0.0 } else { s.space_s }]))
        .height(s.control_md)
        .width(Length::Fill)
        .class(BtnClass::Nav { selected })
        .on_press(Message::Go(it.page));
    let b = ewe::focus::focusable(b)
        .on_activate(Message::Go(it.page))
        .ring(ewe::focus::Ring::Inside)
        .radius(t.shape.secondary);
    if compact {
        tooltip(b, it.label).into()
    } else {
        b.into()
    }
}

pub fn view<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let compact = layout.compact;
    let mut col = Column::new().spacing(s.space_md).height(Length::Fill);

    // the brand: the bold sheep (strokes hold at 24px) and the name
    let brand: Element<'a, Message> = if compact {
        container(mark(s.icon_xl, true, TextClass::Primary))
            .center_x(Length::Fill)
            .center_y(s.control_lg)
            .into()
    } else {
        container(
            row![
                mark(s.icon_xl, true, TextClass::Primary),
                apply(text("Komble"), Type::H4).wrapping(text::Wrapping::None)
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([0.0, s.space_s]))
        .center_y(s.control_lg)
        .into()
    };
    col = col.push(brand);

    let mut groups = Column::new().spacing(s.space_md);
    for (heading, items) in GROUPS {
        let mut g = Column::new().spacing(s.space_xxs);
        if !compact {
            // the headings read as words: sentence case, no tracking
            g = g.push(
                container(ewe::typography::styled(Type::Overline, heading).class(TextClass::Muted))
                    .padding(Padding::from([s.space_xs, s.space_s])),
            );
        }
        for it in items {
            g = g.push(nav_item(app, it, compact));
        }
        groups = groups.push(g);
    }
    col = col.push(ewe::focus::group(groups).axis(ewe::focus::Axis::Vertical));
    col = col.push(space().height(Length::Fill));

    let mut foot = column![nav_item(app, &FOOT, compact)].spacing(s.space_xxs);
    if !compact {
        foot = foot.push(
            container(
                apply(
                    text(format!("Komble {}", crate::app::VERSION)),
                    Type::Caption,
                )
                .font(ewe::font::MONO)
                .class(TextClass::Muted),
            )
            .padding(Padding {
                top: s.space_xs,
                right: s.space_s,
                bottom: 0.0,
                left: s.space_s,
            }),
        );
    }
    col = col.push(foot);

    let width = if compact {
        s.control_2xl
    } else {
        7.0 * s.control_md
    };
    let pad = if compact {
        Padding::from([s.space_s + s.space_xs, s.space_xs])
    } else {
        Padding::from([s.space_s + s.space_xs, s.space_s])
    };
    container(col)
        .width(width)
        .height(Length::Fill)
        .padding(pad)
        .into()
}
