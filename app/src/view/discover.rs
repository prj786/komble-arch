//! Discover (Discover.svelte): the page that takes the whole pane. The header
//! with Refresh; the toolbar (search, the category or repository, the source);
//! curated "Popular" chips while nothing is typed; then the windowed grid of
//! App cards (`virtual_grid`: only the rows in view are built), or the
//! skeleton, an error, or the empty state that says which filter to drop.

use ewe::iced::widget::{Column, Row, column, container, row, text};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::segmented::Segment;
use ewe::widget::{
    Variant, button, empty_state, header_bar, link, search_field, segmented, select, spinner, tag,
    virtual_grid,
};

use super::Layout;
use super::card::{self, app_card, curated_card, skeleton_card};
use crate::app::{DiscoverMsg as M, Komble, Message};
use crate::model::curated;
use crate::model::discover::Source;

/// An option of a select: what it says and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Opt {
    pub value: String,
    pub label: String,
}

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The select's options: every category, or every repository with its count.
pub fn options(app: &Komble) -> Vec<Opt> {
    let d = &app.discover;
    if d.source == Source::Pkg {
        std::iter::once(Opt {
            value: String::new(),
            label: "All repositories".into(),
        })
        .chain(d.sections.iter().map(|(n, c)| Opt {
            value: n.clone(),
            label: format!("{n} ({c})"),
        }))
        .collect()
    } else {
        std::iter::once(Opt {
            value: String::new(),
            label: "All categories".into(),
        })
        .chain(d.categories.iter().map(|c| Opt {
            value: c.clone(),
            label: c.clone(),
        }))
        .collect()
    }
}

/// The grid's column count (`repeat(auto-fill, minmax(208px, 1fr))`).
pub fn columns(width: f32) -> usize {
    let (min, gap) = (card::column_min(), card::gap());
    (((width + gap) / (min + gap)).floor() as usize).max(1)
}

fn toolbar<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = &app.discover;
    let field = search_field(d.placeholder(&app.store), d.query.clone())
        .on_input(|q| Message::Discover(M::Query(q)))
        .on_clear(Message::Discover(M::Query(String::new())));
    let field: Element<'a, Message> = container(field).width(Length::Fill).into();
    let opts = options(app);
    let chosen = if d.source == Source::Pkg {
        &d.pkg_repo
    } else {
        &d.category
    };
    let picked = opts
        .iter()
        .find(|o| &o.value == chosen)
        .cloned()
        .or_else(|| opts.first().cloned());
    // the select only for the sources that have one (not the AUR, not eep)
    let sel: Option<Element<'a, Message>> = (d.source != Source::Aur && d.source != Source::Eep)
        .then(|| {
            let pkg = d.source == Source::Pkg;
            select(opts, picked)
                .on_change(move |o: Opt| {
                    Message::Discover(if pkg {
                        M::Repo(o.value)
                    } else {
                        M::Category(o.value)
                    })
                })
                .width(7.0 * s.control_md)
                .into()
        });
    let segs: Vec<Segment<'a, Source>> = d
        .sources(&app.store)
        .into_iter()
        .map(|v| Segment::new(v, v.label()))
        .collect();
    let seg: Element<'a, Message> = segmented(segs, d.source)
        .accent(true)
        .on_change(|v| Message::Discover(M::Source(v)))
        .into();

    // `.toolbar` wraps: the search field grows from 196px; what does not fit
    // goes to the next line
    let width = layout.content_width();
    let basis = 7.0 * s.control_md;
    let seg_w = seg_width(app);
    let sel_w = if sel.is_some() {
        basis + s.space_s
    } else {
        0.0
    };
    if basis + sel_w + s.space_s + seg_w <= width {
        let mut r = Row::new()
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .push(field);
        if let Some(x) = sel {
            r = r.push(x);
        }
        r.push(seg).into()
    } else {
        let mut first = Row::new()
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .push(field);
        if let Some(x) = sel {
            first = first.push(x);
        }
        column![first, row![seg]].spacing(s.space_s).into()
    }
}

/// The source control's width, as the segments' labels make it.
fn seg_width(app: &Komble) -> f32 {
    let s = ewe::theme::tokens().size;
    // each segment: its label plus 12px a side, the well's 2px padding
    let per =
        |l: &str| l.chars().count() as f32 * s.font_md * 0.56 + 2.0 * (s.space_s + s.space_xs);
    app.discover
        .sources(&app.store)
        .iter()
        .map(|v| per(v.label()))
        .sum::<f32>()
        + 2.0 * s.space_xxs
}

