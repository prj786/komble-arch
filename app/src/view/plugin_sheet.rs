//! The sheets beside the Plugins list (PluginSheet.svelte, the Add plugin and
//! New plugin sheets of Plugins.svelte): a tall card at the window's right
//! edge, `window-gap` in, over the pane; the list stays usable beside it (the
//! page's column moves out of its way). Esc, its close button or a click
//! outside it close it — a click on another plugin's row switches it.
//!
//! Komble's sheet header has the plugin's icon tile and a subtitle under the
//! title, which libewe's `sheet` has not (its header is a title and actions),
//! so the card is built here from the Sheet card's measures: 400px
//! (`panel-md`), a 48px header with 16px before and 12px after, a body that
//! scrolls with 12px padding and 12px between blocks, a footer with 12/16px
//! padding, rules between them, the Popover surface.

use ewe::iced::widget::{
    Column, Row, button as iced_button, column, container, mouse_area, opaque, row, rule, space,
    stack, text,
};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass};
use ewe::typography::styled;
use ewe::widget::segmented::Segment;
use ewe::widget::{
    Variant, badge, button, checkbox, ellipsis, field, icon_button, inline_alert, link, popover,
    segmented, select, switch, tag, text_field, with_popover,
};

use super::plugins::{m, tile, working};
use crate::app::{Komble, Message};
use crate::model::Page;
use crate::model::plugins::{
    EXAMPLE, Entry, Kind, Live, Msg, NEW_KINDS, Place, Setting, Sheet, State, Where, choice_label,
    kind_words, value_text,
};

/// The When pinned choices.
const PIN_LEVELS: [(&str, &str); 2] = [("top", "Above windows"), ("overlay", "Above everything")];

/// `base` with the open sheet at its right edge, or `base` alone. `layout`:
/// the root's width (the window, or `--shot-width`'s).
pub fn layer<'a>(
    app: &'a Komble,
    base: Element<'a, Message>,
    layout: &super::Layout,
) -> Element<'a, Message> {
    if app.page != Page::Plugins {
        return base;
    }
    let p = &app.plugins;
    let s = ewe::theme::tokens().size;
    // `.ewe-sheet.is-floating`: panel-md, never wider than the window
    // allows (`max-width: calc(100vw - 2 * window-gap)`)
    let w = s.panel_md.min((layout.width - 2.0 * s.window_gap).max(0.0));
    let card = match &p.sheet {
        Some(Sheet::Plugin(_)) => p.current().map(|e| plugin_sheet(app, e, w)),
        Some(Sheet::Add) => Some(add_sheet(app, w)),
        Some(Sheet::New) => Some(new_sheet(app, w)),
        None => None,
    };
    let Some(card) = card else {
        return base;
    };
    // a click outside closes it (bits-ui's interact-outside): whatever the
    // window has that does not take the click itself — a row's button does,
    // so another row switches the sheet instead
    let base = mouse_area(base).on_press(m(Msg::CloseSheet));
    let root = match app.launch.shot_width {
        Some(root) => Length::Fixed(root),
        None => Length::Fill,
    };
    let top = container(opaque(ewe::focus::scope(card)))
        .height(Length::Fill)
        .padding(s.window_gap)
        .align_right(root);
    stack![base, top].into()
}

