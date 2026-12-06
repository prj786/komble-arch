//! Updates (Updates.svelte): the header's three actions (Refresh lists, Check
//! again, Update all), what a restart would finish, then one group per kind —
//! the ewe desktop (one Update button for all of it), AppImages, eep apps, the
//! system's packages (a whole upgrade, never one package: a partial update is
//! what breaks Arch) — and the checks that did not finish. The system list
//! can run to hundreds of packages: its rows are built only near the view.

use ewe::iced::Pixels;
use ewe::iced::widget::{Column, Row, column, container, text};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::widget::{Variant, badge, button, header_bar, inline_alert, spinner, tooltip};

use super::Layout;
use super::installed::{RowSize, busy, compact_empty, row_of, row_title, trail, windowed};
use super::parts::{group, group_head, page, well};
use crate::app::{Komble, Message};
use crate::model::format::format_bytes;
use crate::model::names::display_name;
use crate::model::updates::{Msg as M, Updates};

fn wrap(m: M) -> Message {
    Message::Updates(m)
}

/// A piece of a row's line (`.ewe-row__desc`, 12px muted): versions in Geist
/// Mono (`.ver`), the arrow between them 2px from each, a note in `warning`.
enum Span {
    Mono(String),
    Sans(String),
    Arrow,
    Warning(String),
}

fn spans<'a>(parts: Vec<Span>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let piece = |words: String, mono: bool| {
        let t = text(words)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .wrapping(ewe::iced::widget::text::Wrapping::None);
        if mono { t.font(ewe::font::MONO) } else { t }
    };
    let mut line = Row::new().align_y(Alignment::Center);
    for p in parts {
        let piece_el: Element<'a, Message> = match p {
            Span::Mono(w) => piece(w, true).class(TextClass::Muted).into(),
            Span::Sans(w) => piece(w, false).class(TextClass::Muted).into(),
            Span::Arrow => container(piece("→".into(), true).class(TextClass::Muted))
                .padding(Padding::from([0.0, s.space_xxs]))
                .into(),
            Span::Warning(w) => piece(w, false).class(TextClass::Tone(Tone::Warning)).into(),
        };
        line = line.push(piece_el);
    }
    container(line).width(Length::Fill).clip(true).into()
}

/// `.ewe-empty--compact` with a spinner in the disc: "Checking…".
fn checking<'a>() -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        column![
            container(spinner().size(IconSize::Md))
                .center(s.control_lg)
                .class(Container::Disc(Tone::Neutral)),
            styled(Type::BodyStrong, "Checking…").class(TextClass::Primary),
        ]
        .spacing(s.space_xs)
        .align_x(Alignment::Center),
    )
    .padding(Padding::from([s.space_md, s.space_s]))
    .center_x(Length::Fill)
    .into()
}

/// A group's empty well: checking, or up to date.
fn quiet<'a>(u: &Updates, done: &'static str) -> Element<'a, Message> {
    if u.checking {
        checking()
    } else {
        compact_empty("check-circle-2", done.into(), None, None)
    }
}

/// "N update(s)".
fn updates_word(n: usize) -> String {
    if n == 1 {
        "1 update".into()
    } else {
        format!("{n} updates")
    }
}

/// `.note` beside a button in a group's foot (no inset there).
fn foot_note<'a>(words: &'static str) -> Element<'a, Message> {
    container(ewe::typography::caption(words).class(TextClass::Muted))
        .width(Length::Fill)
        .into()
}

/// `.note` under a group: 8px in.
fn note<'a>(words: &'static str) -> Element<'a, Message> {
    super::parts::note(words)
}

/// `.log`: update.sh's lines in Geist Mono on the sunken surface.
fn log<'a>(lines: &[String]) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let body = text(lines.join("\n"))
        .size(s.font_xs)
        .line_height(Pixels(s.line_s))
        .font(ewe::font::MONO)
        .class(TextClass::Secondary);
    container(
        ewe::iced::widget::scrollable(container(body).padding(s.space_s).width(Length::Fill))
            .anchor_bottom()
            .height(Length::Shrink),
    )
    .max_height(8.0 * s.control_lg)
    .width(Length::Fill)
    .class(Container::custom(|th: &ewe::theme::Theme| {
        let tk = th.tokens();
        ewe::iced::widget::container::Style {
            background: Some(ewe::theme::bg(tk.color.surface_sunken)),
            border: ewe::theme::outline(
                tk.color.border_subtle,
                tk.shape.border_1,
                tk.shape.primary,
            ),
            ..Default::default()
        }
    }))
    .into()
}