fn popular<'a>(app: &'a Komble) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = &app.discover;
    let chips = curated::categories()
        .iter()
        .fold(Row::new().spacing(s.space_s), |r, c| {
            r.push(
                tag(c.title.clone())
                    .icon(c.lucide())
                    .size(ControlSize::Md)
                    .selected(d.curated == c.id)
                    .on_press(Message::Discover(M::Curated(c.id.clone()))),
            )
        });
    let chips = chips.wrap().vertical_spacing(s.space_s);
    let small = |w: String, class: TextClass| {
        text(w)
            .size(s.font_s)
            .line_height(ewe::iced::Pixels(s.line_s))
            .class(class)
    };
    let line: Element<'a, Message> = match d.popular_category() {
        Some(c) => row![
            small(c.blurb.clone(), TextClass::Secondary),
            link("Back to the full catalog").on_press(Message::Discover(M::Curated(String::new()))),
        ]
        .spacing(s.space_s)
        .wrap()
        .into(),
        None => small(
            "Choose a category to see the apps most people install first: a browser, an editor, a language toolchain."
                .into(),
            TextClass::Muted,
        )
        .into(),
    };
    column![
        ewe::typography::styled(Type::H4, "Popular").class(TextClass::Primary),
        chips,
        line
    ]
    .spacing(s.space_s)
    .into()
}

/// The chosen category's cards: the grid's columns, every row as tall as its
/// tallest card (a note makes one a line taller).
fn popular_grid<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let Some(cat) = app.discover.popular_category() else {
        return container(text("")).into();
    };
    let s = ewe::theme::tokens().size;
    let cols = columns(layout.content_width());
    let gap = card::gap();
    let mut grid = Column::new().spacing(gap).width(Length::Fill);
    for chunk in cat.apps.chunks(cols) {
        let h = card::height()
            + if chunk.iter().any(|a| a.note.is_some()) {
                card::note_height()
            } else {
                0.0
            };
        let mut r = Row::new().spacing(gap).width(Length::Fill);
        for a in chunk {
            r = r.push(container(curated_card(app, a, h)).width(Length::FillPortion(1)));
        }
        for _ in chunk.len()..cols {
            r = r.push(ewe::iced::widget::space().width(Length::FillPortion(1)));
        }
        grid = grid.push(r);
    }
    ewe::iced::widget::scrollable(container(grid).padding(Padding {
        bottom: s.space_xs,
        ..Padding::ZERO
    }))
    .height(Length::Fill)
    .into()
}

/// A spinner in the empty state's disc, for "Searching…".
fn busy_empty<'a>(title: String, desc: Option<&'static str>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let disc = container(spinner().size(IconSize::Xl))
        .center(s.control_2xl)
        .class(ewe::theme::Container::Disc(Tone::Neutral));
    let mut col = Column::new()
        .spacing(s.space_s)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .push(container(disc).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }))
        .push(ewe::typography::styled(Type::H4, title).class(TextClass::Primary));
    if let Some(d) = desc {
        col = col.push(ewe::typography::body(d).class(TextClass::Secondary));
    }
    container(col)
        .padding(Padding::from([s.space_lg, s.space_md]))
        .width(Length::Fill)
        .into()
}

