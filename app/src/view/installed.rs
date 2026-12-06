//! Installed (Installed.svelte, AppTile.svelte, InstalledLists.svelte): the
//! Applications grid — the app's icon (64), its name, one quiet line; no fill
//! at rest, the hover fill on pointing, ⋯ in the corner while pointed at; a
//! click starts the app, ⋯ and a right click open its menu (Open, then Remove
//! or Hide, two presses) — what still needs something above it, the search,
//! and what Komble installed with no app of its own below. Without eep's
//! cards, the four lists. Also the parts Updates shares: rows, the busy line,
//! the ghost danger button, the page and the windowed blocks of a long list.

use std::collections::HashSet;

use ewe::iced::widget::{
    Column, Row, button as iced_button, column, container, mouse_area, row, sensor, space, stack,
    text,
};
use ewe::iced::{Pixels, Shadow};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Text as TextClass, Theme, bg, color, rounded};
use ewe::widget::{
    MenuAt, Variant, badge, button, ellipsis, empty_state, header_bar, icon_button, inline_alert,
    menu, menu_at, menu_item, search_field, spinner, tag, tooltip,
};

use super::Layout;
use super::foryou::{group, group_head, well};
use super::icon::{Side, app_icon, app_icon_on};
use crate::app::{Komble, Message};
use crate::model::Page;
use crate::model::installed::{Cards, Msg as M, TakeAway, Tile, format_date};
use crate::model::names::display_name;

fn wrap(m: M) -> Message {
    Message::Installed(m)
}

// ---------------------------------------------------------------------------
// Parts both pages use
// ---------------------------------------------------------------------------

/// `.ewe-row`'s three heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowSize {
    /// `--dense`: 28px, 2px above and below, an 8px gap.
    Dense,
    /// 32px.
    Default,
    /// `--tall`: 48px (a 32px icon and two lines).
    Tall,
}

/// A row of a list well: an optional lead, the title over its line, the
/// trailing controls (`.ewe-row`). The title and the line truncate.
pub(crate) fn row_of<'a>(
    lead: Option<Element<'a, Message>>,
    title: Element<'a, Message>,
    desc: Option<Element<'a, Message>>,
    trail: Option<Element<'a, Message>>,
    size: RowSize,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let (min_h, pad_y, gap) = match size {
        RowSize::Dense => (s.control_md, s.space_xxs, s.space_s),
        RowSize::Default => (s.control_lg, s.space_xs, s.space_s + s.space_xs),
        RowSize::Tall => (s.control_2xl, s.space_xs, s.space_s + s.space_xs),
    };
    let mut texts = Column::new().width(Length::Fill).push(title);
    if let Some(d) = desc {
        texts = texts.push(d);
    }
    let mut inner = Row::new().spacing(gap).align_y(Alignment::Center);
    if let Some(l) = lead {
        inner = inner.push(l);
    }
    inner = inner.push(texts);
    if let Some(t) = trail {
        inner = inner.push(t);
    }
    // min-height: a strut that takes no spacing slot of its own
    let line = row![space().height(min_h - 2.0 * pad_y), inner].align_y(Alignment::Center);
    container(line)
        .padding(Padding::from([pad_y, s.space_s]))
        .width(Length::Fill)
        .into()
}

/// `.ewe-row__title`: 13px, one line.
pub(crate) fn row_title<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    ellipsis(words)
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .class(TextClass::Primary)
        .width(Length::Fill)
        .into()
}

/// `.ewe-row__desc`: 12px muted, one line.
pub(crate) fn row_desc<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    ellipsis(words)
        .size(s.font_xs)
        .line_height(Pixels(s.line_xs))
        .class(TextClass::Muted)
        .width(Length::Fill)
        .into()
}

/// `.ewe-row__trail`: its parts 8px apart.
pub(crate) fn trail<'a>(parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    Row::with_children(parts)
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .into()
}