fn desktop_group<'a>(app: &'a Komble) -> Option<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let u = &app.updates;
    let rows = u.desktop_rows();
    if rows.is_empty() {
        return None;
    }
    let n = u.desktop_updates();
    let title = format!(
        "ewe desktop · {}",
        if n > 0 {
            updates_word(n)
        } else {
            "up to date".into()
        }
    );
    let well_rows: Vec<Element<'a, Message>> = rows
        .iter()
        .map(|r| {
            let mut parts = Vec::new();
            if display_name(&r.id) != r.id {
                parts.push(Span::Mono(format!("{} · ", r.id)));
            }
            parts.push(Span::Mono(r.current.clone()));
            if r.update {
                parts.push(Span::Arrow);
                parts.push(Span::Mono(r.latest.clone()));
            }
            if !r.note.is_empty() {
                parts.push(Span::Warning(format!(" · {}", r.note)));
            }
            let mark: Element<'a, Message> = if app.store.progress.contains_key(&r.id) {
                busy("Working…".into())
            } else if r.update {
                badge("Update").tone(Tone::Warning).into()
            } else {
                badge("Up to date").tone(Tone::Success).into()
            };
            row_of(
                None,
                row_title(r.name.clone()),
                Some(spans(parts)),
                Some(trail(vec![mark])),
                RowSize::Default,
            )
        })
        .collect();
    let mut col = Column::new()
        .spacing(s.space_s)
        .push(group_head(title, None))
        .push(well(well_rows));
    if n > 0 {
        let busy_any = u.busy_any();
        let via_repo = u.desktop_via_repo();
        let mut foot = Row::new().spacing(s.space_s).align_y(Alignment::Center);
        if via_repo {
            foot = foot.push(foot_note(
                "Delivered by the [ewe] repository, so it updates with the system.",
            ));
        } else {
            foot = foot.push(ewe::iced::widget::space().width(Length::Fill));
        }
        if u.ewe_needs_terminal {
            foot = foot.push(
                button("Update in a terminal…")
                    .icon("terminal")
                    .size(ControlSize::Sm)
                    .on_press(wrap(M::UpdateInTerminal)),
            );
        }
        let label = if u.ewe_working || (u.working && via_repo) {
            "Updating…"
        } else if u.desktop_only_via_repo() {
            "Update system"
        } else {
            "Update desktop"
        };
        foot = foot.push(
            button(label)
                .size(ControlSize::Sm)
                .on_press_maybe((!busy_any).then_some(wrap(M::UpdateDesktop))),
        );
        col = col.push(foot);
    }
    if !u.ewe_log.is_empty() {
        col = col.push(log(&u.ewe_log));
    }
    Some(col.into())
}

fn appimage_group<'a>(app: &'a Komble) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let u = &app.updates;
    let list = u.appimages();
    let rows: Vec<Element<'a, Message>> = if list.is_empty() {
        vec![quiet(u, "Your AppImages are up to date")]
    } else {
        list.iter()
            .map(|a| {
                let act: Element<'a, Message> = match app.store.progress.get(&a.id) {
                    Some(p) => busy(if p.integrating {
                        "Adding to the app menu…".into()
                    } else {
                        match p.percent() {
                            Some(n) => format!("Updating… {n}%"),
                            None => "Updating…".into(),
                        }
                    }),
                    // asked for, its release still resolving (no progress yet)
                    None if app.appimage_busy(&a.id) => busy("Updating…".into()),
                    None => button("Update")
                        .icon("download")
                        .size(ControlSize::Sm)
                        .on_press(wrap(M::UpdateAppImage(a.id.clone())))
                        .into(),
                };
                row_of(
                    None,
                    row_title(a.name.clone()),
                    Some(spans(vec![
                        Span::Mono(a.current.clone()),
                        Span::Arrow,
                        Span::Mono(a.latest.clone()),
                    ])),
                    Some(trail(vec![act])),
                    RowSize::Default,
                )
            })
            .collect()
    };
    column![
        group_head(format!("AppImages · {}", list.len()), None),
        well(rows)
    ]
    .spacing(s.space_s)
    .into()
}

