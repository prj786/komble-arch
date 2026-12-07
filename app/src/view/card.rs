//! The App card as Komble draws it (AppCard.svelte, CuratedCard.svelte, the
//! loading skeleton): the whole card opens the app's page and is named by the
//! app; its button is a separate control. The anatomy is the App card's
//! (`.ewe-appcard`): 12px padding and gaps, the 48px icon beside the name
//! (15px 600) and the developer (caption), two lines of summary, the footer —
//! the source Badge and a meta line, then one small button or a state badge.
//! Inside the pane the card sits on `surface-overlay` (`style::card`).
//!
//! libewe's `app_card` follows the card's newer states (Open / Update /
//! Remove); Komble's own words and states are these, so the card is built
//! here from libewe's parts.

use ewe::iced::widget::{Column, button as iced_button, column, container, row, text};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::skeleton::{SkeletonShape, skeleton};
use ewe::widget::{Variant, badge, button, ellipsis, progress, spinner, tooltip};

use super::icon::{Side, app_icon};
use super::style;
use crate::app::{Komble, Message, Op};
use crate::model::format::format_bytes;
use crate::model::{Item, Kind};

/// The card's height in the grid: its padding, the icon row, two lines of
/// summary, the footer (`control-sm`), the 1px border — what VirtualGrid
/// measured off the first card.
pub fn height() -> f32 {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let gap = s.space_s + s.space_xs;
    2.0 * gap + s.icon_3xl + gap + 2.0 * s.line_md + gap + s.control_sm + 2.0 * t.shape.border_1
}

/// A curated card with a note is a line taller.
pub fn note_height() -> f32 {
    let s = ewe::theme::tokens().size;
    s.space_s + s.space_xs + s.line_xs
}

/// The column minimum (`--col`: 6 × control-lg + space-md, the App card's
/// 208px) and the gap (`--vgrid-gap`).
pub fn column_min() -> f32 {
    let s = ewe::theme::tokens().size;
    6.0 * s.control_lg + s.space_md
}
pub fn gap() -> f32 {
    let s = ewe::theme::tokens().size;
    s.space_s + s.space_xs
}

/// A source badge: AUR `warning`, a repository neutral (ewe's `accent`), eep
/// `accent`, AppImages `info`.
fn source_badge<'a>(item: &Item) -> Element<'a, Message> {
    let (tone, label) = match item.kind {
        Kind::Pkg if item.is_aur() => (Tone::Warning, "AUR".to_string()),
        Kind::Pkg => (
            if item.is_ewe() {
                Tone::Accent
            } else {
                Tone::Neutral
            },
            if item.section.is_empty() {
                "pacman".to_string()
            } else {
                item.section.clone()
            },
        ),
        Kind::Eep => (Tone::Accent, "eep".into()),
        Kind::AppImage => (Tone::Info, "AppImage".into()),
    };
    badge(label).tone(tone).into()
}

/// The meta line beside the badge.
fn meta(item: &Item) -> String {
    match item.kind {
        Kind::Pkg => item.version.clone(),
        Kind::Eep => [item.version.clone(), format_bytes(item.download_size)]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        Kind::AppImage => item
            .categories
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(" · "),
    }
}

/// The line under the name.
fn developer(item: &Item) -> String {
    match item.kind {
        Kind::Pkg if item.is_aur() => "Arch User Repository".into(),
        Kind::Pkg if item.is_ewe() => "ewe".into(),
        Kind::Pkg => "Arch package".into(),
        Kind::Eep => match item.app_kind.as_str() {
            "cli" => "Command-line tool".into(),
            "tool" => "Tool".into(),
            _ => String::new(),
        },
        Kind::AppImage => item.author.clone(),
    }
}

/// The icon and the titles.
fn top<'a>(app: &Komble, item: &Item, dev: String) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut titles = Column::new().spacing(s.space_xxs).width(Length::Fill);
    titles = titles.push(
        ellipsis(item.name.clone())
            .style(Type::H4)
            .class(TextClass::Primary)
            .width(Length::Fill),
    );
    if !dev.is_empty() {
        titles = titles.push(
            ellipsis(dev)
                .style(Type::Caption)
                .class(TextClass::Muted)
                .width(Length::Fill),
        );
    }
    row![
        app_icon(app, &item.name, &item.icon, item.is_pkg(), Side::Lg),
        titles
    ]
    .spacing(s.space_s + s.space_xs)
    .align_y(Alignment::Start)
    .into()
}

