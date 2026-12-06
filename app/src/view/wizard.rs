//! The AppImage install wizard (InstallWizard.svelte) for a dropped or opened
//! `.AppImage`, and the drop zone drawn over the window while files hover
//! (App.svelte `.dropzone`).
//!
//! The wizard is the Install wizard card in a floating window over a scrim:
//! the sheep and a Step indicator on top, one decision per step, a footer
//! with "Step n of 3", ghost Cancel and a primary xl action. A click on the
//! scrim does nothing; Esc cancels except while installing. libewe's
//! `install_wizard` fills its parent and its footer is Back / Continue, so
//! the floating card is built here from the same parts.

use ewe::iced::Pixels;
use ewe::iced::widget::{
    Column, column, container, mouse_area, opaque, row, rule, space, stack, text,
};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::transfer::DropEvent;
use ewe::widget::{StepState, Variant, button, inline_alert, step, step_indicator, text_field};

use super::Layout;
use super::style;
use crate::app::{Komble, Message};
use crate::model::format::format_bytes;
use crate::model::wizard::{FileInfo, STEPS, Step, Wizard};
use crate::services::drop::{self, Dropped, Open};

/// The footer's primary button, Install or Done (tests click it: the step
/// indicator says "Install" and "Done" too).
pub const PRIMARY: &str = "wizard-primary";

/// What the wizard does.
#[derive(Debug, Clone)]
pub enum WizardMsg {
    Info(String, Result<FileInfo, String>),
    Name(String),
    Version(String),
    Install,
    Installed(Result<(), String>),
    /// Cancel, Done, Esc.
    Close,
}

fn msg(m: WizardMsg) -> Message {
    Message::Wizard(m)
}

/// A file handed to Komble (a drop, `komble <file>`, a second launch): an
/// AppImage opens the wizard, a package file the AUR page's installer.
pub fn open(app: &mut Komble, path: &str) -> Task<Message> {
    match drop::open_path(path) {
        Some(Open::Wizard(p)) => open_wizard(app, p),
        Some(Open::Package(p)) => super::aur::take_package(app, p),
        None => Task::none(),
    }
}

/// The wizard for `path` (`wizardFile.set`): its facts are read first; the
/// same file again while it is open changes nothing.
pub fn open_wizard(app: &mut Komble, path: String) -> Task<Message> {
    if app.wizard.as_ref().is_some_and(|w| w.file == path) {
        return Task::none();
    }
    app.wizard = Some(Wizard::new(path.clone()));
    let p = path.clone();
    app.backend
        .appimage_file_info(path)
        .map(move |r| msg(WizardMsg::Info(p.clone(), r)))
}

pub fn update(app: &mut Komble, m: WizardMsg) -> Task<Message> {
    match m {
        WizardMsg::Info(file, r) => {
            let Some(w) = app.wizard.as_mut().filter(|w| w.file == file) else {
                return Task::none();
            };
            match r {
                Ok(info) => w.read(info),
                Err(e) => {
                    app.wizard = None;
                    app.toasts.push(super::aur::danger(&e));
                }
            }
            Task::none()
        }
        WizardMsg::Name(n) => {
            if let Some(w) = app.wizard.as_mut().filter(|w| w.step == Step::Info) {
                w.name = n;
            }
            Task::none()
        }
        WizardMsg::Version(v) => {
            if let Some(w) = app.wizard.as_mut().filter(|w| w.step == Step::Info) {
                w.version = v;
            }
            Task::none()
        }
        WizardMsg::Install => {
            let Some((path, name, version)) = app.wizard.as_mut().and_then(Wizard::start) else {
                return Task::none();
            };
            app.backend
                .install_local_appimage(path, name, version)
                .map(|r| msg(WizardMsg::Installed(r)))
        }
        WizardMsg::Installed(r) => {
            let ok = r.is_ok();
            if let Some(w) = app.wizard.as_mut() {
                w.finished(r);
            }
            // refreshInstalled(): the AppImages Komble has, read again
            if ok {
                app.backend.installed().map(|r| Message::Reply(Box::new(r)))
            } else {
                Task::none()
            }
        }
        WizardMsg::Close => {
            if app.wizard.as_ref().is_none_or(Wizard::can_close) {
                app.wizard = None;
            }
            Task::none()
        }
    }
}

/// Esc: the wizard closes (not while installing) and takes the key. `false`
/// when no wizard is open.
pub fn escape(app: &mut Komble) -> bool {
    match &app.wizard {
        Some(w) => {
            if w.can_close() {
                app.wizard = None;
            }
            true
        }
        None => false,
    }
}

/// `install-progress` for the wizard's app: "integrating" is the menu step.
pub fn event(app: &mut Komble, e: &crate::services::events::Event) {
    if e.name != "install-progress" {
        return;
    }
    let Some(w) = app.wizard.as_mut() else { return };
    let id = e.payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id == w.id() {
        w.integrating = e.payload.get("phase").and_then(|v| v.as_str()) == Some("integrating");
    }
}

