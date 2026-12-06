//! For you (ForYou.svelte): the apps picked while installing ewe, the one
//! file's apps missing here (with the featured banner, the page's one ask) and
//! those already installed; the empty states say where an app list comes from.

use ewe::iced::widget::{Column, Row, column, container, row, space, text};
use ewe::prelude::*;
use ewe::theme::{Container, GradientRole, Text as TextClass};
use ewe::typography::styled;
use ewe::widget::paint::{Corner, anchored};
use ewe::widget::shell::faded_mark;
use ewe::widget::{Variant, badge, button, empty_state, header_bar, inline_alert, spinner};

use super::Layout;
use super::icon::{Side, app_icon};
use crate::app::{ForYouMsg as M, Komble, Message, Op};
use crate::model::Page;
use crate::model::format::plural;
use crate::model::foryou::{hero_desc, pick_rows};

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

/// A row of a list well (`.ewe-row`): the 32px icon, the title with its
/// source badge, an optional line under it, the controls at the end.
fn app_row<'a>(
    lead: Element<'a, Message>,
    title: String,
    source: Option<(Tone, &'static str)>,
    desc: Option<String>,
    trail: Element<'a, Message>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut head = Row::new()
        .spacing(s.space_xs)
        .align_y(Alignment::Center)
        .push(
            ewe::widget::ellipsis(title)
                .style(Type::Body)
                .class(TextClass::Primary),
        );
    if let Some((tone, label)) = source {
        head = head.push(badge(label).tone(tone));
    }
    let mut texts = Column::new().width(Length::Fill).push(head);
    if let Some(d) = desc.filter(|d| !d.is_empty()) {
        texts = texts.push(
            ewe::widget::ellipsis(d)
                .style(Type::Caption)
                .class(TextClass::Muted)
                .width(Length::Fill),
        );
    }
    let inner = row![lead, texts, trail]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    // min-height 32: a strut that takes no spacing slot
    let line =
        row![space().height(s.control_lg - 2.0 * s.space_xs), inner].align_y(Alignment::Center);
    container(line)
        .padding(Padding::from([s.space_xs, s.space_s]))
        .width(Length::Fill)
        .into()
}

/// A list well (`.ewe-list` inside the pane): `surface-overlay`, 1px
/// `border-subtle`, `rounded`, 4px inside the border, rows 2px apart, no
/// dividers.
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

fn busy<'a>() -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    row![
        spinner().size(IconSize::Md),
        text("Installing…")
            .size(s.font_s)
            .line_height(ewe::iced::Pixels(s.line_s))
            .class(TextClass::Muted)
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center)
    .into()
}

fn source_of(source: &str) -> Option<(Tone, &'static str)> {
    match source {
        "aur" => Some((Tone::Warning, "AUR")),
        "appimage" => Some((Tone::Info, "AppImage")),
        _ => None,
    }
}

fn picks_group<'a>(app: &'a Komble) -> Element<'a, Message> {
    let f = &app.foryou;
    let free = f.busy.is_empty();
    let rows: Vec<Element<'a, Message>> = pick_rows(&app.store.picks)
        .into_iter()
        .map(|p| {
            let lead = match &p.item {
                Some(i) => app_icon(app, &i.name, &i.icon, i.is_pkg(), Side::Sm),
                None => app_icon(app, &p.name, "", p.source != "appimage", Side::Sm),
            };
            let trail: Element<'a, Message> = if f.busy == p.pkg {
                busy()
            } else {
                let aur = p.source == "aur";
                let go =
                    button(if aur { "Review…" } else { "Install" })
                        .variant(if aur {
                            Variant::Secondary
                        } else {
                            Variant::Primary
                        })
                        .size(ControlSize::Sm)
                        .on_press_maybe(free.then(|| {
                            Message::Ops(Op::InstallPick(p.pkg.clone(), p.source.clone()))
                        }));
                let s = ewe::theme::tokens().size;
                row![
                    button("Dismiss")
                        .variant(Variant::Ghost)
                        .size(ControlSize::Sm)
                        .on_press_maybe(
                            free.then(|| Message::Ops(Op::DismissPick(Some(p.pkg.clone()))))
                        ),
                    go
                ]
                .spacing(s.space_s)
                .into()
            };
            app_row(
                lead,
                p.name.clone(),
                source_of(&p.source),
                Some(p.desc.clone()),
                trail,
            )
        })
        .collect();
    let n = rows.len();
    let s = ewe::theme::tokens().size;
    column![
        group_head(
            format!("Apps you picked while installing ewe · {n}"),
            Some(
                button("Dismiss all")
                    .variant(Variant::Ghost)
                    .size(ControlSize::Sm)
                    .on_press_maybe(free.then_some(Message::Ops(Op::DismissPick(None))))
                    .into()
            ),
        ),
        well(rows),
    ]
    .spacing(s.space_s)
    .into()
}

