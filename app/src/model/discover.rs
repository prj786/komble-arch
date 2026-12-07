//! Discover's state and what it shows (Discover.svelte's reactive lines): the
//! query, the source, the category or repository, the curated chip, and the
//! results merged from eep, the AppImage catalog and the repositories.

use super::curated::{self, Category};
use super::format::{count, plural};
use super::item::Item;
use super::search::search;
use super::store::Store;

/// The source filter (the Segmented control).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    All,
    Eep,
    AppImage,
    /// "Repositories": browse pacman's packages.
    Pkg,
    Aur,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::All => "All",
            Source::Eep => "eep",
            Source::AppImage => "AppImages",
            Source::Pkg => "Repositories",
            Source::Aur => "AUR",
        }
    }
}

/// One result: where it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Eep(usize),
    AppImage(usize),
    Pkg(usize),
}

#[derive(Debug, Clone, Default)]
pub struct Discover {
    pub query: String,
    /// "" = every category.
    pub category: String,
    pub source: Source,
    /// "" = every repository.
    pub pkg_repo: String,
    pub sections: Vec<(String, usize)>,
    pub sections_loaded: bool,
    pub pkg_results: Vec<Item>,
    pub pkg_total: usize,
    pub pkg_searching: bool,
    pub index_ready: bool,
    /// The curated category chosen ("" = none).
    pub curated: String,
    /// The repository/AUR search in flight; older answers are dropped.
    pub seq: u64,
    /// The results, merged: eep, then AppImages, then packages.
    pub hits: Vec<Hit>,
    /// Every category of the catalog, sorted.
    pub categories: Vec<String>,
}

/// What a change asks for next: a package search after its pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Nothing,
    /// Search after `delay_ms` (0: now): `seq`, the query, the section, the limit; `aur` = the AUR RPC.
    Search {
        seq: u64,
        delay_ms: u64,
        query: String,
        section: String,
        limit: usize,
        aur: bool,
    },
}

impl Discover {
    /// The sources offered: eep only where `eep` is on PATH.
    pub fn sources(&self, store: &Store) -> Vec<Source> {
        let mut v = vec![Source::All];
        if store.eep_on {
            v.push(Source::Eep);
        }
        v.extend([Source::AppImage, Source::Pkg, Source::Aur]);
        v
    }

    /// The AppImage catalog's loading and error states belong to these two.
    pub fn uses_catalog(&self) -> bool {
        matches!(self.source, Source::All | Source::AppImage)
    }

    /// Curated "Popular" shows only in the default view with no query typed.
    pub fn show_popular(&self) -> bool {
        self.source == Source::All && self.query.trim().is_empty()
    }