/// The Sheet card with Komble's header: the lead tile, the title and its
/// subtitle, the close button.
fn card<'a>(
    width: f32,
    lead: Element<'a, Message>,
    title: String,
    subtitle: String,
    body: Vec<Element<'a, Message>>,
    footer: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let gap = s.space_s + s.space_xs;
    let mut titles = Column::new().width(Length::Fill).push(
        ellipsis(title)
            .size(s.font_lg)
            .line_height(ewe::iced::Pixels(s.line_lg))
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .class(TextClass::Primary),
    );
    if !subtitle.is_empty() {
        titles = titles.push(
            ellipsis(subtitle)
                .style(Type::Caption)
                .class(TextClass::Muted),
        );
    }
    let head = row![
        lead,
        titles,
        icon_button("x", "Close").on_press(m(Msg::CloseSheet))
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    let head = container(head)
        .padding(Padding {
            top: 0.0,
            right: gap,
            bottom: 0.0,
            left: s.space_md,
        })
        .height(s.control_2xl)
        .center_y(s.control_2xl)
        .width(Length::Fill);
    let body = ewe::iced::widget::scrollable(
        Column::with_children(body)
            .spacing(gap)
            .padding(gap)
            .width(Length::Fill),
    )
    .direction(ewe::iced::widget::scrollable::Direction::Vertical(
        ewe::iced::widget::scrollable::Scrollbar::new()
            .width(s.space_xs)
            .scroller_width(s.space_xs)
            .margin(s.space_xxs),
    ))
    .height(Length::Fill)
    .width(Length::Fill);
    let mut col = column![head, rule::horizontal(t.shape.border_1), body]
        .width(Length::Fill)
        .height(Length::Fill);
    if !footer.is_empty() {
        let foot = Row::with_children(footer)
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .width(Length::Fill);
        col = col.push(rule::horizontal(t.shape.border_1)).push(
            container(foot)
                .padding(Padding::from([gap, s.space_md]))
                .width(Length::Fill),
        );
    }
    container(col)
        .width(width)
        .height(Length::Fill)
        .class(Container::Popover)
        .clip(true)
        .into()
}

/// `.sheet-text`: 12px `text-secondary`, wrapping.
fn sheet_text<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    text(words)
        .size(s.font_s)
        .line_height(ewe::iced::Pixels(s.line_s))
        .class(TextClass::Secondary)
        .width(Length::Fill)
        .into()
}

/// `.sheet-note` / `.sheet-foot-note`: 11px `text-muted`.
fn note<'a>(words: impl Into<String>) -> Element<'a, Message> {
    styled(Type::Caption, words.into())
        .class(TextClass::Muted)
        .into()
}

/// `.sheet-over`: an overline in sentence case.
fn over<'a>(words: &'static str) -> Element<'a, Message> {
    styled(Type::Overline, words).class(TextClass::Muted).into()
}

/// `.ewe-switch-row`: a 500-weight title and its line, the control at the
/// end, 16px between.
fn switch_line<'a>(
    title: &'static str,
    desc: String,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    row![
        column![
            styled(Type::BodyStrong, title).class(TextClass::Primary),
            styled(Type::Caption, desc).class(TextClass::Muted),
        ]
        .width(Length::Fill),
        control
    ]
    .spacing(s.space_md)
    .align_y(Alignment::Center)
    .into()
}

/// `.sheet-tags`: a quiet label, then tags (or badges), wrapping.
fn tags<'a>(label: &'static str, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut r = Row::new()
        .spacing(s.space_xs)
        .align_y(Alignment::Center)
        .push(container(note(label)).padding(Padding {
            right: s.space_xs,
            ..Padding::ZERO
        }));
    for i in items {
        r = r.push(i);
    }
    r.wrap().vertical_spacing(s.space_xs).into()
}

/// A row of a sheet's list (Row.svelte in `.ewe-sheet`): the title and its
/// line wrap; the control at the end.
fn option_row<'a>(
    title: String,
    sub: String,
    controls: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut texts = Column::new().width(Length::Fill).push(
        styled(Type::Body, title)
            .class(TextClass::Primary)
            .width(Length::Fill),
    );
    if !sub.is_empty() {
        texts = texts.push(
            styled(Type::Caption, sub)
                .class(TextClass::Muted)
                .width(Length::Fill),
        );
    }
    let trail = Row::with_children(controls)
        .spacing(s.space_s)
        .align_y(Alignment::Center);
    let inner = row![texts, trail]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    container(
        row![space().height(s.control_lg - 2.0 * s.space_xs), inner].align_y(Alignment::Center),
    )
    .padding(Padding::from([s.space_xs, s.space_s]))
    .width(Length::Fill)
    .into()
}

/// A sheet's list well: `surface-overlay` (`.ewe-sheet .ewe-list`).
fn list<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    super::plugins::well(rows)
}

/// A choice option's select: sized to its value, 112–280px.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    value: String,
    label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A declared setting's control, typed by the manifest.
