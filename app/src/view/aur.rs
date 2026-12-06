//! The AUR page (AurInstall.svelte): search the AUR, read a package's
//! PKGBUILD in full (the review gate), build it with makepkg as the person,
//! walk a restore's queue of AUR apps, and install a package file.
//!
//! Its messages ([`AurMsg`]) arrive in one arm of `Message`; [`update`] runs
//! them. Other pages open a review with [`review`] (`Op::Review`, For you's
//! queues). Everything that installs goes through `services::ops_shim` until
//! the ops slice's API takes it over.

use std::path::PathBuf;
use std::time::Duration;

use ewe::iced::widget::{
    Column, Row, column, container, rich_text, row, scrollable, space, span, text,
};
use ewe::iced::{Pixels, widget::Id};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::widget::{
    Variant, badge, button, checkbox, header_bar, icon_button, inline_alert, search_field, spinner,
    text_field, toast,
};
use komble_core::pacman::AurMeta;

use super::Layout;
use super::style;
use crate::app::{Komble, Message};
use crate::model::Page;
use crate::model::aur::{AurHit, SEARCH_PAUSE_MS, SHOWN, short_key};

/// The page's scroll box (the `-end` scenes scroll it to the bottom).
pub const PAGE: &str = "aur-page";

/// What the AUR page does.
#[derive(Debug, Clone)]
pub enum AurMsg {
    /// The search field changed.
    Query(String),
    /// A search's pause is over.
    Search(u64),
    Found(u64, Result<Vec<AurHit>, String>),
    /// "Review PKGBUILD" on a hit.
    Review(String),
    Pkgbuild(String, Result<String, String>),
    Meta(String, Option<AurMeta>),
    CloseReview,
    SkipPgp(bool),
    /// "I’ve read it, build and install" (refused unless the gate is open).
    Build,
    Built(String, Result<String, String>),
    ToggleLog,
    /// "Review the next" / "Skip to the next".
    Next,
    /// The queue's "Stop".
    StopQueue,
    LocalPath(String),
    Browse,
    Browsed(Option<Vec<PathBuf>>),
    InstallLocal,
    LocalInstalled(Result<String, String>),
}

fn msg(m: AurMsg) -> Message {
    Message::Aur(m)
}

/// Open the AUR page on `name`'s review (`aurReview`): the search filled
/// with its name, its PKGBUILD fetched. `queue`, when given, is the rest of
/// a restore's AUR list (`aurQueue`); `None` leaves the queue as it is.
pub fn review(app: &mut Komble, name: String, queue: Option<Vec<String>>) -> Task<Message> {
    if let Some(q) = queue {
        app.aur.queue = q;
    }
    app.detail = None;
    app.page = Page::Aur;
    open_review(app, name)
}

/// A package file handed over (a drop, `komble <file>`): the AUR page with
/// it in the installer (`droppedPkg`).
pub fn take_package(app: &mut Komble, path: String) -> Task<Message> {
    app.aur.local_path = path;
    app.detail = None;
    app.page = Page::Aur;
    Task::none()
}

/// A review handed over (`aurReview`, the queue's next): the search filled
/// with `name` and run now, and its review opened.
fn open_review(app: &mut Komble, name: String) -> Task<Message> {
    let seq = app.aur.typed(name.clone());
    Task::batch([search(app, seq), start_review(app, name)])
}

/// Open `name`'s review (a hit's "Review PKGBUILD"): its PKGBUILD and, beside
/// it, its .SRCINFO, whose absence never blocks the review.
fn start_review(app: &mut Komble, name: String) -> Task<Message> {
    app.aur.review(&name);
    let b = &app.backend;
    let (n1, n2) = (name.clone(), name.clone());
    Task::batch([
        b.aur_pkgbuild(name.clone())
            .map(move |r| msg(AurMsg::Pkgbuild(n1.clone(), r))),
        b.aur_srcinfo(name)
            .map(move |m| msg(AurMsg::Meta(n2.clone(), m))),
    ])
}