    /// The chosen curated category, while Popular shows.
    pub fn popular_category(&self) -> Option<&'static Category> {
        if !self.show_popular() {
            return None;
        }
        curated::categories().iter().find(|c| c.id == self.curated)
    }

    /// Recompute what depends on the store or the filters: the categories and
    /// the merged results. (A pure pass over the lists — the 1600-app catalog
    /// scores in well under a millisecond.)
    pub fn refresh(&mut self, store: &Store) {
        if self.source == Source::Eep && !store.eep_on {
            self.source = Source::All;
        }
        let mut cats: Vec<String> = store
            .catalog
            .iter()
            .flat_map(|i| i.categories.iter().cloned())
            .collect();
        cats.sort();
        cats.dedup();
        self.categories = cats;
        let ai: Vec<usize> = if matches!(self.source, Source::Pkg | Source::Aur | Source::Eep) {
            Vec::new()
        } else {
            search(&store.catalog, &self.query, &self.category)
        };
        // eep apps have no categories: a category filter leaves them out
        let eep: Vec<usize> = if self.source == Source::Eep
            || (self.source == Source::All && self.category.is_empty())
        {
            search(&store.eep_apps, &self.query, "")
        } else {
            Vec::new()
        };
        let pkg: Vec<usize> = (0..self.pkg_results.len()).collect();
        self.hits = match self.source {
            Source::Eep => eep.into_iter().map(Hit::Eep).collect(),
            Source::AppImage => ai.into_iter().map(Hit::AppImage).collect(),
            Source::All if !self.category.is_empty() => ai.into_iter().map(Hit::AppImage).collect(),
            Source::Pkg | Source::Aur => pkg.into_iter().map(Hit::Pkg).collect(),
            Source::All => eep
                .into_iter()
                .map(Hit::Eep)
                .chain(ai.into_iter().map(Hit::AppImage))
                .chain(pkg.into_iter().map(Hit::Pkg))
                .collect(),
        };
    }

    /// The item behind a hit.
    pub fn item<'a>(&'a self, store: &'a Store, hit: Hit) -> Option<&'a Item> {
        match hit {
            Hit::Eep(i) => store.eep_apps.get(i),
            Hit::AppImage(i) => store.catalog.get(i),
            Hit::Pkg(i) => self.pkg_results.get(i),
        }
    }

    /// `schedulePkgQuery`: what the query, source, category or repository
    /// changing asks for. The AUR needs two characters and waits 300 ms; the
    /// repositories wait 250 ms (browsing with no query: at once).
    pub fn schedule(&mut self) -> Next {
        self.seq += 1;
        let q = self.query.trim().to_string();
        if self.source == Source::Aur {
            if q.chars().count() < 2 {
                self.pkg_results.clear();
                self.pkg_total = 0;
                self.pkg_searching = false;
                return Next::Nothing;
            }
            self.pkg_searching = true;
            return Next::Search {
                seq: self.seq,
                delay_ms: 300,
                query: q,
                section: String::new(),
                limit: 0,
                aur: true,
            };
        }
        let browsing = self.source == Source::Pkg;
        if matches!(self.source, Source::AppImage | Source::Eep)
            || (!browsing && (!self.category.is_empty() || q.chars().count() < 2))
        {
            self.pkg_results.clear();
            self.pkg_total = 0;
            self.pkg_searching = false;
            return Next::Nothing;
        }
        self.pkg_searching = true;
        Next::Search {
            seq: self.seq,
            delay_ms: if browsing && q.is_empty() { 0 } else { 250 },
            section: if browsing {
                self.pkg_repo.clone()
            } else {
                String::new()
            },
            limit: if browsing { 2000 } else { 400 },
            query: q,
            aur: false,
        }
    }

    /// A package search answered (only the newest lands, and only while its
    /// query is still the one typed).
    pub fn packages(&mut self, seq: u64, query: &str, result: Result<(usize, Vec<Item>), String>) {
        if seq != self.seq {
            return;
        }
        if self.source != Source::Aur {
            self.index_ready = true;
        }
        match result {
            Ok((total, items)) if query == self.query.trim() => {
                self.pkg_total = total;
                self.pkg_results = items;
            }
            Ok(_) => {}
            Err(_) => {
                self.pkg_results.clear();
                self.pkg_total = 0;
            }
        }
        self.pkg_searching = false;
    }

    /// The search box's placeholder.
    pub fn placeholder(&self, store: &Store) -> &'static str {
        match self.source {
            Source::Pkg => "Search the Arch repositories",
            Source::Aur => "Search the AUR",
            Source::Eep => "Search eep apps",
            _ if store.eep_on => "Search eep apps, AppImages and Arch packages",
            _ => "Search AppImages and Arch packages",
        }
    }

    /// The page's one-line description.
    pub fn subtitle(&self, store: &Store) -> String {
        let q2 = self.query.trim();
        let n = self.hits.len();
        match self.source {
            Source::Pkg => {
                if self.pkg_searching && !self.index_ready {
                    "Building the package index…".into()
                } else if self.pkg_searching {
                    "Searching…".into()
                } else {
                    let more = if self.pkg_results.len() < self.pkg_total {
                        format!(" · showing the first {}", count(self.pkg_results.len()))
                    } else {
                        String::new()
                    };
                    format!("{} packages{more}", count(self.pkg_total))
                }
            }
            Source::Aur => {
                if self.pkg_searching {
                    "Searching the AUR…".into()
                } else if q2.chars().count() >= 2 {
                    format!(
                        "{} AUR package{}",
                        count(self.pkg_total),
                        plural(self.pkg_total)
                    )
                } else {
                    "User-submitted packages, built from source after you review them".into()
                }
            }
            Source::Eep => {
                if !store.eep_error.is_empty() {
                    "Couldn’t read the eep app list".into()
                } else if !q2.is_empty() {
                    format!("{} result{}", count(n), plural(n))
                } else {
                    format!(
                        "{} apps from eep, ready-built, installed to Applications",
                        count(store.eep_apps.len())
                    )
                }
            }
            _ => {
                if store.catalog_loading {
                    "Loading the catalog…".into()
                } else if !q2.is_empty() {
                    let more = if self.pkg_searching {
                        " · searching the repositories…"
                    } else {
                        ""
                    };
                    format!("{} result{}{more}", count(n), plural(n))
                } else {
                    let eep = if store.eep_apps.is_empty() {
                        String::new()
                    } else {
                        format!("{} eep apps, ", count(store.eep_apps.len()))
                    };
                    format!(
                        "{eep}{} AppImages from the AM catalog, plus the Arch repositories and the AUR",
                        count(store.catalog.len())
                    )
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::demo;

    fn store() -> Store {
        let mut s = Store::new();
        s.catalog = demo::catalog();
        s.catalog_loading = false;
        s.eep_on = true;
        s.eep_apps = demo::eep_available(&demo::Demo::default())["apps"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Item::from_eep)
            .collect();
        s
    }

    #[test]
    fn the_default_view_is_eep_then_appimages() {
        let s = store();
        let mut d = Discover::default();
        d.refresh(&s);
        assert_eq!(d.hits.len(), 8 + 9);
        assert!(matches!(d.hits[0], Hit::Eep(0)));
        assert!(matches!(d.hits[8], Hit::AppImage(0)));
        assert_eq!(
            d.subtitle(&s),
            "8 eep apps, 9 AppImages from the AM catalog, plus the Arch repositories and the AUR"
        );
        assert!(d.show_popular());
    }

    #[test]
    fn a_category_leaves_eep_out_and_a_query_hides_popular() {
        let s = store();
        let mut d = Discover {
            category: "Video".into(),
            ..Discover::default()
        };
        d.refresh(&s);
        assert_eq!(d.hits.len(), 3);
        d.category.clear();
        d.query = "editor".into();
        d.refresh(&s);
        assert!(!d.show_popular());
        assert!(
            d.hits.iter().any(|h| matches!(h, Hit::AppImage(0))),
            "Zed is a code editor"
        );
    }

    #[test]
    fn package_searches_wait_and_only_the_newest_lands() {
        let mut d = Discover {
            query: "g".into(),
            ..Discover::default()
        };
        assert_eq!(
            d.schedule(),
            Next::Nothing,
            "one character searches no repository"
        );
        d.query = "gimp".into();
        let Next::Search {
            seq,
            delay_ms,
            limit,
            aur,
            ..
        } = d.schedule()
        else {
            panic!("a search")
        };
        assert_eq!((delay_ms, limit, aur), (250, 400, false));
        d.query = "gimp ".into();
        let Next::Search { seq: newer, .. } = d.schedule() else {
            panic!("a search")
        };
        d.packages(seq, "gimp", Ok(demo::browse("gimp")));
        assert!(d.pkg_results.is_empty(), "an old answer is dropped");
        d.packages(newer, "gimp", Ok(demo::browse("gimp")));
        assert_eq!(d.pkg_results.len(), 3);
        d.source = Source::Pkg;
        d.query.clear();
        let Next::Search {
            delay_ms, limit, ..
        } = d.schedule()
        else {
            panic!("browsing")
        };
        assert_eq!((delay_ms, limit), (0, 2000));
    }
}