/// The featured banner (App card): one per page, the page's one ask.
fn hero<'a>(app: &'a Komble) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let f = &app.foryou;
    let missing = f.missing();
    let repo = missing.iter().filter(|a| !a.aur && !a.appimage).count();
    let aur: Vec<String> = missing
        .iter()
        .filter(|a| a.aur)
        .map(|a| a.name.clone())
        .collect();
    let n = missing.len();
    let words = column![
        styled(Type::Overline, "From your ewe.conf").class(TextClass::OnAccentFaded(0.72)),
        styled(
            Type::H2,
            format!("{n} app{} missing from this machine", plural(n))
        )
        .class(TextClass::OnAccent),
        styled(Type::Body, hero_desc(repo, aur.len())).class(TextClass::OnAccentFaded(0.8)),
    ]
    .spacing(s.space_xs)
    .width(Length::Fill);
    let mut line = row![words].spacing(s.space_md).align_y(Alignment::Center);
    let free = f.busy.is_empty();
    if repo > 0 {
        let b = if f.busy == "*" {
            button("Installing…").loading(true)
        } else {
            button(format!("Install {repo}"))
                .icon("download")
                .on_press_maybe(free.then_some(Message::Ops(Op::InstallMissing)))
        };
        line = line.push(b.variant(Variant::Inverse).size(ControlSize::Lg));
    } else if let Some(first) = aur.first() {
        line = line.push(
            button("Review AUR apps")
                .icon("file-code")
                .variant(Variant::Inverse)
                .size(ControlSize::Lg)
                .on_press_maybe(free.then(|| Message::Ops(Op::Review(first.clone())))),
        );
    }
    let radius = t.shape.rounded + s.space_xs;
    let sheep = faded_mark(3.0 * s.control_2xl, false, TextClass::OnAccent, 0.08);
    let body = container(line)
        .padding(Padding::from([s.space_md, s.space_lg]))
        .width(Length::Fill);
    container(anchored(
        body,
        sheep,
        Corner::BottomRight,
        ewe::iced::Vector::new(s.space_md, s.space_lg),
    ))
    .width(Length::Fill)
    .clip(true)
    .class(Container::Gradient {
        gradient: GradientRole::Ewellow,
        radius,
    })
    .into()
}

fn manifest_groups<'a>(app: &'a Komble) -> Vec<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let f = &app.foryou;
    let free = f.busy.is_empty();
    let missing = f.missing();
    let present = f.present();
    let aur_n = missing.iter().filter(|a| a.aur).count();
    let repo_n = missing.iter().filter(|a| !a.aur && !a.appimage).count();
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    if !missing.is_empty() {
        out.push(hero(app));
    }
    if !f.install_note.is_empty() {
        out.push(inline_alert(Tone::Info, f.install_note.clone()).into());
    }
    if !f.install_error.is_empty() {
        out.push(
            inline_alert(Tone::Danger, "Couldn’t install")
                .icon(super::glyph("alert"))
                .action(log(f.install_error.clone()))
                .on_close(Message::ForYou(M::DismissError))
                .into(),
        );
    }
    let action = (aur_n > 0 && repo_n > 0).then(|| {
        let first = missing
            .iter()
            .find(|a| a.aur)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        button(format!("Review AUR apps ({aur_n})"))
            .size(ControlSize::Sm)
            .on_press_maybe(free.then_some(Message::Ops(Op::Review(first))))
            .into()
    });
    let rows: Vec<Element<'a, Message>> = if missing.is_empty() {
        vec![
            empty_state(
                "check-circle-2",
                "Everything in your ewe.conf is installed here",
            )
            .compact()
            .into(),
        ]
    } else {
        missing
            .iter()
            .map(|a| {
                let trail: Element<'a, Message> =
                    if f.busy == a.name || (f.busy == "*" && !a.aur && !a.appimage) {
                        busy()
                    } else {
                        button(if a.aur { "Review…" } else { "Install" })
                            .variant(if a.aur {
                                Variant::Secondary
                            } else {
                                Variant::Primary
                            })
                            .size(ControlSize::Sm)
                            .on_press_maybe(
                                free.then(|| Message::Ops(Op::InstallManifest(a.name.clone()))),
                            )
                            .into()
                    };
                let source = if a.aur {
                    Some((Tone::Warning, "AUR"))
                } else if a.appimage {
                    Some((Tone::Info, "AppImage"))
                } else {
                    None
                };
                app_row(
                    app_icon(app, &a.name, "", !a.appimage, Side::Sm),
                    a.name.clone(),
                    source,
                    None,
                    trail,
                )
            })
            .collect()
    };
    out.push(group(
        column![
            group_head(
                format!("Missing from this machine · {}", missing.len()),
                action
            ),
            well(rows)
        ]
        .spacing(s.space_s),
    ));
    // the badges well
    let mut badges = Row::new().spacing(s.space_xs);
    for a in &present {
        badges = badges.push(badge(a.name.clone()));
    }
    if f.skipped > 0 {
        badges = badges.push(ewe::widget::tooltip(
            badge(format!("+{} part of ewe", f.skipped)).tone(Tone::Accent),
            "Komble, ewe Settings and ewe Sync come with the desktop",
        ));
    }
    let badges = container(badges.wrap().vertical_spacing(s.space_xs))
        .padding(s.space_s)
        .width(Length::Fill);
    out.push(group(
        column![
            group_head(format!("Already installed · {}", present.len()), None),
            well(vec![badges.into()])
        ]
        .spacing(s.space_s),
    ));
    out
}