/// `.busy`: a small spinner and what is happening, muted.
pub(crate) fn busy<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    row![
        spinner().size(IconSize::Sm),
        text(words)
            .size(s.font_s)
            .line_height(Pixels(s.line_s))
            .class(TextClass::Muted)
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center)
    .into()
}

/// `.ewe-btn--ghost.is-danger`, small: `danger` text, `danger-subtle` under
/// the pointer (libewe's ghost button has no danger tone).
pub(crate) fn ghost_danger<'a>(
    icon_name: &'static str,
    label: String,
    on_press: Message,
) -> Element<'a, Message> {
    let m = ControlSize::Sm.button();
    let content = row![
        ewe::icon::icon(icon_name).px(m.icon),
        text(label)
            .size(m.font_size)
            .line_height(Pixels(m.line_height))
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .wrapping(ewe::iced::widget::text::Wrapping::None),
    ]
    .spacing(m.gap)
    .align_y(Alignment::Center);
    let class = BtnClass::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        use ewe::iced::widget::button::Status;
        let fill = match status {
            Status::Hovered | Status::Pressed => Some(bg(c.danger_subtle)),
            _ => None,
        };
        ewe::iced::widget::button::Style {
            background: fill,
            text_color: color(if status == Status::Disabled {
                c.text_disabled
            } else {
                c.danger
            }),
            border: rounded(tk.shape.primary),
            shadow: Shadow::default(),
            snap: true,
        }
    });
    let b = iced_button(container(content).center_y(Length::Fill))
        .padding(Padding::from([0.0, m.padding_x]))
        .height(m.height)
        .on_press(on_press.clone())
        .class(class);
    ewe::focus::focusable(b)
        .on_activate(on_press)
        .ring(ewe::focus::Ring::Outside)
        .radius(ewe::theme::tokens().shape.primary)
        .into()
}

/// A list row's Remove, two presses: ghost with the trash glyph, then the
/// danger button naming the app (`confirming`).
pub(crate) fn remove_button<'a>(
    armed: bool,
    name: &str,
    on_press: Message,
) -> Element<'a, Message> {
    if armed {
        button(format!("Remove {name}"))
            .icon("trash-2")
            .variant(Variant::Danger)
            .size(ControlSize::Sm)
            .on_press(on_press)
            .into()
    } else {
        ghost_danger("trash-2", "Remove".into(), on_press)
    }
}

/// A compact empty state inside a well (`.ewe-empty--compact`).
pub(crate) fn compact_empty<'a>(
    glyph: &'a str,
    title: String,
    desc: Option<&'static str>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut e = empty_state(glyph, title).compact();
    if let Some(d) = desc {
        e = e.description(d);
    }
    if let Some(a) = action {
        e = e.action(a);
    }
    e.into()
}

/// The page (`.page`): 24px sides, 32px under, blocks 8px apart, at most
/// 720px wide (`wide`: the whole pane, `.page--wide`), scrolling. `on_scroll`
/// is not needed: the long lists window themselves ([`windowed`]).
pub(crate) fn page<'a>(
    blocks: Vec<Element<'a, Message>>,
    wide: bool,
    id: &'static str,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut col = Column::with_children(blocks)
        .spacing(s.space_s)
        .width(Length::Fill);
    if !wide {
        // panel-lg + 5 × space-lg
        col = col.max_width(s.panel_lg + 5.0 * s.space_lg);
    }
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
        .id(id)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// How many rows a windowed block holds.
const BLOCK: usize = 4;