fn setting_control<'a>(
    app: &'a Komble,
    e: &'a Entry,
    live: &'a Live,
    st: &'a Setting,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let p = &app.plugins;
    let (id, key) = (e.id.clone(), st.key.clone());
    let set = move |v: String| {
        m(Msg::Set {
            id: id.clone(),
            key: key.clone(),
            value: v,
        })
    };
    let current = value_text(p.value(&e.id, live, &st.key).as_ref());
    match &st.kind {
        Kind::Bool => {
            let on = p.on(&e.id, live, &st.key);
            switch(on).on_toggle(move |_| set((!on).to_string())).into()
        }
        Kind::Choice(choices) if choices.len() <= 3 => {
            let segs: Vec<Segment<'a, String>> = choices
                .iter()
                .map(|c| Segment::new(c.clone(), choice_label(c)))
                .collect();
            segmented(segs, current)
                .size(ControlSize::Sm)
                .on_change(set)
                .into()
        }
        Kind::Choice(choices) => {
            let opts: Vec<Choice> = choices
                .iter()
                .map(|c| Choice {
                    value: c.clone(),
                    label: choice_label(c),
                })
                .collect();
            let picked = opts.iter().find(|o| o.value == current).cloned();
            let w = (current.chars().count().max(4) as f32 * s.font_md * 0.6
                + 2.0 * s.space_s
                + s.icon_md
                + s.space_xs)
                .clamp(4.0 * s.control_md, 10.0 * s.control_md);
            select(opts, picked)
                .placeholder("—")
                .size(ControlSize::Sm)
                .on_change(move |c: Choice| set(c.value))
                .width(w)
                .into()
        }
        Kind::Color => color_control(app, e, st, current),
        Kind::Int | Kind::Text => {
            let (id, key) = (e.id.clone(), st.key.clone());
            let (id2, key2) = (e.id.clone(), st.key.clone());
            let int = st.kind == Kind::Int;
            text_field("", current)
                .mono(int)
                .width(if int {
                    3.0 * s.control_md
                } else {
                    7.0 * s.control_md
                })
                .on_input(move |t| {
                    m(Msg::Draft {
                        id: id.clone(),
                        key: key.clone(),
                        text: t,
                    })
                })
                .on_submit(m(Msg::Commit { id: id2, key: key2 }))
                .into()
        }
    }
}

/// A `#rrggbb` as a colour (the plugin's value: data, not a design colour).
fn hex(v: &str) -> Option<ewe::iced::Color> {
    let h = v.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    // ewe-lint: allow — the plugin's own value (data the person chose), not a design colour
    Some(ewe::iced::Color::from_rgb8(
        (n >> 16) as u8,
        (n >> 8) as u8,
        n as u8,
    ))
}

/// A colour option: the swatch (`.ewe-swatch`, 28px round) opens a popover
/// with its `#rrggbb` (WebKit opened GTK's colour chooser; libewe draws no
/// colour picker).
fn color_control<'a>(
    app: &'a Komble,
    e: &'a Entry,
    st: &'a Setting,
    current: String,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let which = format!("{}\n{}", e.id, st.key);
    let open = app.plugins.color_open.as_deref() == Some(which.as_str());
    let fill = hex(&current);
    let swatch = container(space())
        .width(s.control_md)
        .height(s.control_md)
        .class(Container::custom(move |t: &ewe::Theme| {
            let tk = t.tokens();
            let c = &tk.color;
            ewe::iced::widget::container::Style {
                background: Some(match fill {
                    Some(f) => ewe::iced::Background::Color(f),
                    None => ewe::theme::bg(c.surface_sunken),
                }),
                border: ewe::theme::outline(c.border_subtle, tk.shape.border_1, tk.shape.full),
                ..Default::default()
            }
        }));
    let toggle = if open { None } else { Some(which.clone()) };
    let trigger = iced_button(swatch)
        .padding(0)
        .class(BtnClass::Plain)
        .on_press(m(Msg::PickColor(toggle)));
    let (id, key) = (e.id.clone(), st.key.clone());
    let (id2, key2) = (e.id.clone(), st.key.clone());
    let pop = open.then(|| {
        popover()
            .title(st.label.clone())
            .push(
                text_field("#rrggbb", current.clone())
                    .mono(true)
                    .on_input(move |t| {
                        m(Msg::Draft {
                            id: id.clone(),
                            key: key.clone(),
                            text: t,
                        })
                    })
                    .on_submit(m(Msg::Commit { id: id2, key: key2 })),
            )
            .on_close(m(Msg::PickColor(None)))
    });
    with_popover(trigger, pop)
}