fn search(app: &mut Komble, seq: u64) -> Task<Message> {
    match app.aur.search_now(seq) {
        Some(q) => app
            .backend
            .aur_search(q)
            .map(move |r| msg(AurMsg::Found(seq, r))),
        None => Task::none(),
    }
}

pub fn update(app: &mut Komble, m: AurMsg) -> Task<Message> {
    match m {
        AurMsg::Query(q) => {
            let seq = app.aur.typed(q);
            Task::future(async move {
                tokio::time::sleep(Duration::from_millis(SEARCH_PAUSE_MS)).await;
                msg(AurMsg::Search(seq))
            })
        }
        AurMsg::Search(seq) => search(app, seq),
        AurMsg::Found(seq, r) => {
            if let Some(e) = app.aur.found(seq, r) {
                app.toasts.push(danger(&e));
            }
            Task::none()
        }
        AurMsg::Review(name) => start_review(app, name),
        AurMsg::Pkgbuild(name, r) => {
            if let Some(e) = app.aur.pkgbuild_read(&name, r) {
                app.toasts.push(danger(&e));
            }
            Task::none()
        }
        AurMsg::Meta(name, meta) => {
            app.aur.meta_read(&name, meta);
            Task::none()
        }
        AurMsg::CloseReview => {
            app.aur.close_review();
            Task::none()
        }
        AurMsg::SkipPgp(on) => {
            if !app.aur.building {
                app.aur.skip_pgp = on;
            }
            Task::none()
        }
        AurMsg::Build => match app.aur.start_build() {
            Some((name, skip)) => {
                let n = name.clone();
                app.backend
                    .aur_install(name, skip)
                    .map(move |r| msg(AurMsg::Built(n.clone(), r)))
            }
            None => Task::none(),
        },
        AurMsg::Built(name, r) => {
            let next = app.aur.built(&name, &r);
            let note = match &r {
                Ok(_) => success(&format!("Installed **{name}**")),
                Err(e) => danger(e),
            };
            app.toasts.push(note);
            let refresh = refresh(app, r.is_ok());
            match next {
                Some(n) => Task::batch([refresh, open_review(app, n)]),
                None => refresh,
            }
        }
        AurMsg::ToggleLog => {
            app.aur.show_log = !app.aur.show_log;
            Task::none()
        }
        AurMsg::Next => match app.aur.pop_queue() {
            Some(n) => open_review(app, n),
            None => Task::none(),
        },
        AurMsg::StopQueue => {
            app.aur.queue.clear();
            Task::none()
        }
        AurMsg::LocalPath(p) => {
            app.aur.local_path = p;
            Task::none()
        }
        AurMsg::Browse => ewe::dialog::open_file(
            ewe::dialog::OpenRequest::default().filter(
                ewe::dialog::FileFilter::new("Pacman package")
                    .glob("*.zst")
                    .glob("*.xz")
                    .glob("*.gz"),
            ),
        )
        .map(|r| msg(AurMsg::Browsed(r))),
        AurMsg::Browsed(Some(paths)) => {
            if let Some(p) = paths.first() {
                app.aur.local_path = p.to_string_lossy().into_owned();
            }
            Task::none()
        }
        AurMsg::Browsed(None) => Task::none(),
        AurMsg::InstallLocal => {
            if app.aur.local_path.is_empty() || app.aur.installing_local || app.aur.building {
                return Task::none();
            }
            app.aur.installing_local = true;
            app.backend
                .install_package_file(app.aur.local_path.clone())
                .map(|r| msg(AurMsg::LocalInstalled(r)))
        }
        AurMsg::LocalInstalled(r) => {
            app.aur.installing_local = false;
            match &r {
                Ok(_) => {
                    app.toasts.push(success("Installed the package"));
                    app.aur.local_path.clear();
                }
                Err(e) => {
                    app.toasts.push(danger(e));
                }
            }
            refresh(app, r.is_ok())
        }
    }
}