/// `.group`: 16px above a group (8 more than the page's gap) — except the
/// first block under the header, which `picks_group` is and needs none.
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

/// `.note`: an explanatory line under a group, 8px in.
pub(crate) fn note<'a>(words: &'static str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(ewe::typography::caption(words).class(TextClass::Muted))
        .padding(Padding::from([0.0, s.space_s]))
        .into()
}

pub fn view<'a>(app: &'a Komble, _layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let f = &app.foryou;
    let has_picks = !app.store.picks.is_empty();
    let desc = if has_picks {
        "The apps you picked, and the ones from your other computers"
    } else {
        "Apps from your other computers, ready to install here"
    };
    let read = button("Read again")
        .icon("refresh-cw")
        .variant(Variant::Ghost)
        .on_press_maybe(f.busy.is_empty().then_some(Message::ForYou(M::ReadAgain)));
    let mut blocks: Vec<Element<'a, Message>> = vec![
        header_bar("For you")
            .page()
            .subtitle(desc)
            .action(read)
            .into(),
    ];
    if has_picks {
        blocks.push(picks_group(app));
    }
    let discover = |primary: bool| {
        let b = button("Discover apps")
            .icon("compass")
            .on_press(Message::Go(Page::Discover));
        if primary {
            b.variant(Variant::Primary)
        } else {
            b
        }
    };
    if f.has_apps() {
        blocks.extend(manifest_groups(app));
    } else if !f.loaded {
        blocks.push(
            container(
                column![
                    container(spinner().size(IconSize::Xl))
                        .center(s.control_2xl)
                        .class(Container::Disc(Tone::Neutral)),
                    styled(Type::H4, "Reading your ewe.conf…").class(TextClass::Primary),
                ]
                .spacing(s.space_s)
                .align_x(Alignment::Center),
            )
            .padding(Padding::from([s.space_lg, s.space_md]))
            .center_x(Length::Fill)
            .into(),
        );
    } else if f.reason == "no-ewe-conf" {
        blocks.push(
            empty_state("alert-circle", "No app list to read")
                .description(
                    "ewe-conf isn’t installed here. For you needs the ewe desktop, 0.9 or newer.",
                )
                .action(button("Check for updates").on_press(Message::Go(Page::Updates)))
                .into(),
        );
    } else if f.manifest.as_ref().is_some_and(|m| m.is_empty()) && !has_picks {
        blocks.push(
            empty_state("package", "No apps recorded yet")
                .description(
                    "Every app you install with Komble from now on is recorded in your ewe.conf.",
                )
                .action(discover(true))
                .into(),
        );
    } else if has_picks {
        blocks.push(note(
            "Apps from your other ewe computers appear here too, once you use Bring everything back in ewe Sync.",
        ));
    } else {
        blocks.push(
            empty_state("history", "Your ewe.conf has no app list yet")
                .description(
                    "Every app you install here is recorded from now on. To bring the apps from another ewe machine, use Bring everything back in ewe Sync. The list then appears here by itself.",
                )
                .action(discover(false))
                .into(),
        );
    }
    blocks.push(note(
        "Only apps are listed: packages that ship a launcher. Kernels, drivers and libraries come back the usual way, as dependencies.",
    ));
    page(blocks)
}

/// `.page`: a reading column at most 720px wide, 24px sides, 32px under, blocks
/// 8px apart (a group keeps 16px above it), scrolling.
fn page<'a>(blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    // 720px: panel-lg + 5 × space-lg
    let col = Column::with_children(blocks)
        .spacing(s.space_s)
        .max_width(s.panel_lg + 5.0 * s.space_lg)
        .width(Length::Fill);
    let body = container(col).padding(Padding {
        top: 0.0,
        right: s.space_md + s.space_s,
        bottom: s.space_lg,
        left: s.space_md + s.space_s,
    });
    ewe::iced::widget::scrollable(body)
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

/// `<pre class="log">` in an alert: the reason as pacman or eep said it, in
/// Geist Mono 11/16, 8 px in from a 1px border (border-box).
fn log<'a>(words: String) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    container(
        text(words)
            .font(ewe::font::MONO)
            .size(s.font_xs)
            .line_height(ewe::iced::Pixels(s.line_s))
            .width(Length::Fill),
    )
    .padding(s.space_s + t.shape.border_1)
    .width(Length::Fill)
    .class(super::style::log(true))
    .into()
}