/// A drag over the window: the drop zone while it hovers; a drop opens what
/// it carries (App.svelte `onDragDropEvent`).
pub fn dropped(app: &mut Komble, e: DropEvent) -> Task<Message> {
    match e {
        DropEvent::Enter { .. } | DropEvent::Motion { .. } => {
            drop::accept();
            app.drag_hover = true;
            Task::none()
        }
        DropEvent::Leave { .. } => {
            app.drag_hover = false;
            Task::none()
        }
        DropEvent::Drop { payload, .. } => {
            app.drag_hover = false;
            match drop::dropped(&payload.paths) {
                Dropped::Open(Open::Wizard(p)) => open_wizard(app, p),
                Dropped::Open(Open::Package(p)) => super::aur::take_package(app, p),
                Dropped::Nothing => Task::none(),
                Dropped::Other => {
                    app.toasts.push(super::aur::info(drop::OTHER));
                    Task::none()
                }
            }
        }
    }
}

// ── the overlays ─────────────────────────────────────────────────────────

/// The wizard (once its file is read) over `base`, and the drop zone over
/// everything while files hover.
pub fn layers<'a>(
    app: &'a Komble,
    layout: &Layout,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut out = base;
    if let Some(w) = app.wizard.as_ref().filter(|w| w.info.is_some()) {
        let scrim = container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .class(Container::Scrim);
        let top = container(opaque(ewe::focus::scope(view(w, layout))))
            .center(Length::Fill)
            .padding(s.space_md);
        // a click on the scrim does nothing (interactOutsideBehavior="ignore")
        out = stack![out, opaque(mouse_area(scrim)), top].into();
    }
    if app.drag_hover {
        out = stack![out, drop_zone()].into();
    }
    out
}

/// `.dropzone`: the File drop zone, dragged over, across the whole window
/// on the scrim (it never takes the pointer: the drag is the compositor's).
fn drop_zone<'a>() -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let words = column![
        container(icon("download").px(s.icon_xl).class(TextClass::Accent)).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        text("Drop to install")
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .class(TextClass::Primary),
        text("An .AppImage opens the install wizard; a .pkg.tar.zst opens the package installer.")
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .align_x(Alignment::Center)
            .class(TextClass::Muted),
    ]
    .spacing(s.space_xs)
    .align_x(Alignment::Center);
    let zone = container(words)
        .center(Length::Fill)
        .padding(s.space_md)
        .class(style::drop_zone_over());
    container(zone)
        .padding(s.space_lg)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(Container::Scrim)
        .into()
}

fn view<'a>(w: &'a Wizard, layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let bw = t.shape.border_1;
    let current = w.step.index();
    let steps = STEPS.iter().enumerate().map(|(i, label)| {
        let state = match i.cmp(&current) {
            std::cmp::Ordering::Less => StepState::Done,
            std::cmp::Ordering::Equal => StepState::Current,
            std::cmp::Ordering::Greater => StepState::Upcoming,
        };
        step(*label, state)
    });
    let top = container(
        row![
            ewe::widget::shell::mark(s.icon_xl, true, TextClass::Primary),
            step_indicator(steps)
        ]
        .spacing(s.space_md)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([s.space_md, s.space_lg]))
    .width(Length::Fill);

    // `max-width: calc(100vw - 2 * space-md)`
    let width = s.panel_lg.min(layout.width - 2.0 * s.space_md).max(0.0);
    let inner = width - 2.0 * bw - 2.0 * (s.space_lg + s.space_md);
    let body = container(body(w, inner))
        .padding(Padding::from([s.space_lg, s.space_lg + s.space_md]))
        .width(Length::Fill);

    let meta = text(format!("Step {} of {}", current + 1, STEPS.len()))
        .size(s.font_s)
        .line_height(Pixels(s.line_s))
        .class(TextClass::Muted);
    let mut foot = row![meta, space().width(Length::Fill)]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
    match w.step {
        Step::Done => {
            foot = foot.push(
                button("Done")
                    .id(ewe::iced::widget::Id::new(PRIMARY))
                    .variant(Variant::Primary)
                    .size(ControlSize::Xl)
                    .on_press(msg(WizardMsg::Close)),
            );
        }
        Step::Installing => {
            foot = foot.push(
                button("Installing…")
                    .variant(Variant::Primary)
                    .size(ControlSize::Xl)
                    .loading(true),
            );
        }
        Step::Info => {
            foot = foot
                .push(
                    button("Cancel")
                        .variant(Variant::Ghost)
                        .size(ControlSize::Xl)
                        .on_press(msg(WizardMsg::Close)),
                )
                .push(
                    button("Install")
                        .id(ewe::iced::widget::Id::new(PRIMARY))
                        .icon("download")
                        .variant(Variant::Primary)
                        .size(ControlSize::Xl)
                        .on_press_maybe(w.can_install().then_some(msg(WizardMsg::Install))),
                );
        }
    }
    let inner_r = t.shape.rounded - bw;
    let foot = container(foot)
        .padding(Padding::from([s.space_md, s.space_lg]))
        .width(Length::Fill)
        .class(Container::fill_rounded(
            t.color.surface_raised,
            ewe::iced::border::Radius {
                top_left: 0.0,
                top_right: 0.0,
                bottom_right: inner_r,
                bottom_left: inner_r,
            },
        ));
    container(column![
        top,
        rule::horizontal(bw),
        body,
        rule::horizontal(bw),
        foot
    ])
    .padding(bw)
    .width(width)
    .class(style::wizard_floating())
    .into()
}