/// `n` rows of one height (`row_h`, `gap` apart) built only near the view: in
/// blocks of [`BLOCK`], each watched by iced's `sensor`; a block more than a
/// screen away is a space as tall as its rows. The blocks within the first
/// screen and a half are always built (the first frame never flashes empty).
/// `on(block, near)` is the page's message.
pub(crate) fn windowed<'a>(
    n: usize,
    row_h: f32,
    gap: f32,
    screen: f32,
    near: &HashSet<usize>,
    build: impl Fn(usize) -> Element<'a, Message>,
    on: fn(usize, bool) -> Message,
) -> Element<'a, Message> {
    let pitch = row_h + gap;
    let blocks = n.div_ceil(BLOCK);
    let mut col = Column::new().spacing(gap).width(Length::Fill);
    for b in 0..blocks {
        let first = b * BLOCK;
        let last = (first + BLOCK).min(n);
        let rows = last - first;
        let height = rows as f32 * pitch - gap;
        let up_front = (first as f32) * pitch < 1.5 * screen;
        let content: Element<'a, Message> = if up_front || near.contains(&b) {
            Column::with_children((first..last).map(&build))
                .spacing(gap)
                .width(Length::Fill)
                .into()
        } else {
            space().height(height).width(Length::Fill).into()
        };
        col = col.push(
            sensor(content)
                .key((n, b))
                .anticipate(screen)
                .on_show(move |_| on(b, true))
                .on_hide(on(b, false)),
        );
    }
    col.into()
}

/// What still needs something (AppNeeds.svelte): a warning with the fix.
fn needs_alerts<'a>(app: &'a Komble, key: &str, name: &str) -> Vec<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let i = &app.installed;
    let Some(list) = i.needs.get(key) else {
        return Vec::new();
    };
    list.iter()
        .map(|n| {
            let fixing = i.fixing.as_deref() == Some(n.id.as_str());
            let b = button(if fixing {
                "Getting it…".to_string()
            } else {
                n.action.clone()
            })
            .icon("download")
            .variant(Variant::Primary)
            .size(ControlSize::Sm)
            .on_press_maybe(
                i.fixing
                    .is_none()
                    .then(|| wrap(M::Fix(n.id.clone(), name.to_string()))),
            );
            // `.need { margin: space-s 0 }`
            container(
                inline_alert(Tone::Warning, n.title.clone())
                    .description(n.detail.clone())
                    .action(b),
            )
            .padding(Padding::from([s.space_s, 0.0]))
            .width(Length::Fill)
            .into()
        })
        .collect()
}

/// A Group's header with a description under its title (`.ewe-section`).
fn group_head_desc<'a>(title: String, desc: &'static str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let titles = column![
        styled(Type::Overline, title).class(TextClass::Muted),
        text(desc)
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .class(TextClass::Secondary),
    ]
    .spacing(s.space_xxs)
    .width(Length::Fill);
    row![space().height(s.control_sm), titles]
        .align_y(Alignment::End)
        .width(Length::Fill)
        .into()
}

/// The source of a package Komble installed: the AUR as a warning badge,
/// anything else as a tag.
fn source_mark<'a>(source: &str) -> Element<'a, Message> {
    if source == "aur" {
        badge("AUR").tone(Tone::Warning).into()
    } else {
        let label = if source == "repo" || source.is_empty() {
            "Repository".to_string()
        } else {
            source.to_string()
        };
        tag(label).into()
    }
}