/// Two lines of summary, two lines tall even when shorter (cards line up:
/// `min-height`, a strut, as iced has none), growing when the card is taller
/// than its content (`flex: 1`).
fn summary<'a>(desc: &str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let words = if desc.is_empty() {
        "No description.".to_string()
    } else {
        desc.to_string()
    };
    row![
        ewe::iced::widget::space().height(2.0 * s.line_md),
        ellipsis(words)
            .lines(2)
            .style(Type::Body)
            .class(TextClass::Secondary)
            .width(Length::Fill),
    ]
    .height(Length::Fill)
    .width(Length::Fill)
    .into()
}

/// The small label beside a spinner or over a bar (`.busy`, the progress
/// label): 12px `text-muted`.
fn quiet<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    text(words)
        .size(s.font_s)
        .line_height(ewe::iced::Pixels(s.line_s))
        .class(TextClass::Muted)
        .wrapping(text::Wrapping::None)
        .into()
}

/// The card's frame: a button that opens the app's page, a Tab stop with the
/// ring outside.
fn frame<'a>(content: Element<'a, Message>, item: &Item, height: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    // border-box: the 1px border, then the 12px padding
    let pad = t.size.space_s + t.size.space_xs + t.shape.border_1;
    let open = Message::Open(Box::new(item.clone()));
    let b = iced_button(
        container(content)
            .padding(pad)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .padding(0)
    .width(Length::Fill)
    .height(height)
    .on_press(open.clone())
    .class(style::card());
    ewe::focus::focusable(b)
        .on_activate(open)
        .ring(ewe::focus::Ring::Outside)
        .radius(t.shape.rounded)
        .into()
}

/// Discover's card for a catalog, repository, AUR or eep app.
pub fn app_card<'a>(app: &Komble, item: &Item, height: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let store = &app.store;
    let live = store.live(item);
    let prog = store.progress.get(&item.id).cloned();
    let eep_verb = if item.is_eep() {
        store.eep_busy.get(&item.id).cloned()
    } else {
        None
    };
    let busy = if item.is_pkg() {
        store.busy_pkgs.contains(&item.pkg)
    } else {
        eep_verb.is_some()
    };
    let installed = store.installed(item);
    let doing = match eep_verb.as_deref() {
        Some("remove") => "Removing",
        Some("update") => "Updating",
        _ => "Installing",
    };
    let pct = prog.as_ref().and_then(|p| p.percent());

    let foot: Element<'a, Message> = if prog.is_some() || busy {
        let label = if prog.as_ref().is_some_and(|p| p.integrating) {
            "Adding to the app menu…".to_string()
        } else {
            match pct {
                Some(p) => format!("{doing}… {p}%"),
                None => format!("{doing}…"),
            }
        };
        let bar: Element<'a, Message> = match pct {
            Some(p) => progress(p as f32).into(),
            None => ewe::widget::progress::indeterminate().into(),
        };
        column![quiet(label), bar]
            .spacing(s.space_xs)
            .width(Length::Fill)
            .into()
    } else {
        let mut m = row![source_badge(item)]
            .spacing(s.space_xs)
            .align_y(Alignment::Center)
            .width(Length::Fill);
        let line = meta(live);
        if !line.is_empty() {
            m = m.push(
                ellipsis(line)
                    .style(Type::Caption)
                    .class(TextClass::Muted)
                    .width(Length::Fill),
            );
        }
        let trail: Element<'a, Message> = if item.is_eep() && installed && live.update {
            button("Update")
                .size(ControlSize::Sm)
                .on_press(Message::Ops(Op::Update(Box::new(item.clone()))))
                .into()
        } else if installed {
            badge("Installed").tone(Tone::Success).into()
        } else if item.is_eep() && !live.unavailable.is_empty() {
            tooltip(badge("Unavailable"), live.unavailable.clone()).into()
        } else if item.is_aur() {
            button("Review…")
                .variant(Variant::Primary)
                .size(ControlSize::Sm)
                .on_press(Message::Ops(Op::Review(item.pkg.clone())))
                .into()
        } else {
            button("Install")
                .variant(Variant::Primary)
                .size(ControlSize::Sm)
                .on_press(Message::Ops(Op::Install(Box::new(item.clone()))))
                .into()
        };
        row![m, trail]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .height(s.control_sm)
            .into()
    };
    let content = column![
        top(app, item, developer(item)),
        summary(&item.plain_desc),
        foot
    ]
    .spacing(s.space_s + s.space_xs)
    .height(Length::Fill)
    .width(Length::Fill);
    frame(content.into(), item, height)
}