fn place(id: &str, place: Place, ok: String) -> Message {
    m(Msg::Place {
        id: id.to_string(),
        place,
        ok,
    })
}

/// One plugin's sheet (PluginSheet.svelte).
pub fn plugin_sheet<'a>(app: &'a Komble, e: &'a Entry, width: f32) -> Element<'a, Message> {
    let p = &app.plugins;
    let free = p.busy.is_empty();
    let working_here = p.busy == e.id;
    let name = e.name.clone();
    let mut body: Vec<Element<'a, Message>> = Vec::new();

    match e.state {
        State::Installed => {
            let control: Element<'a, Message> = if working_here {
                working()
            } else {
                let id = e.id.clone();
                switch(e.enabled)
                    .on_toggle_maybe(
                        (e.valid && free).then_some(move |v| m(Msg::SetEnabled(id.clone(), v))),
                    )
                    .into()
            };
            body.push(switch_line(
                "On",
                if e.valid {
                    "Off hides it everywhere; it stays installed".into()
                } else {
                    "It doesn’t load, so it can’t be turned on".into()
                },
                control,
            ));
        }
        State::Missing => body.push(sheet_text(format!(
            "{} on your other machine and isn’t installed here.",
            if e.enabled { "It was on" } else { "It was off" }
        ))),
        State::Available => {}
    }

    if !e.valid {
        let problems = if e.problems.is_empty() {
            "Its manifest doesn’t validate.".to_string()
        } else {
            e.problems.join("\n")
        };
        body.push(
            inline_alert(Tone::Danger, "This plugin doesn’t load")
                .icon("alert-circle")
                .description(problems)
                .into(),
        );
    }

    if !e.description.is_empty() {
        body.push(sheet_text(e.description.clone()));
    }

    if !e.kinds.is_empty() {
        body.push(tags(
            "Adds",
            e.kinds
                .iter()
                .map(|k| tag::<Message>(kind_words(k)).into())
                .collect(),
        ));
    }

    let needs = e.needs_list();
    if !needs.is_empty() {
        let items = needs
            .into_iter()
            .map(|n| {
                if e.is_missing(&n) {
                    ewe::widget::tooltip(
                        badge(n).tone(Tone::Warning),
                        "Not on this machine yet: installed first, with your password",
                    )
                    .into()
                } else {
                    mono_tag(n)
                }
            })
            .collect();
        body.push(tags("Needs", items));
        if e.misses_any() && e.state != State::Installed {
            body.push(note(
                "Install puts in what is missing first. You may be asked for your password.",
            ));
        }
    }

    if e.place != Where::Ewe {
        let from = if !e.source.is_empty() && e.place == Where::Git {
            format!("It comes from {}.", e.source)
        } else if e.place == Where::Gone && !e.source.is_empty() {
            format!("It came from {}.", e.source)
        } else {
            "It was copied in from a folder.".into()
        };
        let mut alert = inline_alert(Tone::Warning, "Not from ewe").description(format!(
            "{from} Its code runs unsandboxed inside your shell while it is on, with everything the desktop can do. Read it before you turn it on."
        ));
        if let Some(l) = e.link() {
            alert = alert.action(
                link("Open the source")
                    .external()
                    .on_press(Message::Link(l)),
            );
        }
        body.push(alert.into());
    }

    if let (State::Installed, Some(live)) = (e.state, &e.live) {
        body.push(rule::horizontal(ewe::theme::tokens().shape.border_1).into());
        body.push(over("Options"));
        let w = live.widget.as_ref();
        if live.schema.is_empty() && live.bar.is_none() && w.is_none() {
            body.push(note("Nothing to set: it works as it is."));
        } else {
            let mut rows: Vec<Element<'a, Message>> = Vec::new();
            if let Some(shown) = live.bar {
                let id = e.id.clone();
                rows.push(option_row(
                    "Show in the bar".into(),
                    String::new(),
                    vec![
                        switch(shown)
                            .on_toggle_maybe(free.then_some(move |_| m(Msg::ShowInBar(id.clone()))))
                            .into(),
                    ],
                ));
            }
            if let Some(w) = w {
                let (id, nm, vis) = (e.id.clone(), name.clone(), w.visible);
                rows.push(option_row(
                    "Show on the desktop".into(),
                    String::new(),
                    vec![
                        switch(vis)
                            .on_toggle_maybe(free.then_some(move |_| {
                                place(
                                    &id,
                                    Place {
                                        visible: Some(!vis),
                                        ..Place::default()
                                    },
                                    if vis {
                                        format!("**{nm}** is off the desktop")
                                    } else {
                                        format!("**{nm}** is on the desktop")
                                    },
                                )
                            }))
                            .into(),
                    ],
                ));
            }
            for st in &live.schema {
                rows.push(option_row(
                    st.label.clone(),
                    st.description.clone(),
                    vec![setting_control(app, e, live, st)],
                ));
            }
            body.push(list(rows));
        }

        if let Some(w) = w {
            body.push(over("On the desktop"));
            let (id, nm) = (e.id.clone(), name.clone());
            let pinned = w.pinned;
            let locked = w.locked;
            let level = if w.pin_level.is_empty() {
                "top".to_string()
            } else {
                w.pin_level.clone()
            };
            let id2 = id.clone();
            let id3 = id.clone();
            let nm2 = nm.clone();
            let segs: Vec<Segment<'a, String>> = PIN_LEVELS
                .iter()
                .map(|(v, l)| Segment::new(v.to_string(), *l))
                .collect();
            let id4 = id.clone();
            let mut seg = segmented(segs, level.clone()).size(ControlSize::Sm);
            if free {
                seg = seg.on_change(move |v: String| {
                    place(
                        &id4,
                        Place {
                            pin_level: Some(v),
                            ..Place::default()
                        },
                        "Saved".into(),
                    )
                });
            }
            let at = if w.output.is_empty() {
                format!("At {}, {}", w.x, w.y)
            } else {
                format!("At {}, {} on {}", w.x, w.y, w.output)
            };
            body.push(list(vec![
                option_row(
                    "Pinned".into(),
                    "Keeps it above your windows. The pin on the widget does the same; drag its handle to move it.".into(),
                    vec![
                        switch(pinned)
                            .on_toggle_maybe(free.then_some(move |_| {
                                    place(
                                        &id2,
                                        Place {
                                            pinned: Some(!pinned),
                                            ..Place::default()
                                        },
                                        if pinned {
                                            format!("**{nm2}** is back on the desktop")
                                        } else {
                                            format!("Pinned **{nm2}**")
                                        },
                                    )
                                }))
                            .into(),
                    ],
                ),
                option_row(
                    "When pinned".into(),
                    if level == "overlay" {
                        "Above everything, fullscreen apps and games too.".into()
                    } else {
                        "Above your windows; a fullscreen app still covers it.".into()
                    },
                    vec![seg.into()],
                ),
                option_row(
                    "Lock position".into(),
                    "Stops dragging, so a click never moves it by accident.".into(),
                    vec![
                        switch(locked)
                            .on_toggle_maybe(free.then_some(move |_| {
                                    place(
                                        &id3,
                                        Place {
                                            locked: Some(!locked),
                                            ..Place::default()
                                        },
                                        if locked {
                                            "Unlocked".into()
                                        } else {
                                            "Locked in place".into()
                                        },
                                    )
                                }))
                            .into(),
                    ],
                ),
                option_row(
                    "Position".into(),
                    at,
                    vec![
                        button("Reset")
                            .variant(Variant::Ghost)
                            .size(ControlSize::Sm)
                            .on_press(place(
                                &id,
                                Place {
                                    reset: true,
                                    ..Place::default()
                                },
                                "Back where it started".into(),
                            ))
                            .into(),
                        button("Arrange…")
                            .size(ControlSize::Sm)
                            .on_press(m(Msg::Arrange(id.clone())))
                            .into(),
                    ],
                ),
            ]));
        }
    }

    // the footer
    let mut foot: Vec<Element<'a, Message>> = Vec::new();
    let gap = || -> Element<'a, Message> { space().width(Length::Fill).into() };
    match e.state {
        State::Installed => {
            if e.place == Where::Git {
                foot.push(
                    button("Update")
                        .icon("refresh-cw")
                        .on_press_maybe(free.then(|| m(Msg::Update(e.id.clone()))))
                        .into(),
                );
            } else {
                foot.push(note(if e.place == Where::Ewe {
                    "Updates come with ewe"
                } else {
                    "Remove keeps a backup copy"
                }));
            }
            foot.push(gap());
            let armed = p.confirming.as_deref() == Some(e.id.as_str());
            let press = free.then(|| m(Msg::Remove(e.id.clone())));
            foot.push(if armed {
                button(format!("Remove {name}"))
                    .variant(Variant::Danger)
                    .icon("trash-2")
                    .on_press_maybe(press)
                    .into()
            } else {
                remove_ghost(press)
            });
        }
        State::Available => {
            foot.push(note("Takes a second; the shell restarts"));
            foot.push(gap());
            let b = if working_here {
                button("Installing…").loading(true)
            } else {
                button("Install").icon("download")
            };
            foot.push(
                b.variant(Variant::Primary)
                    .on_press_maybe(free.then(|| m(Msg::Install(e.id.clone()))))
                    .into(),
            );
        }
        State::Missing => {
            foot.push(note(if e.fetchable {
                "Cloned from its git address"
            } else if e.source == "local" {
                "A local folder there: nothing to fetch"
            } else {
                "Comes with the ewe package"
            }));
            foot.push(gap());
            if e.fetchable {
                let b = if working_here {
                    button("Cloning…").loading(true)
                } else {
                    button("Install").icon("download")
                };
                foot.push(
                    b.variant(Variant::Primary)
                        .on_press_maybe(free.then(|| m(Msg::Install(e.id.clone()))))
                        .into(),
                );
            }
        }
    }
    card(
        width,
        tile(e.icon, e.lit(), false),
        e.name.clone(),
        e.subtitle(),
        body,
        foot,
    )
}