/// `version · words · date`, the empty parts left out.
fn line(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

// ---------------------------------------------------------------------------
// The grid
// ---------------------------------------------------------------------------

/// `.app-grid`'s columns: as many of at least 7 × `space-md` (112px, Files'
/// columns) as fit, `space-xs` apart, sharing the width.
fn columns(width: f32) -> (usize, f32) {
    let s = ewe::theme::tokens().size;
    let (min, gap) = (7.0 * s.space_md, s.space_xs);
    let cols = (((width + gap) / (min + gap)).floor() as usize).max(1);
    let cell = ((width - (cols - 1) as f32 * gap) / cols as f32).max(1.0);
    (cols, cell)
}

/// A tile's height: 12px over the 64px icon and its 8px, the name, the line,
/// 2px between, 8px under. Every tile is as tall (one row height), line or not.
pub fn tile_height() -> f32 {
    let s = ewe::theme::tokens().size;
    (s.space_s + s.space_xs)
        + s.icon_4xl
        + s.space_s
        + s.space_xxs
        + s.line_md
        + s.space_xxs
        + s.line_xs
        + s.space_s
}

/// The ⋯ button's widget id (its menu opens under it).
fn more_id(key: &str) -> String {
    format!("installed-more-{key}")
}

/// `.app-tile__open`: no fill at rest, `surface-hover` pointed at or while
/// its menu is open, `surface-pressed` pressed; `rounded`.
fn tile_class(open: bool) -> BtnClass<'static> {
    BtnClass::custom(move |t: &Theme, status| {
        use ewe::iced::widget::button::Status;
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            Status::Pressed => Some(c.surface_pressed),
            Status::Hovered => Some(c.surface_hover),
            _ if open => Some(c.surface_hover),
            _ => None,
        };
        ewe::iced::widget::button::Style {
            background: fill.map(bg),
            text_color: color(c.text_primary),
            border: rounded(tk.shape.rounded),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

fn tile<'a>(app: &'a Komble, t: &Tile, width: f32) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let i = &app.installed;
    let hovered = i.hovered.as_deref() == Some(t.key.as_str());
    let open = i.menu.as_ref().is_some_and(|m| m.key == t.key);
    let starting = i.opening.as_deref() == Some(t.key.as_str());
    let icon = container(app_icon_on(
        app,
        &t.name,
        &t.icon,
        false,
        Side::Xl,
        hovered || open,
    ))
    .padding(Padding {
        bottom: s.space_s,
        ..Padding::ZERO
    });
    let name = ellipsis(t.name.clone())
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .class(TextClass::Primary)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    let under: Element<'a, Message> = if !t.busy.is_empty() || starting {
        let words = if t.busy.is_empty() {
            "Opening…".to_string()
        } else {
            t.busy.clone()
        };
        row![
            spinner().size(IconSize::Sm),
            text(words)
                .size(s.font_xs)
                .line_height(Pixels(s.line_xs))
                .class(TextClass::Muted)
                .wrapping(ewe::iced::widget::text::Wrapping::None),
        ]
        .spacing(s.space_xs)
        .align_y(Alignment::Center)
        .into()
    } else {
        ellipsis(t.line.clone())
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .class(if t.lit {
                TextClass::Accent
            } else {
                TextClass::Muted
            })
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .into()
    };
    let body = column![icon, name, under]
        .spacing(s.space_xxs)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    let press = (!t.locked).then(|| wrap(M::Open(t.key.clone())));
    let face = iced_button(body)
        .padding(Padding {
            top: s.space_s + s.space_xs,
            right: s.space_s,
            bottom: s.space_s,
            left: s.space_s,
        })
        .width(width)
        .height(tile_height())
        .on_press_maybe(press.clone())
        .class(tile_class(open));
    let face = ewe::focus::focusable(face)
        .on_activate_maybe(press)
        .ring(ewe::focus::Ring::Inside)
        .radius(tk.shape.rounded);
    let face: Element<'a, Message> = if t.tip.is_empty() {
        face.into()
    } else {
        tooltip(face, t.tip.clone()).into()
    };
    let menu_ok = t.take_away.is_some() || !t.cli;
    let mut layers = stack![face].width(width).height(tile_height());
    // ⋯ while pointed at, or while its menu is open (an app being taken
    // away has none)
    if t.take_away.is_some() && !t.locked && (hovered || open) {
        let more = icon_button("ellipsis", format!("More for {}", t.name))
            .size(ControlSize::Sm)
            .on_press(wrap(M::Menu(t.key.clone(), true)));
        layers = layers.push(
            container(container(more).id(more_id(&t.key)))
                .padding(s.space_xs)
                .align_right(Length::Fill)
                .align_top(Length::Fill),
        );
    }
    let mut area = mouse_area(layers)
        .on_enter(wrap(M::Hover(t.key.clone(), true)))
        .on_exit(wrap(M::Hover(t.key.clone(), false)));
    if menu_ok && !t.locked {
        area = area.on_right_press(wrap(M::Menu(t.key.clone(), false)));
    }
    area.into()
}

