//! The app's page (AppDetail.svelte), as a large Dialog over the window: the
//! head (the 64px icon, the name, a meta line, the actions, a close button)
//! over a line, then the body that scrolls — what the app still needs, the
//! description, its categories, the installed and available versions.

use ewe::iced::widget::{Column, Row, column, container, row, rule, scrollable, text};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::typography::styled;
use ewe::widget::{Variant, badge, button, icon_button, inline_alert, key_value, kv, progress};

use super::Layout;
use super::icon::{Side, app_icon};
use crate::app::{Detail, Komble, Message, Op};
use crate::model::format::{format_bytes, strip_html_keep_breaks};
use crate::model::{Item, Kind};

fn small<'a>(words: String, mono: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let t = text(words)
        .size(s.font_s)
        .line_height(ewe::iced::Pixels(s.line_s))
        .class(TextClass::Muted);
    if mono {
        t.font(ewe::font::MONO).into()
    } else {
        t.into()
    }
}

/// The meta line: the source badge and what is known about the version.
fn meta<'a>(app: &Komble, d: &Detail, item: &Item, live: &Item) -> Vec<Element<'a, Message>> {
    let mut m: Vec<Element<'a, Message>> = Vec::new();
    let info = |k: &str| {
        d.pkg_info
            .as_ref()
            .and_then(|v| v.get(k))
            .and_then(|v| v.as_str())
            .map(String::from)
    };
    match item.kind {
        Kind::Pkg => {
            let (tone, label) = if item.is_aur() {
                (Tone::Warning, "AUR".to_string())
            } else if item.is_ewe() {
                (Tone::Accent, "ewe".to_string())
            } else {
                let sec = info("section")
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| item.section.clone());
                (
                    Tone::Neutral,
                    if sec.is_empty() {
                        "Repository".into()
                    } else {
                        sec
                    },
                )
            };
            m.push(badge(label).tone(tone).into());
            if d.loading {
                m.push(small("Loading details…".into(), false));
            } else if d.pkg_info.is_some() {
                m.push(small(info("version").unwrap_or_default(), true));
                let kb = d
                    .pkg_info
                    .as_ref()
                    .and_then(|v| v.get("installedSizeKb"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if kb > 0 {
                    m.push(small(
                        format!("{} installed", format_bytes(kb * 1024)),
                        false,
                    ));
                }
            } else if !item.version.is_empty() {
                m.push(small(item.version.clone(), true));
            }
        }
        Kind::Eep => {
            m.push(badge("eep").tone(Tone::Accent).into());
            match &live.installed_version {
                Some(v) if !v.is_empty() => m.push(small(v.clone(), true)),
                _ if !live.version.is_empty() => m.push(small(live.version.clone(), true)),
                _ => {}
            }
            if live.installed_version.is_none() && live.download_size > 0 {
                m.push(small(
                    format!("{} download", format_bytes(live.download_size)),
                    false,
                ));
            }
            if live.disk > 0 {
                m.push(small(format!("{} on disk", format_bytes(live.disk)), false));
            }
        }
        Kind::AppImage => {
            m.push(badge("AppImage").tone(Tone::Info).into());
            if !item.author.is_empty() {
                m.push(small(format!("by {}", item.author), false));
            }
            if !item.license.is_empty() {
                m.push(small(item.license.clone(), false));
            }
            if d.loading {
                m.push(small("Checking the latest version…".into(), false));
            } else if let Some(r) = &d.release {
                m.push(small(r.version.clone(), true));
                if let Some(size) = r.assets.first().map(|a| a.size).filter(|s| *s > 0) {
                    m.push(small(format_bytes(size), false));
                }
            }
        }
    }
    if to_applications(app, item) {
        m.push(small("Installs to Applications".into(), false));
    }
    m
}

/// Where it will live: eep puts an app in Applications (the way the back end
/// picks: the twin's source, or `eep add` for any other AppImage).
fn to_applications(app: &Komble, item: &Item) -> bool {
    let st = &app.store;
    if st.installed(item) {
        return false;
    }
    if item.is_eep() {
        return true;
    }
    match st.twin(item) {
        Some(t) if t.unavailable.is_empty() => {
            st.eep_ready.get(&t.eep_source).copied().unwrap_or(false)
        }
        _ => !item.is_pkg() && st.eep_ready.get("appimage").copied().unwrap_or(false),
    }
}

fn actions<'a>(app: &Komble, d: &Detail, item: &Item, live: &Item) -> Vec<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let st = &app.store;
    let installed = st.installed(item);
    let eep_verb = if item.is_eep() {
        st.eep_busy.get(&item.id).cloned()
    } else {
        None
    };
    let busy = if item.is_pkg() {
        st.busy_pkgs.contains(&item.pkg)
    } else {
        eep_verb.is_some()
    };
    let prog = st.progress.get(&item.id).cloned();
    let pct = prog.as_ref().and_then(|p| p.percent());
    let mut a: Vec<Element<'a, Message>> = Vec::new();
    let boxed = || Box::new(item.clone());
    if installed {
        a.push(badge("Installed").tone(Tone::Success).icon("check").into());
        if item.is_eep() && (live.update || eep_verb.as_deref() == Some("update")) {
            let b = if eep_verb.as_deref() == Some("update") {
                button(match pct {
                    Some(p) => format!("Updating… {p}%"),
                    None => "Updating…".into(),
                })
                .loading(true)
            } else {
                button(format!("Update to {}", live.version))
                    .icon("download")
                    .on_press_maybe((!busy).then(|| Message::Ops(Op::Update(boxed()))))
            };
            a.push(b.variant(Variant::Primary).size(ControlSize::Sm).into());
        }
        // two steps: the first press arms it (4 s), the second removes
        let label = if eep_verb.as_deref() == Some("remove") {
            "Removing…".to_string()
        } else if d.confirming {
            format!("Remove {}", item.name)
        } else {
            "Remove".into()
        };
        a.push(
            button(label)
                .icon("trash-2")
                .variant(if d.confirming {
                    Variant::Danger
                } else {
                    Variant::Secondary
                })
                .size(ControlSize::Sm)
                .on_press_maybe((!busy).then(|| Message::Ops(Op::Remove(boxed()))))
                .into(),
        );
    } else if busy || prog.is_some() {
        let label = if prog.as_ref().is_some_and(|p| p.integrating) {
            "Adding to the app menu…"
        } else if prog.is_some() {
            "Downloading…"
        } else {
            "Installing…"
        };
        let mut bar = match pct {
            Some(p) => progress(p as f32).label(label).value_text(format!("{p}%")),
            None => ewe::widget::progress::indeterminate().label(label),
        };
        bar = bar.width(8.0 * s.control_lg);
        a.push(bar.into());
    } else {
        let b = if item.is_aur() {
            button("Review PKGBUILD…")
                .icon("file-code")
                .on_press(Message::Ops(Op::Review(item.pkg.clone())))
        } else {
            button("Install").icon("download").on_press_maybe(
                (!(item.is_eep() && !live.unavailable.is_empty()))
                    .then(|| Message::Ops(Op::Install(boxed()))),
            )
        };
        a.push(b.variant(Variant::Primary).into());
    }
    let link = |label: &'static str, url: String| -> Element<'a, Message> {
        button(label)
            .trailing_icon("external-link")
            .variant(Variant::Ghost)
            .size(ControlSize::Sm)
            .on_press(Message::Link(url))
            .into()
    };
    if item.is_eep() && !live.homepage.is_empty() {
        a.push(link("Homepage", live.homepage.clone()));
    }
    let home = d
        .pkg_info
        .as_ref()
        .and_then(|v| v.get("homepage"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if item.is_pkg() && !home.is_empty() {
        a.push(link("Homepage", home.to_string()));
    }
    // the catalog item's own GitHub page: the one an AM recipe names is kept
    // for the install (d.github) but the page never showed it
    if !item.is_pkg()
        && let Some(gh) = item.github.clone()
    {
        a.push(link("GitHub", gh));
    }
    if !item.is_pkg()
        && let Some(dl) = item.download.clone()
    {
        a.push(link("Download page", dl));
    }
    a
}

fn wrap<'a>(parts: Vec<Element<'a, Message>>, gap_x: f32, gap_y: f32) -> Element<'a, Message> {
    Row::with_children(parts)
        .spacing(gap_x)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(gap_y)
        .into()
}