/// A Tag in the mono face (`.ewe-tag.ver`): a command or package name.
fn mono_tag<'a>(label: String) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    container(
        text(label)
            .size(s.font_s)
            .line_height(ewe::iced::Pixels(s.line_s))
            .font(ewe::font::MONO)
            .class(TextClass::Secondary),
    )
    .padding(Padding::from([0.0, s.space_s]))
    .height(s.control_sm)
    .center_y(s.control_sm)
    .class(Container::custom(|th: &ewe::Theme| {
        let tk = th.tokens();
        ewe::iced::widget::container::Style {
            border: ewe::theme::outline(tk.color.border_strong, tk.shape.border_1, tk.shape.full),
            ..Default::default()
        }
    }))
    .into()
}

/// Remove at rest: a ghost button in the danger hue, `danger-subtle` under
/// the pointer (`.ewe-btn--ghost.is-danger`); the Button card has no such
/// variant, so its md measures are drawn here.
fn remove_ghost<'a>(on_press: Option<Message>) -> Element<'a, Message> {
    let mt = ControlSize::Md.button();
    let label = row![
        ewe::icon::icon("trash-2").px(mt.icon),
        text("Remove")
            .size(mt.font_size)
            .line_height(ewe::iced::Pixels(mt.line_height))
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
    ]
    .spacing(mt.gap)
    .align_y(Alignment::Center);
    let b = iced_button(container(label).center_y(Length::Fill))
        .padding(Padding::from([0.0, mt.padding_x]))
        .height(mt.height)
        .on_press_maybe(on_press.clone())
        .class(ewe::theme::Button::custom(|t: &ewe::Theme, status| {
            use ewe::iced::widget::button::Status;
            let tk = t.tokens();
            let c = &tk.color;
            let (fill, ink) = match status {
                Status::Disabled => (None, c.text_disabled),
                Status::Hovered | Status::Pressed => {
                    (Some(ewe::theme::bg(c.danger_subtle)), c.danger)
                }
                Status::Active => (None, c.danger),
            };
            ewe::iced::widget::button::Style {
                background: fill,
                text_color: ewe::theme::color(ink),
                border: ewe::iced::Border {
                    radius: tk.shape.secondary.into(),
                    ..Default::default()
                },
                shadow: ewe::iced::Shadow::default(),
                snap: true,
            }
        }));
    ewe::focus::focusable(b)
        .on_activate_maybe(on_press)
        .ring(ewe::focus::Ring::Outside)
        .radius(ewe::theme::tokens().shape.secondary)
        .into()
}