fn results<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let d = &app.discover;
    let st = &app.store;
    if d.uses_catalog() && st.catalog_loading {
        let cols = columns(layout.content_width());
        let gap = card::gap();
        let mut grid = Column::new().spacing(gap);
        let cards: Vec<usize> = (0..9).collect();
        for chunk in cards.chunks(cols) {
            let mut r = Row::new().spacing(gap);
            for _ in chunk {
                r = r.push(container(skeleton_card()).width(Length::FillPortion(1)));
            }
            for _ in chunk.len()..cols {
                r = r.push(ewe::iced::widget::space().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        return container(grid).height(Length::Fill).clip(true).into();
    }
    if d.source == Source::Eep && !st.eep_error.is_empty() {
        return empty_state("alert-circle", "Couldn’t read the eep app list")
            .description(st.eep_error.clone())
            .action(button("Try again").on_press(Message::Discover(M::RetryEep)))
            .into();
    }
    if d.uses_catalog() && !st.catalog_error.is_empty() {
        return empty_state("alert-circle", "Couldn’t load the catalog")
            .description(st.catalog_error.clone())
            .action(button("Try again").on_press(Message::Discover(M::RetryCatalog)))
            .into();
    }
    if d.hits.is_empty() {
        if d.pkg_searching {
            let title = if d.source == Source::Aur {
                "Searching the AUR…"
            } else if d.index_ready {
                "Searching…"
            } else {
                "Building the package index…"
            };
            let desc = (!d.index_ready && d.source != Source::Aur)
                .then_some("This happens only the first time.");
            return busy_empty(title.into(), desc);
        }
        if d.source == Source::Aur && d.query.trim().chars().count() < 2 {
            return empty_state("search", "Search the AUR")
                .description("Type at least two characters.")
                .into();
        }
        let title = format!("No apps match “{}”", d.query);
        if !d.category.is_empty() || !d.pkg_repo.is_empty() {
            let what = if d.category.is_empty() {
                &d.pkg_repo
            } else {
                &d.category
            };
            let every = if d.category.is_empty() {
                "repository"
            } else {
                "category"
            };
            return empty_state("search", title)
                .description(format!(
                    "Nothing in {what}. The app may sit in another one."
                ))
                .action(
                    button(format!("Search every {every}"))
                        .on_press(Message::Discover(M::ClearFilters)),
                )
                .into();
        }
        if d.source != Source::All {
            let only = if d.source == Source::Eep {
                "eep apps"
            } else {
                d.source.label()
            };
            return empty_state("search", title)
                .description(format!("Only {only} were searched."))
                .action(
                    button("Search everything").on_press(Message::Discover(M::Source(Source::All))),
                )
                .into();
        }
        let eep = if st.eep_on { "eep apps, " } else { "" };
        return empty_state("search", title)
            .description(format!(
                "Nothing among {eep}AppImages, the repositories or the AUR. Check the spelling, or try fewer words."
            ))
            .action(button("Clear the search").on_press(Message::Discover(M::Query(String::new()))))
            .into();
    }
    let s = ewe::theme::tokens().size;
    let height = card::height();
    let hits = &d.hits;
    virtual_grid(hits.len(), move |i| match d.item(st, hits[i]) {
        Some(item) => app_card(app, item, height),
        None => ewe::iced::widget::space().into(),
    })
    .cell(Size::new(card::column_min(), height))
    .gap(card::gap())
    .id(GRID)
    .height(Length::Fill)
    .into_padded(s.space_md)
}

/// The grid's widget id (scrolled to the top when the results change).
pub const GRID: &str = "discover-grid";

trait Padded<'a> {
    fn into_padded(self, bottom: f32) -> Element<'a, Message>;
}
impl<'a> Padded<'a> for ewe::widget::virtual_list::VirtualList<'a, Message> {
    fn into_padded(self, bottom: f32) -> Element<'a, Message> {
        container(self)
            .padding(Padding {
                bottom,
                ..Padding::ZERO
            })
            .height(Length::Fill)
            .into()
    }
}

pub fn view<'a>(app: &'a Komble, layout: &Layout) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = &app.discover;
    let loading = app.store.catalog_loading;
    let refresh = if loading {
        button("Refreshing…").loading(true)
    } else {
        button("Refresh")
            .icon("refresh-cw")
            .on_press(Message::Discover(M::Refresh))
    };
    let header = header_bar("Discover")
        .page()
        .subtitle(d.subtitle(&app.store))
        .action(refresh.variant(Variant::Secondary));
    let mut col = Column::new()
        .spacing(s.space_s)
        .push(header)
        .push(toolbar(app, layout));
    if d.show_popular() {
        col = col.push(popular(app));
    }
    if d.popular_category().is_some() {
        col = col.push(popular_grid(app, layout));
    } else {
        col = col.push(results(app, layout));
    }
    // `.page--fill`: the whole pane, 24px sides, no bottom padding (the grid
    // scrolls and keeps its own 16px)
    container(col.height(Length::Fill))
        .padding(Padding {
            top: 0.0,
            right: s.space_md + s.space_s,
            bottom: 0.0,
            left: s.space_md + s.space_s,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
