//! Settings (Settings.svelte): how Komble behaves (update notifications),
//! where it gets apps from (the GitHub token, the AppImage folder; saved with
//! Save settings), what it needs from the system (the checks, eep), and the
//! advanced rows (the manifest copy). No Appearance group: Komble wears the
//! desktop's look, set in ewe's Settings.

use ewe::iced::widget::{Column, Row, container, row, space};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::typography::styled;
use ewe::widget::{Variant, badge, button, inline_alert, spinner, switch, text_field};

use super::Layout;
use super::parts::{group_head, group_of, page, well};
use crate::app::{Komble, Message};
use crate::model::settings::Msg;

/// The page's scroll area (`settings-end` scrolls it to the bottom).
pub const SCROLL: &str = "settings-page";

fn m(msg: Msg) -> Message {
    Message::Prefs(msg)
}

/// A settings row (Row.svelte): the name and what it does on the left, its
/// control on the right; `dim`: unavailable (text in `text-disabled`).
fn setting_row<'a>(
    title: &'static str,
    sub: Option<String>,
    dim: bool,
    controls: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut texts = Column::new().width(Length::Fill).push(
        ewe::widget::ellipsis(title)
            .style(Type::Body)
            .class(if dim {
                TextClass::Disabled
            } else {
                TextClass::Primary
            }),
    );
    if let Some(sub) = sub.filter(|s| !s.is_empty()) {
        texts = texts.push(
            ewe::widget::ellipsis(sub)
                .style(Type::Caption)
                .class(if dim {
                    TextClass::Disabled
                } else {
                    TextClass::Muted
                }),
        );
    }
    let mut inner = row![texts]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    if !controls.is_empty() {
        inner = inner.push(
            Row::with_children(controls)
                .spacing(s.space_s)
                .align_y(Alignment::Center),
        );
    }
    container(
        row![space().height(s.control_lg - 2.0 * s.space_xs), inner].align_y(Alignment::Center),
    )
    .padding(Padding::from([s.space_xs, s.space_s]))
    .width(Length::Fill)
    .into()
}

/// `.note`: an explanatory line under a group, 8px in.
fn note<'a>(words: &'static str, inset: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        styled(Type::Caption, words)
            .class(TextClass::Muted)
            .width(Length::Fill),
    )
    .padding(Padding::from([0.0, if inset { s.space_s } else { 0.0 }]))
    .width(Length::Fill)
    .into()
}

/// Available / Missing (or eep's Ready / Not ready).
fn verdict<'a>(
    ok: bool,
    yes: &'static str,
    no: &'static str,
    no_tone: Tone,
) -> Element<'a, Message> {
    if ok {
        badge(yes).icon("check").tone(Tone::Success).into()
    } else {
        badge(no)
            .icon(if no_tone == Tone::Danger {
                "x"
            } else {
                "alert-triangle"
            })
            .tone(no_tone)
            .into()
    }
}