/// A curated "Popular" card: the same anatomy, the curated line and note, the
/// same install paths (an AUR app goes to its PKGBUILD review).
pub fn curated_card<'a>(
    app: &Komble,
    app_entry: &crate::model::curated::CuratedApp,
    height: f32,
) -> Element<'a, Message> {
    use crate::model::curated::Source;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let item = Item::from_curated(app_entry);
    let store = &app.store;
    let prog = store.progress.get(&item.id);
    let busy = item.is_pkg() && store.busy_pkgs.contains(&item.pkg);
    let installed = store.curated_installed(&item);
    let (tone, label) = match app_entry.source {
        Source::Aur => (Tone::Warning, "AUR"),
        Source::Repo => (Tone::Neutral, "Repository"),
        Source::AppImage => (Tone::Info, "AppImage"),
    };
    let m = row![badge(label).tone(tone)]
        .spacing(s.space_xs)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    let trail: Element<'a, Message> = if prog.is_some() || busy {
        row![spinner().size(IconSize::Md), quiet("Installing…".into())]
            .spacing(s.space_xs)
            .align_y(Alignment::Center)
            .into()
    } else if installed {
        badge("Installed").tone(Tone::Success).into()
    } else if app_entry.source == Source::Aur {
        button("Review…")
            .variant(Variant::Primary)
            .size(ControlSize::Sm)
            .on_press(Message::Ops(Op::Review(item.pkg.clone())))
            .into()
    } else {
        // CuratedCard names a package by its package in the toasts
        button("Install")
            .variant(Variant::Primary)
            .size(ControlSize::Sm)
            .on_press(Message::Ops(Op::InstallCurated(Box::new(item.clone()))))
            .into()
    };
    let foot = row![m, trail]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .height(s.control_sm);
    let mut content = column![top(app, &item, String::new()), summary(&app_entry.desc)]
        .spacing(s.space_s + s.space_xs)
        .height(Length::Fill)
        .width(Length::Fill);
    if let Some(note) = &app_entry.note {
        content = content.push(ewe::typography::caption(note.clone()).class(TextClass::Muted));
    }
    content = content.push(foot);
    frame(content.into(), &item, height)
}

/// Skeleton: the grid's own shape while the catalog loads.
pub fn skeleton_card<'a>() -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let gap = s.space_s + s.space_xs;
    // the skeleton's text and title bars keep their own 4px above and below
    // (`.ewe-skel--text` / `--title`)
    let text_bar = |f: f32| skeleton(SkeletonShape::Text).fraction(f);
    let title_bar = |f: f32| skeleton(SkeletonShape::Title).fraction(f);
    let top = row![
        skeleton(SkeletonShape::Block)
            .width(s.icon_3xl)
            .height(s.icon_3xl),
        column![title_bar(0.6), text_bar(0.4)]
            .spacing(s.space_xxs)
            .width(Length::Fill),
    ]
    .spacing(gap);
    // the summary keeps its two-line minimum, the foot its control-sm, the
    // line centred in it
    let summary = container(column![text_bar(1.0), text_bar(11.0 / 12.0)]).height(2.0 * s.line_md);
    let foot = container(text_bar(0.6))
        .height(s.control_sm)
        .center_y(s.control_sm);
    let body = column![top, summary, foot].spacing(gap).width(Length::Fill);
    container(body)
        .padding(gap + t.shape.border_1)
        .width(Length::Fill)
        .height(height())
        .class(style::card_still())
        .into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_card_is_the_measured_158px() {
        let _pin = ewe::test::dark();
        assert_eq!(super::height(), 158.0);
        assert_eq!(super::column_min(), 208.0);
    }
}