/// The tile menu: Open (an app to start), then Remove or Hide (two presses).
fn tile_menu<'a>(t: &Tile, armed: bool) -> ewe::widget::Menu<'a, Message> {
    let mut m = menu();
    if !t.cli {
        m = m.item(
            menu_item("Open")
                .icon("app-window")
                .on_press(wrap(M::Open(t.key.clone()))),
        );
    }
    if let Some(what) = &t.take_away {
        if !t.cli {
            m = m.divider();
        }
        let word = what.word();
        let label = if armed {
            format!("{word} {}", t.name)
        } else {
            word.to_string()
        };
        let mut item = menu_item(label)
            .icon(if matches!(what, TakeAway::Hide { .. }) {
                "eye-off"
            } else {
                "trash-2"
            })
            .on_press(wrap(M::MenuTakeAway(t.key.clone())));
        if word == "Remove" {
            item = item.danger();
        }
        m = m.item(item);
    }
    m
}

fn grid<'a>(app: &'a Komble, layout: &Layout, tiles: &[&Tile]) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let (cols, cell) = columns(layout.content_width());
    let rows = tiles.len().div_ceil(cols);
    let owned: Vec<Tile> = tiles.iter().map(|t| (*t).clone()).collect();
    windowed(
        rows,
        tile_height(),
        s.space_xs,
        layout.height,
        &app.installed.blocks,
        move |r| {
            let mut line = Row::new().spacing(s.space_xs);
            for t in owned.iter().skip(r * cols).take(cols) {
                line = line.push(tile(app, t, cell));
            }
            line.into()
        },
        |b, near| Message::Installed(M::Block(b, near)),
    )
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

fn discover_button<'a>(primary: bool) -> Element<'a, Message> {
    let b = button("Discover apps").on_press(Message::Go(Page::Discover));
    if primary {
        b.icon("compass").variant(Variant::Primary).into()
    } else {
        b.size(ControlSize::Sm).into()
    }
}

/// The other packages (installed with Komble, no app of their own).
fn other_rows<'a>(app: &'a Komble) -> Vec<Element<'a, Message>> {
    let i = &app.installed;
    let mut rows = Vec::new();
    for d in i.others() {
        if !i.matches(&[&d.package, &d.description]) {
            continue;
        }
        let key = format!("pkg:{}", d.package);
        let act: Element<'a, Message> = if app.store.busy_pkgs.contains(&d.package) {
            busy("Removing…".into())
        } else {
            remove_button(
                i.confirming.as_deref() == Some(key.as_str()),
                &d.package,
                wrap(M::Confirm(key.clone())),
            )
        };
        rows.push(row_of(
            Some(app_icon(app, &d.package, "", true, Side::Sm)),
            row_title(d.package.clone()),
            Some(row_desc(line(&[
                &d.version,
                &d.description,
                &format_date(d.installed_at),
            ]))),
            Some(trail(vec![source_mark(&d.source), act])),
            RowSize::Default,
        ));
        rows.extend(needs_alerts(app, &d.package, &d.package));
    }
    rows
}

fn grid_page<'a>(app: &'a Komble, layout: &Layout) -> Vec<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let i = &app.installed;
    let tiles = i.tiles(app);
    if tiles.is_empty() && i.others().is_empty() {
        return vec![
            empty_state("package", "Nothing installed yet")
                .description(
                    "Apps you install from Discover, the AUR or an AppImage file show up here.",
                )
                .action(discover_button(true))
                .into(),
        ];
    }
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    // what an app still needs before it works (needs.rs): nothing, nearly always
    for (key, name) in i.needing(&tiles) {
        out.extend(needs_alerts(app, &key, &name));
    }
    out.push(
        search_field("Search installed apps", i.query.clone())
            .on_input(|q| wrap(M::Query(q)))
            .on_clear(wrap(M::Query(String::new())))
            .into(),
    );
    let shown = i.shown(&tiles);
    let n = shown.len();
    let body: Element<'a, Message> = if shown.is_empty() {
        compact_empty(
            "search",
            format!("No app matches “{}”", i.query.trim()),
            None,
            None,
        )
    } else {
        grid(app, layout, &shown)
    };
    out.push(group(
        column![group_head(format!("Apps · {n}"), None), body].spacing(s.space_s),
    ));
    let others = other_rows(app);
    if !others.is_empty() {
        let n = i
            .others()
            .iter()
            .filter(|d| i.matches(&[&d.package, &d.description]))
            .count();
        out.push(group(
            column![
                group_head_desc(
                    format!("Other packages · {n}"),
                    "Installed with Komble, with no app of their own: libraries and command-line tools",
                ),
                well(others),
            ]
            .spacing(s.space_s),
        ));
    }
    out
}