fn title<'a>(words: String) -> Element<'a, Message> {
    styled(Type::H1, words).class(TextClass::Primary).into()
}

/// `.ewe-wizard__desc`: 15px `text-secondary`, at most 60ch.
fn desc<'a>(words: impl Into<String>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(styled(Type::BodyLg, words.into()).class(TextClass::Secondary))
        .max_width(36.0 * s.font_lg)
        .into()
}

fn body<'a>(w: &'a Wizard, inner: f32) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let Some(info) = w.info.as_ref() else {
        return space().into();
    };
    let mut col = Column::new().spacing(s.space_md).width(Length::Fill);
    match w.step {
        Step::Done => {
            col = col
                .push(
                    container(icon("check-circle-2").px(s.icon_xl))
                        .center(s.control_2xl)
                        .class(Container::Disc(Tone::Success)),
                )
                .push(title(format!("Installed {}", w.name)))
                .push(desc(
                    "It’s in your app menu, and Komble keeps it in the Installed list.",
                ));
        }
        Step::Installing => {
            col = col
                .push(title(format!("Installing {}…", w.name)))
                .push(desc(w.phase()))
                .push(ewe::widget::indeterminate().size(ControlSize::Lg));
        }
        Step::Info => {
            col = col.push(title("Install this AppImage?".into())).push(desc(if info.eep {
                "It moves into Applications as an app of its own, with a menu entry and its icon. You may be asked for your password."
            } else {
                "Komble copies it to your AppImage folder, makes it executable and adds a menu entry with its icon. No password needed."
            }));
            col = col.push(file_box(info));
            // eep reads the name and version from the AppImage itself
            if !info.eep {
                col = col.push(fields(w, inner));
            }
            if !w.error.is_empty() {
                col = col.push(
                    inline_alert(Tone::Danger, format!("Couldn’t install {}", w.name))
                        .icon("alert-circle")
                        .description(w.error.clone()),
                );
            }
        }
    }
    col.into()
}

/// `.ewe-file`: the file's name and, under it, its folder and size.
fn file_box<'a>(info: &'a FileInfo) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let size = format_bytes(info.size);
    let meta = if size.is_empty() {
        info.folder().to_string()
    } else {
        format!("{} · {size}", info.folder())
    };
    let texts = column![
        ewe::widget::ellipsis(info.file_name().to_string())
            .style(Type::Body)
            .class(TextClass::Primary)
            .width(Length::Fill),
        text(meta)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .class(TextClass::Muted),
    ]
    .spacing(s.space_xxs)
    .width(Length::Fill);
    container(
        row![
            icon("file-box").px(s.icon_md).class(TextClass::Secondary),
            texts
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        top: s.space_xs + t.shape.border_1,
        right: s.space_xs + t.shape.border_1,
        bottom: s.space_xs + t.shape.border_1,
        left: s.space_s + t.shape.border_1,
    })
    .width(Length::Fill)
    .class(style::file_box())
    .into()
}

/// `.form-grid`: Name and Version side by side while each gets at least 8
/// controls' width, else one under the other.
fn fields<'a>(w: &'a Wizard, inner: f32) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let gap = s.space_s + s.space_xs;
    let name = text_field("", w.name.clone())
        .label("Name")
        .size(ControlSize::Lg)
        .error_maybe(
            w.name
                .trim()
                .is_empty()
                .then(|| "Give the app a name.".to_string()),
        )
        .on_input(|n| msg(WizardMsg::Name(n)))
        .width(Length::Fill);
    let version = text_field("local", w.version.clone())
        .label("Version")
        .optional(true)
        .size(ControlSize::Lg)
        .on_input(|v| msg(WizardMsg::Version(v)))
        .width(Length::Fill);
    if inner >= 2.0 * 8.0 * s.control_md + gap {
        row![name, version]
            .spacing(gap)
            .align_y(Alignment::Start)
            .into()
    } else {
        column![name, version].spacing(gap).into()
    }
}