/// `refreshPkgs()` after a transaction: what is installed, read again.
fn refresh(app: &Komble, ok: bool) -> Task<Message> {
    if ok {
        app.backend.installed().map(|r| Message::Reply(Box::new(r)))
    } else {
        Task::none()
    }
}

/// The back end's `install-progress` / `install-log` for the open review.
pub fn event(app: &mut Komble, e: &crate::services::events::Event) {
    let id = e.payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    match e.name.as_str() {
        "install-progress" => {
            if let Some(stage) = e.payload.get("stage").and_then(|v| v.as_str()) {
                app.aur.progress(id, stage);
            }
        }
        "install-log" => {
            let log = e.payload.get("log").and_then(|v| v.as_str()).unwrap_or("");
            app.aur.build_log(id, log);
        }
        _ => {}
    }
}

// ── toasts (Toasts.svelte: the glyph per tone, the close button, 8 s for an error) ──

/// HTML collapses a message's line breaks into spaces; the toast is one line.
fn one_line(m: &str) -> String {
    m.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn success(m: &str) -> ewe::widget::Toast<Message> {
    toast(one_line(m))
        .icon("check-circle-2")
        .tone(Tone::Success)
        .close_button(true)
}

pub(crate) fn danger(m: &str) -> ewe::widget::Toast<Message> {
    toast(one_line(m))
        .icon("alert-circle")
        .tone(Tone::Danger)
        .timeout(Duration::from_secs(8)) // ewe-lint: allow (Toasts.svelte: 8 s for an error)
        .close_button(true)
}

pub(crate) fn info(m: &str) -> ewe::widget::Toast<Message> {
    toast(one_line(m)).icon("info").close_button(true)
}

// ── the page ─────────────────────────────────────────────────────────────

const DESC: &str = "Build packages from the Arch User Repository. Komble clones the package, runs makepkg as you (never as root), then installs the result with pacman.";

pub fn view<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let a = &app.aur;
    let mut blocks: Vec<Element<'a, Message>> = vec![
        header_bar("AUR").page().subtitle(DESC).into(),
        // The review gate. A PKGBUILD is a shell script that runs with the
        // person's privileges at build time, so it is shown in full before
        // anything executes.
        inline_alert(Tone::Warning, "Read the PKGBUILD before you build")
            .icon("alert-triangle")
            .description(
                "AUR packages are user-submitted and unreviewed. Komble shows you the PKGBUILD before it builds anything, because it runs on your machine.",
            )
            .into(),
        search_group(app),
    ];
    if !a.queue.is_empty() && !a.building {
        blocks.push(queue_alert(app));
    }
    if a.reviewing.is_some() {
        blocks.push(review_card(app));
    }
    blocks.push(local_group(app, layout));
    page(blocks)
}

fn search_group<'a>(app: &'a Komble) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let a = &app.aur;
    let mut col = Column::new()
        .spacing(s.space_s)
        .width(Length::Fill)
        .push(section("Search", None))
        .push(
            search_field("Search the AUR", a.query.clone())
                .on_input(|q| msg(AurMsg::Query(q)))
                .on_clear(msg(AurMsg::Query(String::new()))),
        );
    if a.searching {
        col = col.push(well(vec![row_box(busy("Searching…"), false)]));
    } else if !a.results.is_empty() {
        let rows = a
            .results
            .iter()
            .take(SHOWN)
            .map(|p| hit_row(p, a.reviewing.as_deref() == Some(p.name.as_str())))
            .collect();
        col = col.push(well(rows));
    }
    group(col)
}

/// A hit: the name and its version, the summary, "Installed" or the review button.
fn hit_row<'a>(p: &'a AurHit, selected: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let title = row![
        ewe::widget::ellipsis(p.name.clone())
            .style(Type::Body)
            .class(TextClass::Primary),
        ver_badge(&p.version),
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center);
    let texts = column![
        title,
        ewe::widget::ellipsis(p.summary.clone())
            .style(Type::Caption)
            .class(TextClass::Muted)
            .width(Length::Fill),
    ]
    .width(Length::Fill);
    let trail: Element<'a, Message> = if p.installed {
        badge("Installed").tone(Tone::Success).into()
    } else {
        button("Review PKGBUILD")
            .size(ControlSize::Sm)
            .on_press(msg(AurMsg::Review(p.name.clone())))
            .into()
    };
    let inner = row![texts, trail]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    row_box(inner.into(), selected)
}