/// InstalledLists.svelte: ewe's own apps, eep apps, AppImages, packages.
fn lists<'a>(app: &'a Komble) -> Vec<Element<'a, Message>> {
    let s = ewe::theme::tokens().size;
    let i = &app.installed;
    let l = &i.lists;
    if i.nothing() {
        // one empty state for the page, not one per group
        return vec![
            empty_state("package", "Nothing installed with Komble yet")
                .description(
                    "Apps you install from Discover, the AUR or an AppImage file show up here.",
                )
                .action(discover_button(true))
                .into(),
        ];
    }
    let armed = |k: &str| i.confirming.as_deref() == Some(k);
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    let mut first = true;
    let mut push =
        |out: &mut Vec<Element<'a, Message>>, title: String, rows: Vec<Element<'a, Message>>| {
            let block = column![group_head(title, None), well(rows)].spacing(s.space_s);
            // the first group sits right under the header
            out.push(if first { block.into() } else { group(block) });
            first = false;
        };
    // The desktop's own apps arrive as dependencies of the ewe package: no
    // Remove (pacman would refuse while ewe depends on them).
    if !l.first_party.is_empty() {
        let rows = l
            .first_party
            .iter()
            .map(|f| {
                let name = display_name(&f.pkg).to_string();
                let r = row_of(
                    Some(app_icon(app, &name, "", true, Side::Sm)),
                    row_title(name),
                    Some(row_desc(f.summary.clone())),
                    Some(
                        text(f.version.clone())
                            .size(s.font_s)
                            .line_height(Pixels(s.line_s))
                            .font(ewe::font::MONO)
                            .class(TextClass::Muted)
                            .into(),
                    ),
                    RowSize::Tall,
                );
                tooltip(
                    r,
                    format!("{}: comes with ewe and updates with the desktop", f.pkg),
                )
                .into()
            })
            .collect();
        push(
            &mut out,
            format!("ewe apps · {}", l.first_party.len()),
            rows,
        );
    }
    if app.store.eep_on || !l.eep.is_empty() {
        let rows = if l.eep.is_empty() {
            vec![compact_empty(
                "app-window",
                "No eep apps yet".into(),
                Some("eep apps come ready-built and live in Applications, one folder each."),
                Some(discover_button(false)),
            )]
        } else {
            l.eep
                .iter()
                .map(|a| {
                    let key = format!("eep:{}", a.id);
                    let known = app.store.eep_apps.iter().find(|x| x.id == key);
                    let avail = match known {
                        Some(k) if k.update => {
                            if k.version == a.version {
                                "Update available".to_string()
                            } else {
                                format!("{} available", k.version)
                            }
                        }
                        _ => String::new(),
                    };
                    let cli = if a.kind == "cli" {
                        "Command-line tool"
                    } else {
                        ""
                    };
                    let act = match app.store.eep_busy.get(&key) {
                        Some(v) => busy(
                            match v.as_str() {
                                "install" => "Installing…",
                                "update" => "Updating…",
                                _ => "Removing…",
                            }
                            .into(),
                        ),
                        None => remove_button(armed(&key), &a.name, wrap(M::Confirm(key.clone()))),
                    };
                    row_of(
                        Some(app_icon(
                            app,
                            &a.name,
                            known.map(|k| k.icon.as_str()).unwrap_or(""),
                            false,
                            Side::Sm,
                        )),
                        row_title(a.name.clone()),
                        Some(row_desc(line(&[&a.version, cli, &avail]))),
                        Some(trail(vec![tag("eep").into(), act])),
                        RowSize::Tall,
                    )
                })
                .collect()
        };
        push(&mut out, format!("eep apps · {}", l.eep.len()), rows);
    }
    let rows = if l.appimages.is_empty() {
        vec![compact_empty(
            "app-window",
            "No AppImages yet".into(),
            Some("Install one from Discover, or drop an .AppImage file on this window."),
            Some(discover_button(false)),
        )]
    } else {
        let mut rows = Vec::new();
        for e in &l.appimages {
            let key = format!("ai:{}", e.id);
            let act = if app.store.progress.contains_key(&e.id) {
                busy("Updating…".into())
            } else {
                remove_button(armed(&key), &e.name, wrap(M::Confirm(key.clone())))
            };
            rows.push(row_of(
                Some(app_icon(app, &e.name, &e.icon_url, false, Side::Sm)),
                row_title(e.name.clone()),
                Some(row_desc(line(&[
                    &e.version,
                    &format_date(e.installed_at),
                    &e.path,
                ]))),
                Some(trail(vec![tag("AppImage").into(), act])),
                RowSize::Tall,
            ));
            rows.extend(needs_alerts(app, &e.id, &e.name));
        }
        rows
    };
    push(&mut out, format!("AppImages · {}", l.appimages.len()), rows);
    let rows = if l.tracked.is_empty() {
        vec![compact_empty(
            "package",
            "No packages yet".into(),
            Some("Packages you install from the repositories or the AUR show up here."),
            Some(discover_button(false)),
        )]
    } else {
        let mut rows = Vec::new();
        for d in &l.tracked {
            let key = format!("pkg:{}", d.package);
            rows.push(row_of(
                Some(app_icon(app, &d.package, "", true, Side::Sm)),
                row_title(d.package.clone()),
                Some(row_desc(line(&[
                    &d.version,
                    &d.description,
                    &format_date(d.installed_at),
                ]))),
                Some(trail(vec![
                    source_mark(&d.source),
                    remove_button(armed(&key), &d.package, wrap(M::Confirm(key.clone()))),
                ])),
                RowSize::Tall,
            ));
            rows.extend(needs_alerts(app, &d.package, &d.package));
        }
        rows
    };
    push(
        &mut out,
        format!("Packages installed with Komble · {}", l.tracked.len()),
        rows,
    );
    out
}