/// The Add plugin sheet: the git address, and the trust model right where it
/// applies.
pub fn add_sheet<'a>(app: &'a Komble, width: f32) -> Element<'a, Message> {
    let p = &app.plugins;
    let adding = p.busy == "add";
    let body: Vec<Element<'a, Message>> = vec![
        text_field("https://github.com/someone/ewe-something.git", p.url.clone())
            .label("Git address")
            .icon("git-branch")
            .helper("https://… or git@… — Komble clones it and checks its manifest.")
            .disabled(adding)
            .on_input(|u| m(Msg::Url(u)))
            .on_submit(m(Msg::Add))
            .into(),
        switch_line(
            "Turn on after install",
            "Off: it is installed and does nothing until you turn it on".into(),
            switch(p.enable_new)
                .on_toggle(|v| m(Msg::EnableNew(v)))
                .into(),
        ),
        inline_alert(Tone::Warning, "Read it before you turn it on")
            .description(
                "Installing never runs plugin code. Turning it on does: unsandboxed, inside your shell, with everything the desktop can do.",
            )
            .action(
                link("Open the reference plugin")
                    .external()
                    .on_press(Message::Link(EXAMPLE.into())),
            )
            .into(),
    ];
    let add = if adding {
        button("Cloning…").loading(true)
    } else {
        button("Add")
    };
    let foot: Vec<Element<'a, Message>> = vec![
        space().width(Length::Fill).into(),
        button("Cancel")
            .variant(Variant::Ghost)
            .on_press(m(Msg::CloseSheet))
            .into(),
        add.variant(Variant::Primary)
            .on_press_maybe((!p.url.trim().is_empty() && !adding).then_some(m(Msg::Add)))
            .into(),
    ];
    card(
        width,
        tile("git-branch", false, false),
        "Add plugin".into(),
        "From a git address".into(),
        body,
        foot,
    )
}