/// `.ewe-row`: at least 32px, 4px × 8px inside, the accent wash when selected.
fn row_box<'a>(content: Element<'a, Message>, selected: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let line =
        row![space().height(s.control_lg - 2.0 * s.space_xs), content].align_y(Alignment::Center);
    let c = container(line)
        .padding(Padding::from([s.space_xs, s.space_s]))
        .width(Length::Fill);
    if selected {
        c.class(Container::fill_rounded(
            t.color.accent_subtle,
            t.shape.secondary,
        ))
        .into()
    } else {
        c.into()
    }
}

/// A version: a badge in Geist Mono (`.ver`).
fn ver_badge<'a>(v: &str) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let h = s.line_xs + 2.0 * t.shape.border_1;
    container(
        text(v.to_string())
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .font(ewe::iced::Font {
                weight: ewe::iced::font::Weight::Medium,
                ..ewe::font::MONO
            })
            .wrapping(ewe::iced::widget::text::Wrapping::None),
    )
    .padding(Padding::from([0.0, s.space_xs]))
    .height(h)
    .center_y(h)
    .class(Container::Badge {
        tone: Tone::Neutral,
        solid: false,
    })
    .into()
}

fn queue_alert<'a>(app: &'a Komble) -> Element<'a, Message> {
    let a = &app.aur;
    inline_alert(Tone::Accent, a.queue_title())
        .icon("info")
        .description(a.queue_line())
        .action(
            button(if a.reviewing.is_some() {
                "Skip to the next"
            } else {
                "Review the next"
            })
            .size(ControlSize::Sm)
            .on_press(msg(AurMsg::Next)),
        )
        .action(
            button("Stop")
                .variant(Variant::Ghost)
                .size(ControlSize::Sm)
                .on_press(msg(AurMsg::StopQueue)),
        )
        .into()
}

fn review_card<'a>(app: &'a Komble) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let a = &app.aur;
    let name = a.reviewing.clone().unwrap_or_default();
    let tile = container(icon("file-code").px(s.icon_md))
        .center(s.control_lg)
        .class(Container::Tile { accent: true });
    let title = container(
        text(format!("PKGBUILD of {name}"))
            .size(s.font_lg)
            .line_height(Pixels(s.line_lg))
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .class(TextClass::Primary),
    )
    .height(s.control_lg)
    .center_y(s.control_lg)
    .width(Length::Fill);
    let head = row![
        tile,
        title,
        icon_button("x", "Close the review")
            .size(ControlSize::Sm)
            .on_press(msg(AurMsg::CloseReview)),
    ]
    .spacing(s.space_s + s.space_xs)
    .align_y(Alignment::Start);
    let mut col = Column::new()
        .spacing(s.space_s + s.space_xs)
        .width(Length::Fill)
        .push(head);
    if a.loading {
        col = col.push(busy("Fetching…"));
    } else {
        if let Some(keys) = a
            .meta
            .as_ref()
            .map(|m| &m.validpgpkeys)
            .filter(|k| !k.is_empty())
        {
            col = col.push(pgp_alert(keys, a.skip_pgp, a.building));
        }
        col = col.push(log_box(&a.pkgbuild, true));
        if !a.error.is_empty() {
            let shown = if a.show_log && !a.log.is_empty() {
                &a.log
            } else {
                &a.error
            };
            let mut actions = Vec::new();
            if !a.log.is_empty() {
                actions.push(
                    button(if a.show_log {
                        "Hide the full log"
                    } else {
                        "Show the full log"
                    })
                    .variant(Variant::Ghost)
                    .size(ControlSize::Sm)
                    .on_press(msg(AurMsg::ToggleLog))
                    .into(),
                );
            }
            col = col.push(alert(
                Tone::Danger,
                "alert-circle",
                format!("Couldn’t build {name}"),
                Some(log_box(shown, false)),
                actions,
            ));
        }
        let foot: Element<'a, Message> = if a.building {
            busy(format!("{}…", a.stage))
        } else {
            row![
                button("Cancel")
                    .variant(Variant::Ghost)
                    .on_press(msg(AurMsg::CloseReview)),
                button(if a.error.is_empty() {
                    "I’ve read it, build and install"
                } else {
                    "Try again"
                })
                .variant(Variant::Primary)
                .on_press_maybe(a.can_build().then_some(msg(AurMsg::Build))),
            ]
            .spacing(s.space_s)
            .into()
        };
        col = col.push(
            row![space().width(Length::Fill), foot]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
        );
    }
    container(col)
        .padding(s.space_md + t.shape.border_1)
        .width(Length::Fill)
        .class(style::card_still())
        .into()
}