pub fn view<'a>(app: &'a Komble, d: &'a Detail, layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let item = &d.item;
    let live = app.store.live(item);

    let mut titles = Column::new().spacing(s.space_xs).width(Length::Fill);
    titles = titles.push(styled(Type::H3, item.name.clone()).class(TextClass::Primary));
    titles = titles.push(wrap(meta(app, d, item, live), s.space_s, s.space_xs));
    titles = titles.push(
        container(wrap(actions(app, d, item, live), s.space_s, s.space_s)).padding(Padding {
            top: s.space_s - s.space_xs,
            ..Padding::ZERO
        }),
    );
    if !d.error.is_empty() {
        titles =
            titles.push(styled(Type::Body, d.error.clone()).class(TextClass::Tone(Tone::Warning)));
    }
    let head = row![
        app_icon(app, &item.name, &item.icon, item.is_pkg(), Side::Xl),
        titles,
        icon_button("x", "Close")
            .size(ControlSize::Sm)
            .on_press(Message::CloseDetail),
    ]
    .spacing(s.space_s + s.space_xs)
    .align_y(Alignment::Start);

    let mut body = Column::new()
        .spacing(s.space_s + s.space_xs)
        .width(Length::Fill);
    let fixing = app.store.fixing.as_deref();
    for n in &d.needs {
        // `.need { margin: space-s 0 }`; one fix at a time ("Getting it…")
        let fix = Op::FixNeed {
            need: n.id.clone(),
            app: item.name.clone(),
            key: if item.is_pkg() {
                item.pkg.clone()
            } else {
                item.id.clone()
            },
        };
        let label = if fixing == Some(n.id.as_str()) {
            "Getting it…".to_string()
        } else {
            n.action.clone()
        };
        body = body.push(
            container(
                inline_alert(Tone::Warning, n.title.clone())
                    .description(n.detail.clone())
                    .action(
                        button(label)
                            .icon("download")
                            .variant(Variant::Primary)
                            .size(ControlSize::Sm)
                            .on_press_maybe(fixing.is_none().then_some(Message::Ops(fix))),
                    ),
            )
            .padding(Padding::from([s.space_s, 0.0])),
        );
    }
    let desc = match item.kind {
        Kind::Pkg => d
            .pkg_info
            .as_ref()
            .and_then(|v| v.get("description"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| item.plain_desc.clone()),
        Kind::Eep => item.plain_desc.clone(),
        // an AM entry keeps its HTML only when it has some (model/item.rs)
        Kind::AppImage if item.description.is_empty() => item.plain_desc.clone(),
        Kind::AppImage => strip_html_keep_breaks(&item.description),
    };
    let desc = if desc.is_empty() {
        "No description.".to_string()
    } else {
        desc
    };
    body = body.push(styled(Type::Body, desc).class(TextClass::Secondary));
    if !item.is_pkg() && !item.categories.is_empty() {
        body = body.push(wrap(
            item.categories
                .iter()
                .map(|c| badge(c.clone()).into())
                .collect(),
            s.space_xs,
            s.space_xs,
        ));
    }
    let versions = |installed: String, available: String| -> Element<'a, Message> {
        key_value([
            kv("Installed", installed).mono(),
            kv("Available", available).mono(),
        ])
    };
    if item.is_eep()
        && let Some(v) = live.installed_version.clone().filter(|_| live.update)
    {
        body = body.push(versions(v, live.version.clone()));
    }
    if item.is_pkg()
        && let Some(info) = &d.pkg_info
    {
        let g = |k: &str| {
            info.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        if !g("installedVersion").is_empty() && g("installedVersion") != g("version") {
            body = body.push(versions(g("installedVersion"), g("version")));
        }
    }

    let card = column![
        container(head).padding(s.space_md).width(Length::Fill),
        rule::horizontal(t.shape.border_1),
        scrollable(container(body).padding(s.space_md).width(Length::Fill)).height(Length::Shrink),
    ]
    .width(Length::Fill);
    // `.ewe-dialog--lg`: 17 × control-lg + space-md (560), at most the window
    // less 16px a side
    let width = (17.0 * s.control_lg + s.space_md).min(layout.width - 2.0 * s.space_md);
    container(card)
        .width(width)
        .max_height(layout.height - 2.0 * s.space_md)
        .clip(true)
        .class(Container::Dialog)
        .into()
}