fn eep_group<'a>(app: &'a Komble) -> Option<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let u = &app.updates;
    let list = &u.info.eep;
    if !app.store.eep_on && list.is_empty() {
        return None;
    }
    let action = (list.len() > 1).then(|| {
        button(if u.eep_working {
            "Updating…"
        } else {
            "Update all"
        })
        .size(ControlSize::Sm)
        .on_press_maybe((!u.busy_any()).then_some(wrap(M::UpdateEepAll)))
        .into()
    });
    let rows: Vec<Element<'a, Message>> = if list.is_empty() {
        vec![quiet(u, "Your eep apps are up to date")]
    } else {
        list.iter()
            .map(|e| {
                let key = format!("eep:{}", e.id);
                // a rebuild keeps its version (newer libraries underneath);
                // eep's patches make the download smaller than the pieces
                let mut parts = if e.rebuild_only {
                    vec![Span::Mono(e.to.clone()), Span::Sans(", rebuilt".into())]
                } else {
                    vec![
                        Span::Mono(e.from.clone()),
                        Span::Arrow,
                        Span::Mono(e.to.clone()),
                    ]
                };
                if e.download > 0 {
                    parts.push(Span::Sans(format!(" · {}", format_bytes(e.download))));
                    if e.download_full > e.download {
                        parts.push(Span::Sans(format!(
                            " instead of {}",
                            format_bytes(e.download_full)
                        )));
                    }
                }
                let act: Element<'a, Message> = if app.store.eep_busy.contains_key(&key) {
                    busy(
                        match app.store.progress.get(&key).and_then(|p| p.percent()) {
                            Some(n) => format!("Updating… {n}%"),
                            None => "Updating…".into(),
                        },
                    )
                } else {
                    button("Update")
                        .icon("download")
                        .size(ControlSize::Sm)
                        .on_press_maybe((!u.eep_working).then(|| wrap(M::UpdateEep(e.id.clone()))))
                        .into()
                };
                row_of(
                    None,
                    row_title(e.name.clone()),
                    Some(spans(parts)),
                    Some(trail(vec![act])),
                    RowSize::Default,
                )
            })
            .collect()
    };
    Some(
        column![
            group_head(format!("eep apps · {}", list.len()), action),
            well(rows)
        ]
        .spacing(s.space_s)
        .into(),
    )
}

/// A system row's height (`.ewe-row--dense` with its two lines).
fn system_row_height() -> f32 {
    let s = ewe::theme::tokens().size;
    2.0 * s.space_xxs + s.line_md + s.line_xs
}