/// "The sources are PGP-signed": the keys in Geist Mono, and the explicit,
/// per-install, off-by-default way around the check.
fn pgp_alert<'a>(keys: &'a [String], skip: bool, building: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let code = |w: String| span(w).font(ewe::font::MONO).size(s.font_s);
    let mut spans: Vec<ewe::iced::widget::text::Span<'a, ()>> = vec![span("By key ")];
    for (i, k) in keys.iter().enumerate() {
        spans.push(code(short_key(k)));
        if i + 1 < keys.len() {
            spans.push(span(", "));
        }
    }
    spans.push(span(format!(
        ". Komble imports {} into your GPG keyring (",
        if keys.len() == 1 { "it" } else { "them" }
    )));
    spans.push(code("gpg --recv-keys".into()));
    spans.push(span(") before building."));
    let body = rich_text(spans)
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .width(Length::Fill)
        .class(TextClass::Primary);
    let check = checkbox(
        "Skip the signature check (unsafe: only if the key can’t be fetched)",
        skip,
    )
    .on_toggle_maybe((!building).then_some(|on| msg(AurMsg::SkipPgp(on))));
    alert(
        Tone::Info,
        "info",
        "The sources are PGP-signed".into(),
        Some(body.into()),
        vec![check.into()],
    )
}

/// An Inline alert whose body is more than a line of text (code in it, a
/// log): libewe's `inline_alert` takes a string, so this is its layout with
/// an element for the body (candidate libewe API: `.content(element)`).
fn alert<'a>(
    tone: Tone,
    glyph: &'static str,
    title: String,
    body: Option<Element<'a, Message>>,
    actions: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut col = Column::new()
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .push(styled(Type::BodyStrong, title).class(TextClass::Tone(tone)));
    if let Some(b) = body {
        col = col.push(b);
    }
    if !actions.is_empty() {
        col = col.push(
            container(
                Row::with_children(actions)
                    .spacing(s.space_s)
                    .align_y(Alignment::Center),
            )
            .padding(Padding {
                top: s.space_xs,
                ..Padding::ZERO
            }),
        );
    }
    let glyph = container(icon(glyph).class(TextClass::Tone(tone))).padding(Padding {
        top: t.shape.border_1,
        ..Padding::ZERO
    });
    container(
        row![glyph, col]
            .spacing(s.space_s)
            .align_y(Alignment::Start),
    )
    .padding(Padding::from([s.space_s, s.space_s + s.space_xs]))
    .width(Length::Fill)
    .class(Container::Alert(tone))
    .into()
}