pub fn view<'a>(app: &'a Komble, _layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let st = &app.prefs;
    let d = &st.draft;
    let field_w = 7.0 * s.control_md;
    let mut blocks: Vec<Element<'a, Message>> = vec![
        ewe::widget::header_bar("Settings")
            .page()
            .subtitle(
                "How Komble behaves, where it gets apps from, and what it needs from the system",
            )
            .into(),
    ];

    // Behavior
    blocks.push(group_of(
        true,
        vec![
            group_head("Behavior".into(), None),
            well(vec![setting_row(
                "Notify about updates",
                Some("Checks every 6 hours while Komble is open".into()),
                false,
                vec![
                    switch(d.notify_updates)
                        .on_toggle(|v| m(Msg::NotifyUpdates(v)))
                        .into(),
                ],
            )]),
        ],
    ));

    // Sources
    let foot = row![
        note(
            "The switches above and these two fields are kept when you save.",
            false
        ),
        button("Save settings")
            .variant(Variant::Primary)
            .on_press(m(Msg::Save)),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    blocks.push(group_of(
        false,
        vec![
            group_head("Sources".into(), None),
            well(vec![
                setting_row(
                    "GitHub token",
                    Some("Optional. Raises GitHub’s limit for version checks from 60 to 5,000 requests an hour.".into()),
                    false,
                    vec![
                        text_field("ghp_…", d.github_token.clone())
                            .icon("key-round")
                            .secure(true)
                            .width(field_w)
                            .on_input(|v| m(Msg::Token(v)))
                            .into(),
                    ],
                ),
                setting_row(
                    "AppImage folder",
                    Some("Where AppImages are installed. Empty means ~/.local/share/appimages.".into()),
                    false,
                    vec![
                        text_field("~/.local/share/appimages", d.appimage_dir.clone())
                            .icon("folder")
                            .width(field_w)
                            .on_input(|v| m(Msg::Dir(v)))
                            .into(),
                    ],
                ),
            ]),
            foot.into(),
        ],
    ));

    // System
    let check = button(if st.rechecking {
        "Checking…"
    } else {
        "Check again"
    })
    .icon("refresh-cw")
    .size(ControlSize::Sm)
    .on_press_maybe((!st.rechecking).then_some(m(Msg::Recheck)));
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    match &st.system {
        Some(info) => {
            for (label, ok) in info.checks() {
                let mut c: Vec<Element<'a, Message>> = Vec::new();
                if label.starts_with("FUSE") && !ok {
                    // one pacman run at a time: the button waits while it runs
                    let running = app.store.busy_pkgs.contains("fuse2");
                    c.push(
                        button("Install fuse2")
                            .size(ControlSize::Sm)
                            .on_press_maybe((!running).then(|| m(Msg::FixFuse)))
                            .into(),
                    );
                }
                c.push(verdict(ok, "Available", "Missing", Tone::Danger));
                rows.push(setting_row(label, None, false, c));
            }
            if let Some(eep) = &st.eep {
                rows.push(setting_row(
                    "eep apps",
                    Some(eep.problems.join(" ")),
                    false,
                    vec![verdict(eep.ready, "Ready", "Not ready", Tone::Warning)],
                ));
            }
        }
        None => rows.push(setting_row(
            "Checking the system…",
            None,
            false,
            vec![spinner().size(IconSize::Md).into()],
        )),
    }
    let mut system: Vec<Element<'a, Message>> =
        vec![group_head("System".into(), Some(check.into())), well(rows)];
    if let Some(info) = &st.system {
        if !info.helper_installed {
            system.push(note(
                "Without the helper, package actions call pkexec and pacman directly: one password prompt per action. The PKGBUILD installs the helper and its polkit policy.",
                true,
            ));
        }
        if info.gnome && !info.appindicator_ok {
            system.push(
                inline_alert(Tone::Warning, "GNOME hides tray icons")
                    .description(
                        "Install the extension with sudo pacman -S gnome-shell-extension-appindicator, then sign out and back in.",
                    )
                    .into(),
            );
        }
    }
    blocks.push(group_of(false, system));

    // Advanced
    let mut adv: Vec<Element<'a, Message>> = vec![setting_row(
        "Show advanced options",
        Some("For people who know what they’re doing".into()),
        false,
        vec![
            switch(d.advanced_mode)
                .on_toggle(|v| m(Msg::Advanced(v)))
                .into(),
        ],
    )];
    if d.advanced_mode {
        adv.push(setting_row(
            "Copy manifest",
            Some("What Komble writes into ewe.conf’s [apps.installed], for a bug report".into()),
            false,
            vec![
                button("Copy")
                    .icon("copy")
                    .size(ControlSize::Sm)
                    .on_press(m(Msg::CopyManifest))
                    .into(),
            ],
        ));
        adv.push(setting_row(
            "Extra repositories",
            Some("Planned: adding third-party repositories writes pacman.conf and imports their signing keys. Until then, use the AUR view for packages outside your repositories.".into()),
            true,
            Vec::new(),
        ));
    }
    blocks.push(group_of(
        false,
        vec![group_head("Advanced".into(), None), well(adv)],
    ));
    page(SCROLL, blocks)
}