fn system_group<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let u = &app.updates;
    let pkgs: Vec<_> = u.system_pkgs().into_iter().cloned().collect();
    let n = pkgs.len();
    let action = (n > 0).then(|| {
        button(if u.working {
            "Updating…"
        } else {
            "Update system"
        })
        .size(ControlSize::Sm)
        .on_press_maybe((!u.busy_any()).then_some(wrap(M::UpdateSystem)))
        .into()
    });
    let body: Element<'a, Message> = if pkgs.is_empty() {
        if u.checking {
            checking()
        } else if u.contrib_missing() {
            compact_empty(
                "alert-triangle",
                "Repository updates unknown".into(),
                Some("Install pacman-contrib below to see them."),
                None,
            )
        } else {
            compact_empty(
                "check-circle-2",
                "Your system is up to date".into(),
                None,
                None,
            )
        }
    } else {
        let h = system_row_height();
        windowed(
            n,
            h,
            s.space_xxs,
            layout.height,
            &u.blocks,
            move |i| {
                let p = &pkgs[i];
                let mut parts = Vec::new();
                if display_name(&p.name) != p.name {
                    parts.push(Span::Mono(format!("{} · ", p.name)));
                }
                parts.extend([
                    Span::Mono(p.current.clone()),
                    Span::Arrow,
                    Span::Mono(p.latest.clone()),
                ]);
                let mark: Element<'a, Message> = if app.store.progress.contains_key(&p.name) {
                    busy("Working…".into())
                } else if p.source == "aur" {
                    badge("AUR").tone(Tone::Warning).into()
                } else {
                    badge(p.source.clone()).into()
                };
                container(row_of(
                    None,
                    row_title(display_name(&p.name).to_string()),
                    Some(spans(parts)),
                    Some(trail(vec![mark])),
                    RowSize::Dense,
                ))
                .height(h)
                .into()
            },
            |b, near| Message::Updates(M::Block(b, near)),
        )
    };
    let mut col = Column::new()
        .spacing(s.space_s)
        .push(group_head(format!("System packages · {n}"), action))
        .push(well(vec![body]));
    if u.contrib_missing() {
        col = col.push(
            inline_alert(Tone::Warning, "Full system updates need pacman-contrib")
                .description(
                    "It provides checkupdates, the only safe way to list pending repository updates. Without it, only AUR and AppImage updates appear here.",
                )
                .action(
                    button(if u.fixing_contrib {
                        "Installing…"
                    } else {
                        "Install pacman-contrib"
                    })
                    .size(ControlSize::Sm)
                    .on_press_maybe((!u.fixing_contrib).then_some(wrap(M::InstallContrib))),
                ),
        );
    }
    if n > 0 {
        col = col.push(note(
            "Arch updates as a whole. Updating single packages against a newer database is a partial update, which Arch doesn’t support.",
        ));
    }
    col.into()
}

pub fn view<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let u = &app.updates;
    let busy_any = u.busy_any();
    let refresh = tooltip(
        button("Refresh lists")
            .variant(Variant::Ghost)
            .on_press_maybe((!busy_any).then_some(wrap(M::RefreshLists))),
        "Read the package databases again (checkupdates, never pacman -Sy)",
    );
    let check = if u.checking {
        button("Checking…").loading(true)
    } else {
        button("Check again")
            .icon("refresh-cw")
            .on_press_maybe((!busy_any).then_some(wrap(M::Check)))
    };
    let mut header = header_bar("Updates")
        .page()
        .subtitle(u.subtitle())
        .action(refresh)
        .action(check);
    if u.total() > 0 {
        let all = if u.updating_all {
            button("Updating…").loading(true)
        } else {
            button("Update all")
                .icon("download")
                .on_press_maybe((!busy_any).then_some(wrap(M::UpdateAll)))
        };
        header = header.action(all.variant(Variant::Primary));
    }
    let mut blocks: Vec<Element<'a, Message>> = vec![header.into()];
    if let Some(r) = &app.store.restart_need {
        // kept until acted on: the restart dialog's "Later" leaves this
        let (title, act) = Updates::restart_words(&r.level);
        blocks.push(
            // Alert.svelte's accent tone wears the info glyph
            inline_alert(Tone::Accent, title)
                .icon("info")
                .description(r.reasons.join(" · "))
                .action(
                    button(act)
                        .variant(Variant::Primary)
                        .size(ControlSize::Sm)
                        .on_press(wrap(M::Restart)),
                )
                .into(),
        );
    }
    let mut groups: Vec<Element<'a, Message>> = Vec::new();
    groups.extend(desktop_group(app));
    groups.push(appimage_group(app));
    groups.extend(eep_group(app));
    groups.push(system_group(app, layout));
    if !u.info.errors.is_empty() {
        groups.push(
            column![
                group_head("Warnings".into(), None),
                inline_alert(Tone::Warning, "Some checks didn’t finish")
                    .description(u.info.errors.join("\n"))
            ]
            .spacing(s.space_s)
            .into(),
        );
    }
    // the first block sits right under the header; a group keeps 16px above
    let under_header = blocks.len() == 1;
    for (i, g) in groups.into_iter().enumerate() {
        blocks.push(if i == 0 && under_header { g } else { group(g) });
    }
    page(crate::model::updates::PAGE_ID, blocks)
}