/// The New plugin sheet: a plugin repository of your own.
pub fn new_sheet<'a>(app: &'a Komble, width: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let p = &app.plugins;
    let mut checks = Row::new().spacing(s.space_md);
    for (i, ((_, label), on)) in NEW_KINDS.iter().zip(p.new_kinds).enumerate() {
        checks = checks.push(checkbox(*label, on).on_toggle(move |v| m(Msg::NewKind(i, v))));
    }
    // `.folder-btn`: a secondary button stretched across the field, its
    // label at the start (the Button card centres one)
    let folder = iced_button(
        container(
            row![
                ewe::icon::icon("folder-open"),
                ellipsis(if p.new_dir.is_empty() {
                    "Choose a folder…".to_string()
                } else {
                    p.new_dir.clone()
                })
                .size(s.font_md)
                .line_height(ewe::iced::Pixels(s.line_md))
                .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
                .width(Length::Fill)
            ]
            .spacing(s.space_xs)
            .align_y(Alignment::Center),
        )
        .center_y(Length::Fill),
    )
    .padding(Padding::from([0.0, s.space_s + s.space_xs]))
    .height(s.control_md)
    .width(Length::Fill)
    .class(BtnClass::Secondary)
    .on_press(m(Msg::PickDir));
    let body: Vec<Element<'a, Message>> = vec![
        sheet_text("A working plugin per kind, a README that explains the contract, an MIT license and a first commit. You write the QML; ewe places it and shows its settings here.".into()),
        text_field("acme.clock", p.new_id.clone())
            .label("ID")
            .helper("namespace.name")
            .on_input(|v| m(Msg::NewId(v)))
            .into(),
        text_field("Big clock", p.new_name.clone())
            .label("Name")
            .optional(true)
            .on_input(|v| m(Msg::NewName(v)))
            .into(),
        field(checks.wrap().vertical_spacing(s.space_s)).label("Kinds").into(),
        field(folder).label("Folder").into(),
    ];
    let foot: Vec<Element<'a, Message>> = vec![
        space().width(Length::Fill).into(),
        button("Cancel")
            .variant(Variant::Ghost)
            .on_press(m(Msg::CloseSheet))
            .into(),
        button("Create")
            .variant(Variant::Primary)
            .on_press_maybe(p.can_create().then_some(m(Msg::Create)))
            .into(),
    ];
    card(
        width,
        tile("file-code", false, false),
        "New plugin".into(),
        "A repository to write your own in".into(),
        body,
        foot,
    )
}