/// `pre.log`: Geist Mono on the sunken surface. `tall` (the PKGBUILD): up to
/// 12 rows of controls high, lines kept whole and scrolled sideways; else
/// (the build's words, in an alert) up to 8, wrapped, on `surface-base`.
fn log_box<'a>(words: &str, tall: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let wrapping = if tall {
        ewe::iced::widget::text::Wrapping::None
    } else {
        ewe::iced::widget::text::Wrapping::WordOrGlyph
    };
    let words = text(words.trim_end_matches('\n').to_string())
        .font(ewe::font::MONO)
        .size(s.font_xs)
        .line_height(Pixels(s.line_s))
        .wrapping(wrapping)
        .class(if tall {
            TextClass::Secondary
        } else {
            TextClass::Primary
        });
    let bar = scrollable::Scrollbar::new()
        .width(s.space_xs)
        .scroller_width(s.space_xs)
        .margin(s.space_xxs);
    let body = container(words).padding(s.space_s);
    let scroll = if tall {
        scrollable(body).direction(scrollable::Direction::Both {
            vertical: bar,
            horizontal: bar,
        })
    } else {
        scrollable(body.width(Length::Fill)).direction(scrollable::Direction::Vertical(bar))
    };
    let boxed = container(scroll.width(Length::Fill).height(Length::Shrink))
        .padding(t.shape.border_1)
        .max_height(if tall { 12.0 } else { 8.0 } * s.control_lg)
        .width(Length::Fill)
        .class(if tall {
            Container::Sunken
        } else {
            style::log_on_alert()
        });
    if tall {
        boxed.into()
    } else {
        container(boxed)
            .padding(Padding {
                top: s.space_xs,
                ..Padding::ZERO
            })
            .into()
    }
}

fn local_group<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let a = &app.aur;
    let field = text_field("/path/to/package.pkg.tar.zst", a.local_path.clone())
        .icon("file-box")
        .on_input(|p| msg(AurMsg::LocalPath(p)))
        .width(Length::Fill);
    let browse = button("Browse…")
        .icon("folder-open")
        .on_press(msg(AurMsg::Browse));
    let install = button("Install").on_press_maybe(
        (!a.local_path.is_empty() && !a.installing_local && !a.building)
            .then_some(msg(AurMsg::InstallLocal)),
    );
    // `.form-row` wraps: the field takes at least 7 controls' width, the
    // buttons go under it when the row has less room than that and them
    let form: Element<'a, Message> = if layout.content_width() >= 13.0 * s.control_md {
        row![field, browse, install]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .into()
    } else {
        column![field, row![browse, install].spacing(s.space_s)]
            .spacing(s.space_s)
            .into()
    };
    group(
        column![
            section(
                "Install a package file",
                Some("A local .pkg.tar.zst: something you built yourself, or dropped onto this window."),
            ),
            form
        ]
        .spacing(s.space_s),
    )
}

// ── the page's parts (Page.svelte, Group.svelte) ──────────────────────────

/// `.busy` (no rule of its own on this page): a small spinner, the words
/// right after it.
fn busy<'a>(words: impl Into<String>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    row![
        spinner().size(IconSize::Sm),
        text(words.into())
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .class(TextClass::Primary)
    ]
    .align_y(Alignment::Center)
    .into()
}

/// A Group's Section header: the overline title (sentence case), an optional
/// line under it, at least `control-sm` tall, flush with the content.
fn section<'a>(title: &'static str, desc: Option<&'static str>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut texts = Column::new()
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .push(styled(Type::Overline, title).class(TextClass::Muted));
    if let Some(d) = desc {
        texts = texts.push(styled(Type::Body, d).class(TextClass::Secondary));
    }
    row![space().height(s.control_sm), texts]
        .align_y(Alignment::End)
        .width(Length::Fill)
        .into()
}

/// `.ewe-list` in the pane: `surface-overlay`, 1px `border-subtle`, 4px inside
/// the border, rows 2px apart.
fn well<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    container(
        Column::with_children(rows)
            .spacing(s.space_xxs)
            .width(Length::Fill),
    )
    .padding(s.space_xs + t.shape.border_1)
    .width(Length::Fill)
    .class(Container::List)
    .into()
}

/// `.group`: 8px more above it than the page's gap.
fn group<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(content)
        .padding(Padding {
            top: s.space_md - s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .into()
}

/// `.page`: a reading column at most 720px wide, 24px sides, 32px under,
/// blocks 8px apart, scrolling.
fn page<'a>(blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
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
    scrollable(body)
        .id(Id::new(PAGE))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
