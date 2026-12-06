//! The ops' dialogs (ConflictDialog.svelte, RestartDialog.svelte): libewe's
//! Dialog card over the whole window, under the toasts.
//!
//! - **Conflict**: pacman's "X and Y are in conflict. Remove Y?", asked here
//!   instead of failing quietly. Destructive: the danger disc and button name
//!   what goes, Cancel has the focus, Esc cancels, a click on the scrim does
//!   nothing.
//! - **Restart**: "the update is installed but not running yet", once after an
//!   upgrade that touched the kernel, the session, the shell or Komble, with
//!   the one action that finishes it; "Later" (or Esc) leaves Updates' alert.

use ewe::iced::Pixels;
use ewe::iced::font::Weight;
use ewe::iced::widget::{Column, container, row, space, text};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::typography::styled;
use ewe::widget::{Dialog, alert_dialog, dialog};
use komble_core::pacman::Conflict;

use super::glyph;
use crate::app::{Komble, Message};
use crate::ops::{self, Op};

/// The dialog to show over the window, if any.
pub fn layer(app: &Komble) -> Option<Dialog<'_, Message>> {
    match app.ops.dialog.as_ref()? {
        ops::Dialog::Conflict { conflicts, .. } => Some(conflict(conflicts)),
        ops::Dialog::Restart => {
            let r = app.store.restart_need.as_ref()?;
            let (title, button) = match r.level.as_str() {
                "reboot" => ("Restart to finish updating?", "Restart now"),
                "logout" => ("Sign out to finish updating?", "Sign out"),
                "shell" => ("Restart the shell to finish updating?", "Restart shell"),
                "komble" => ("Relaunch Komble to finish updating?", "Relaunch Komble"),
                _ => return None,
            };
            let mut d = dialog(title)
                .icon(if r.level == "logout" {
                    "log-out"
                } else {
                    "rotate-cw"
                })
                .description("The new files are installed, but the old version is still running.");
            if !r.reasons.is_empty() {
                d = d.push(reasons(&r.reasons));
            }
            Some(
                d.secondary_action("Later", Message::Ops(Op::RestartLater))
                    .primary_action(button, Message::Ops(Op::RestartNow)),
            )
        }
    }
}

fn conflict<'a>(conflicts: &[Conflict]) -> Dialog<'a, Message> {
    let n = conflicts.len();
    let (what, primary) = match conflicts {
        [one] => ("a package".to_string(), one.remove.clone()),
        _ => (format!("{n} packages"), format!("{n} packages")),
    };
    let mut d = alert_dialog(format!("Remove {what} to finish the update?"))
        .icon(glyph("warning"))
        .description(
            "A newer package replaces or conflicts with something installed. pacman would ask in a terminal; nothing has changed yet.",
        );
    for c in conflicts {
        d = d.push(who(c));
    }
    d.secondary_action("Cancel the update", Message::Ops(Op::Conflict(false)))
        .primary_action(
            format!("Remove {primary} and update"),
            Message::Ops(Op::Conflict(true)),
        )
}

/// `.ewe-dialog__who`: what goes, what replaces it and pacman's reason, on
/// `surface-sunken`.
fn who<'a>(c: &Conflict) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let small = |w: &str, class: TextClass| {
        text(w.to_string())
            .size(s.font_s)
            .line_height(Pixels(s.line_s))
            .class(class)
    };
    let mono = |w: &str| {
        small(w, TextClass::Primary).font(ewe::iced::Font {
            weight: Weight::Semibold,
            ..ewe::font::MONO
        })
    };
    let mut r = row![
        mono(&c.remove),
        small("is replaced by", TextClass::Secondary),
        mono(&c.keep),
        space().width(Length::Fill),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if !c.reason.is_empty() {
        r = r.push(
            text(c.reason.clone())
                .size(s.font_xs)
                .line_height(Pixels(s.line_xs))
                .class(TextClass::Muted),
        );
    }
    container(r)
        .padding(s.space_s)
        .width(Length::Fill)
        .class(Container::fill_rounded(
            t.color.surface_sunken,
            t.shape.primary,
        ))
        .into()
}

/// `ul.reasons`: a disc list in `text-secondary`, 16 px in, 2 px apart.
fn reasons<'a>(list: &[String]) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let line = |w: &str| {
        row![
            container(styled(Type::Body, "•").class(TextClass::Secondary))
                .width(s.space_md)
                .padding(Padding {
                    left: s.space_xxs,
                    ..Padding::ZERO
                }),
            styled(Type::Body, w.to_string())
                .class(TextClass::Secondary)
                .width(Length::Fill),
        ]
        .into()
    };
    Column::with_children(list.iter().map(|r| line(r)))
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .into()
}