pub fn view<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let i = &app.installed;
    let grid = i.grid(app.store.eep_on);
    let desc = if grid {
        "Every app on this computer, as in Applications"
    } else {
        "Apps Komble manages on this machine"
    };
    let mut blocks: Vec<Element<'a, Message>> =
        vec![header_bar("Installed").page().subtitle(desc).into()];
    if grid {
        blocks.extend(grid_page(app, layout));
    } else if i.lists.cards != Cards::Unread {
        blocks.extend(lists(app));
    }
    let body = page(blocks, grid, crate::model::installed::PAGE_ID);
    // the tile menu the app holds: at the pointer (a right click) or under ⋯
    let open = i.menu.as_ref().and_then(|m| {
        let tiles = i.tiles(app);
        let t = tiles.into_iter().find(|t| t.key == m.key)?;
        let at = if m.from_more {
            MenuAt::Widget(more_id(&t.key).into())
        } else {
            MenuAt::Pointer
        };
        Some((at, tile_menu(&t, m.armed)))
    });
    menu_at(body, open).on_close(wrap(M::MenuClosed)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_takes_files_columns() {
        let s = ewe::theme::tokens().size;
        let min = 7.0 * s.space_md;
        // 1035px of content: 8 columns of 112 + 4 between, stretched
        let (cols, cell) = columns(8.0 * min + 7.0 * s.space_xs + 20.0);
        assert_eq!(cols, 8);
        assert!(cell > min);
        let (cols, _) = columns(min - 1.0);
        assert_eq!(cols, 1);
    }
}
