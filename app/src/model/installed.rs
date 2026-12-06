//! Installed (Installed.svelte, InstalledLists.svelte, AppTile.svelte): every
//! app on this computer as a card in Applications (`eep list --all`, eep.rs
//! `eep_apps`), shown the way ewe Files shows that folder; what Komble
//! installed with no card (libraries, command-line tools) as a compact list
//! under the grid; and, without eep's answer, the four lists Komble kept
//! before every app became a card.
//!
//! Taking an app away keeps Komble's own ways: eep's own apps through eep; an
//! AppImage Komble installed by Komble; a package with pacman, except ewe's own
//! (it comes with ewe: nothing to remove); anything else eep only found is
//! hidden, not uninstalled (`eep remove sys-…`). The removals are the ops
//! slice's (`crate::ops_shim`, the lead's `crate::ops` after the merge).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use ewe::iced::Task;
use ewe::widget::toast;
use komble_core::{appimage, eep, first_party, needs, pacman};
use serde_json::{Value, json};

use crate::app::{Komble, Message};
use crate::model::Page;
use crate::model::demo::Demo;
use crate::ops_shim as ops;
use crate::services::backend::{Backend, Need};

// ---------------------------------------------------------------------------
// What the back end says
// ---------------------------------------------------------------------------

/// The page's scroll area (scenes scroll it).
pub const PAGE_ID: &str = "installed-page";

/// An app in Applications (eep.rs `EepCard`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub id: String,
    pub name: String,
    /// gui | cli | tool
    pub kind: String,
    pub version: String,
    /// nix | arch | appimage (eep's own) | system (found on the computer)
    pub source: String,
    /// a found app's origin: pacman | appimage | steam | flatpak | local | …
    pub from: String,
    pub package: String,
    /// the launcher entry (`komble-obsidian.desktop`)
    pub entry: String,
    /// eep has fetched it (an app that just arrived is still coming)
    pub present: bool,
    /// a data: URL (or, in the demo, a file); "" = none
    pub icon: String,
    /// a package the `ewe` package depends on
    pub with_ewe: bool,
    /// a foreign package (`pacman -Qm`)
    pub aur: bool,
}

impl Card {
    fn of(c: eep::EepCard) -> Card {
        Card {
            id: c.id,
            name: c.name,
            kind: c.kind,
            version: c.version,
            source: c.source,
            from: c.from,
            package: c.package,
            entry: c.entry,
            present: c.present,
            icon: c.icon,
            with_ewe: c.with_ewe,
            aur: c.aur,
        }
    }
}

/// An AppImage Komble installed (registry.json).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AppImage {
    pub id: String,
    pub name: String,
    pub version: String,
    pub path: String,
    /// seconds since the epoch
    pub installed_at: u64,
    pub icon_url: String,
}

/// A package Komble installed (packages.json).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tracked {
    pub package: String,
    pub version: String,
    pub description: String,
    /// repo | aur | …
    pub source: String,
    pub installed_at: u64,
}

/// One of the desktop's own apps pacman has (`first_party_installed`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FirstParty {
    pub pkg: String,
    pub summary: String,
    pub version: String,
}

/// An installed eep app (`eep list`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EepApp {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub version: String,
}

/// `eepCards`: not read yet (`undefined`), eep could not answer (`null`: the
/// page keeps its lists), or the cards (`[]` without eep).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Cards {
    #[default]
    Unread,
    Failed,
    List(Vec<Card>),
}

/// Everything the page reads, in one answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lists {
    pub cards: Cards,
    pub appimages: Vec<AppImage>,
    pub tracked: Vec<Tracked>,
    pub first_party: Vec<FirstParty>,
    pub eep: Vec<EepApp>,
}

// ---------------------------------------------------------------------------
// The page's state
// ---------------------------------------------------------------------------

/// How a tile's app goes away (AppTile's `removal` + `remove`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakeAway {
    /// eep's own app: `eep remove`.
    Eep { id: String, name: String },
    /// An AppImage Komble installed.
    AppImage { id: String, name: String },
    /// A package (pacman, or the AUR's): `pacman -R` through the helper.
    Package { pkg: String, name: String },
    /// Found elsewhere: `eep remove sys-…` takes its card away, nothing is
    /// uninstalled.
    Hide { id: String, name: String },
}

impl TakeAway {
    /// The menu's word: "Remove" or "Hide".
    pub fn word(&self) -> &'static str {
        match self {
            TakeAway::Hide { .. } => "Hide",
            _ => "Remove",
        }
    }
}

/// One tile: what it shows and how it goes away (Installed.svelte `describe`).
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    /// The card's id.
    pub key: String,
    pub name: String,
    pub icon: String,
    /// The quiet line under the name.
    pub line: String,
    /// The line in the accent text colour (an update waits).
    pub lit: bool,
    /// What is happening to it ("Removing…"): a spinner and this instead.
    pub busy: String,
    /// Removing or hiding: no opening, no menu.
    pub locked: bool,
    /// None: it comes with ewe, nothing to take away.
    pub take_away: Option<TakeAway>,
    /// What needs.rs knows it by (an AppImage id, a package Komble installed).
    pub needs: Option<String>,
    /// A command-line tool: nothing to start from here.
    pub cli: bool,
    pub tip: String,
    /// What a search matches: the name, the package, the line.
    pub package: String,
}

/// The tile menu the app holds (`menu_at`): which tile, where, armed.
#[derive(Debug, Clone, PartialEq)]
pub struct TileMenu {
    pub key: String,
    /// Opened by the ⋯ button (under it), not by a right click (at the pointer).
    pub from_more: bool,
    /// Remove (or Hide) was pressed once: the second press does it.
    pub armed: bool,
}

#[derive(Debug, Default)]
pub struct Installed {
    pub lists: Lists,
    /// The search box.
    pub query: String,
    /// Only the newest read lands.
    pub seq: u64,
    /// What the lists were read for (the store's sets): read again when they move.
    pub seen: Option<u64>,
    /// AppImages being removed (Installed.svelte `removingAi`).
    pub removing: HashSet<String>,
    /// The tile being started ("Opening…").
    pub opening: Option<String>,
    pub menu: Option<TileMenu>,
    /// The menu item just armed: the close that follows its press keeps the menu.
    pub keep_menu: bool,
    /// The pointer is over this tile (its ⋯ shows, the initial's tile steps).
    pub hovered: Option<String>,
    /// A list row's Remove pressed once (`pkg:x`, `ai:x`, `eep:x`).
    pub confirming: Option<String>,
    /// Arming and confirming time out after 4 s; only the newest timer counts.
    pub timer: u64,
    /// What each installed app still needs (needs.rs), by its key.
    pub needs: HashMap<String, Vec<Need>>,
    /// The need being fixed (its id).
    pub fixing: Option<String>,
    /// The blocks of a long list that are near the view (built; the rest
    /// are spaces as tall as their rows: `view::installed::windowed`).
    pub blocks: std::collections::HashSet<usize>,
}

/// What Installed does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Read everything again (the page opened, something was installed).
    Load,
    Loaded(u64, Box<Lists>),
    Needs(HashMap<String, Vec<Need>>),
    Query(String),
    /// A tile's click: start the app.
    Open(String),
    /// `eep run` answered (`Err`: eep's words).
    Started(String, Result<(), String>),
    /// The pointer came over a tile (`true`) or left it: a leave clears only
    /// its own tile (the next tile's enter may come first).
    Hover(String, bool),
    /// The tile menu: a right click (`false`) or the ⋯ button (`true`).
    Menu(String, bool),
    MenuClosed,
    /// The menu's Remove / Hide: the first press arms it, the second does it.
    MenuTakeAway(String),
    /// A list row's Remove (`ai:` / `pkg:` / `eep:` + id): two presses.
    Confirm(String),
    /// The 4 s are over (timer `n`).
    Disarm(u64),
    /// An AppImage's removal ended.
    Removed(String),
    /// A need's one-click fix: (need id, app name).
    Fix(String, String),
    Fixed,
    /// A block of a long list came near the view (`true`) or left it.
    Block(usize, bool),
}

/// `formatDate(secs)`: "Sep 15, 2025" (en-US, short month), "" for none. The
/// page read the date in the local zone; this reads it in UTC (no zone
/// database here): a day apart only around midnight.
pub fn format_date(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    // days since 1970-01-01 → the civil date (Howard Hinnant's algorithm)
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {day}, {year}", MONTHS[(month - 1) as usize])
}

/// A command-line tool's toast.
pub fn cli_words(name: &str) -> String {
    format!("**{name}** is a command-line tool: type its name in a terminal.")
}

/// `komble-<id>.desktop` → the AppImage id Komble gave it.
fn komble_appimage(entry: &str) -> Option<&str> {
    entry
        .strip_prefix("komble-")?
        .strip_suffix(".desktop")
        .filter(|s| !s.is_empty())
}

/// Where a found app came from, in words.
fn from_words(from: &str) -> String {
    match from {
        "appimage" => "AppImage".into(),
        "steam" => "Steam".into(),
        "flatpak" => "Flatpak".into(),
        "toolbox" => "JetBrains Toolbox".into(),
        "local" => "Added by you".into(),
        "system" => "System".into(),
        "" => String::new(),
        other => {
            let mut c = other.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        }
    }
}

/// eep is at work on it.
fn eep_doing(verb: &str) -> &'static str {
    match verb {
        "install" => "Installing…",
        "update" => "Updating…",
        "remove" => "Removing…",
        "hide" => "Hiding…",
        _ => "Working…",
    }
}

/// `[name version] · package` (the tile's hint).
fn tip(c: &Card) -> String {
    let head = [c.name.as_str(), c.version.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let pkg = if !c.package.is_empty() && c.package != c.name {
        c.package.as_str()
    } else {
        ""
    };
    [head.as_str(), pkg]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `localeCompare(b, undefined, { numeric: true, sensitivity: "base" })`: case
/// and accents aside, numbers by their value ("Dota 2" before "Dota 10").
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for ch in s.chars() {
            let digit = ch.is_ascii_digit();
            match out.last_mut() {
                Some((d, buf)) if *d == digit => buf.push(ch),
                _ => out.push((digit, ch.to_string())),
            }
        }
        out
    }
    let (x, y) = (chunks(a), chunks(b));
    for ((dx, cx), (dy, cy)) in x.iter().zip(y.iter()) {
        let o = if *dx && *dy {
            let (tx, ty) = (cx.trim_start_matches('0'), cy.trim_start_matches('0'));
            tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
        } else {
            cx.to_lowercase().cmp(&cy.to_lowercase())
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len())
}

impl Installed {
    /// The grid shows (eep answered with cards, or eep is here).
    pub fn grid(&self, eep_on: bool) -> bool {
        matches!(&self.lists.cards, Cards::List(c) if eep_on || !c.is_empty())
    }

    /// Every tile, sorted by name (Installed.svelte `tiles`).
    pub fn tiles(&self, app: &Komble) -> Vec<Tile> {
        let Cards::List(cards) = &self.lists.cards else {
            return Vec::new();
        };
        if !self.grid(app.store.eep_on) {
            return Vec::new();
        }
        let ewe: HashSet<&str> = self
            .lists
            .first_party
            .iter()
            .map(|f| f.pkg.as_str())
            .collect();
        let tracked: HashMap<&str, &Tracked> = self
            .lists
            .tracked
            .iter()
            .map(|d| (d.package.as_str(), d))
            .collect();
        let komble: HashSet<&str> = self.lists.appimages.iter().map(|e| e.id.as_str()).collect();
        let mut tiles: Vec<Tile> = cards
            .iter()
            .map(|c| self.describe(app, c, &ewe, &tracked, &komble))
            .collect();
        tiles.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        tiles
    }

    fn describe(
        &self,
        app: &Komble,
        c: &Card,
        ewe: &HashSet<&str>,
        tracked: &HashMap<&str, &Tracked>,
        komble: &HashSet<&str>,
    ) -> Tile {
        let st = &app.store;
        let cli = c.kind == "cli" || c.kind == "tool";
        let key = format!("eep:{}", c.id);
        // the card's own icon, else the eep app's
        let icon = if c.icon.is_empty() {
            st.eep_apps
                .iter()
                .find(|x| x.id == key)
                .map(|x| x.icon.clone())
                .unwrap_or_default()
        } else {
            c.icon.clone()
        };
        let mut t = Tile {
            key: c.id.clone(),
            name: c.name.clone(),
            icon,
            line: String::new(),
            lit: false,
            busy: String::new(),
            locked: false,
            take_away: None,
            needs: None,
            cli,
            tip: tip(c),
            package: c.package.clone(),
        };
        if c.source != "system" {
            // eep's own app
            let known = st.eep_apps.iter().find(|x| x.id == key);
            let doing = st.eep_busy.get(&key);
            let update = known.is_some_and(|k| k.update);
            t.line = if update {
                "Update available".into()
            } else if cli {
                "Command line".into()
            } else if !c.present {
                "Waiting…".into()
            } else {
                match c.source.as_str() {
                    "appimage" => "AppImage",
                    "arch" => "Repository",
                    _ => "eep",
                }
                .into()
            };
            t.lit = update;
            t.busy = doing.map(|d| eep_doing(d).to_string()).unwrap_or_default();
            t.locked = doing.is_some_and(|d| d == "remove");
            t.take_away = Some(TakeAway::Eep {
                id: c.id.clone(),
                name: c.name.clone(),
            });
            return t;
        }
        if c.from == "appimage"
            && let Some(ai) = komble_appimage(&c.entry).filter(|ai| komble.contains(ai))
        {
            // an AppImage Komble installed: Komble removes it
            let update = app.updates.appimages().iter().any(|u| u.id == ai);
            let removing = self.removing.contains(ai);
            t.line = if update {
                "Update available"
            } else {
                "AppImage"
            }
            .into();
            t.lit = update;
            t.busy = if removing {
                "Removing…".into()
            } else if st.progress.contains_key(ai) {
                "Updating…".into()
            } else {
                String::new()
            };
            t.locked = removing;
            t.take_away = Some(TakeAway::AppImage {
                id: ai.to_string(),
                name: c.name.clone(),
            });
            t.needs = Some(ai.to_string());
            return t;
        }
        if c.from == "pacman" && !c.package.is_empty() {
            if c.with_ewe || ewe.contains(c.package.as_str()) {
                t.line = "Comes with ewe".into();
                return t;
            }
            let aur = c.aur
                || tracked
                    .get(c.package.as_str())
                    .is_some_and(|d| d.source == "aur");
            let removing = st.busy_pkgs.contains(&c.package);
            t.line = if aur { "AUR" } else { "Repository" }.into();
            t.busy = if removing {
                "Removing…".into()
            } else {
                String::new()
            };
            t.locked = removing;
            t.take_away = Some(TakeAway::Package {
                pkg: c.package.clone(),
                name: c.name.clone(),
            });
            // what Komble installed (the others are pacman's own business)
            t.needs = tracked
                .contains_key(c.package.as_str())
                .then(|| c.package.clone());
            return t;
        }
        // found elsewhere (Steam, an entry of the person's own…): eep only hides it
        let doing = st.eep_busy.get(&key);
        t.line = from_words(&c.from);
        t.busy = doing.map(|d| eep_doing(d).to_string()).unwrap_or_default();
        t.locked = doing.is_some();
        t.take_away = Some(TakeAway::Hide {
            id: c.id.clone(),
            name: c.name.clone(),
        });
        t
    }

    /// The search, as the page matched it (`has`).
    pub fn matches(&self, parts: &[&str]) -> bool {
        let q = self.query.trim().to_lowercase();
        q.is_empty()
            || parts
                .iter()
                .any(|p| !p.is_empty() && p.to_lowercase().contains(&q))
    }

    /// The tiles the search leaves.
    pub fn shown<'a>(&self, tiles: &'a [Tile]) -> Vec<&'a Tile> {
        tiles
            .iter()
            .filter(|t| self.matches(&[&t.name, &t.package, &t.line]))
            .collect()
    }

    /// What Komble installed that has no card: libraries, command-line tools.
    pub fn others(&self) -> Vec<&Tracked> {
        let carded: HashSet<&str> = match &self.lists.cards {
            Cards::List(c) => c
                .iter()
                .map(|c| c.package.as_str())
                .filter(|p| !p.is_empty())
                .collect(),
            _ => HashSet::new(),
        };
        self.lists
            .tracked
            .iter()
            .filter(|d| !carded.contains(d.package.as_str()))
            .collect()
    }

    /// One alert per app that still needs something (two cards can share a
    /// package): (key, name), in the tiles' order.
    pub fn needing(&self, tiles: &[Tile]) -> Vec<(String, String)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for t in tiles {
            if let Some(k) = &t.needs
                && seen.insert(k.clone())
            {
                out.push((k.clone(), t.name.clone()));
            }
        }
        out
    }

    /// Nothing at all to list (InstalledLists' one empty state).
    pub fn nothing(&self) -> bool {
        let l = &self.lists;
        l.first_party.is_empty()
            && l.appimages.is_empty()
            && l.tracked.is_empty()
            && l.eep.is_empty()
    }

    /// Every key needs.rs is asked about: the tiles' and the lists' rows.
    fn need_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.lists.appimages.iter().map(|a| a.id.clone()).collect();
        keys.extend(self.lists.tracked.iter().map(|d| d.package.clone()));
        keys
    }
}

/// The fingerprint of what the store says is installed: the lists are read
/// again when it moves (Installed.svelte's `$: $eepInstalled, $installed,
/// $trackedPkgs, refreshCards()`).
pub fn fingerprint(app: &Komble) -> u64 {
    use std::hash::{Hash, Hasher};
    let st = &app.store;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut v: Vec<&String> = st.tracked.iter().collect();
    v.sort();
    v.hash(&mut h);
    let mut v: Vec<&String> = st.appimages.iter().collect();
    v.sort();
    v.hash(&mut h);
    for a in &st.eep_apps {
        (&a.id, &a.installed_version).hash(&mut h);
    }
    h.finish()
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn appimages_of(list: &[Value]) -> Vec<AppImage> {
    list.iter()
        .map(|v| AppImage {
            id: s(v, "id"),
            name: s(v, "name"),
            version: s(v, "version"),
            path: s(v, "path"),
            installed_at: v.get("installedAt").and_then(Value::as_u64).unwrap_or(0),
            icon_url: s(v, "iconUrl"),
        })
        .filter(|a| !a.id.is_empty())
        .collect()
}

fn tracked_of(list: &[Value]) -> Vec<Tracked> {
    list.iter()
        .map(|v| Tracked {
            package: s(v, "package"),
            version: s(v, "version"),
            description: s(v, "description"),
            source: s(v, "source"),
            installed_at: v.get("installedAt").and_then(Value::as_u64).unwrap_or(0),
        })
        .filter(|d| !d.package.is_empty())
        .collect()
}

fn first_party_of(list: &[Value]) -> Vec<FirstParty> {
    list.iter()
        .map(|v| FirstParty {
            pkg: s(v, "pkg"),
            summary: s(v, "summary"),
            version: s(v, "version"),
        })
        .collect()
}

/// Read the cards, the registries, ewe's own apps and eep's list at once.
pub fn read(backend: &Backend) -> Task<Lists> {
    match backend {
        Backend::Real(ctx) => {
            let ctx = ctx.clone();
            Task::future(async move {
                let (cards, ais, tracked, fp, eep) = tokio::join!(
                    eep::eep_apps(),
                    appimage::list_appimages(ctx.clone()),
                    pacman::list_tracked_packages(ctx.clone()),
                    first_party::first_party_installed(),
                    eep::eep_list(),
                );
                Lists {
                    cards: match cards {
                        Ok(c) => Cards::List(c.into_iter().map(Card::of).collect()),
                        Err(_) => Cards::Failed,
                    },
                    appimages: appimages_of(&ais.unwrap_or_default()),
                    tracked: tracked_of(&tracked.unwrap_or_default()),
                    first_party: first_party_of(&fp.unwrap_or_default()),
                    eep: eep
                        .unwrap_or_default()
                        .into_iter()
                        .map(|e| EepApp {
                            id: e.id,
                            name: e.name,
                            kind: e.kind,
                            version: e.version,
                        })
                        .collect(),
                }
            })
        }
        Backend::Demo(d) => Task::done(demo_lists(d)),
    }
}

/// What needs.rs says for each key (a sync read, on a worker).
fn read_needs(backend: &Backend, keys: Vec<String>) -> Task<HashMap<String, Vec<Need>>> {
    match backend {
        Backend::Real(_) => ewe::desktop::blocking(move || {
            keys.into_iter()
                .map(|k| {
                    let v = needs::app_needs(k.clone());
                    (k, needs_of(&v))
                })
                .collect()
        }),
        Backend::Demo(d) => Task::done(demo_needs(d, &keys)),
    }
}

fn needs_of(v: &Value) -> Vec<Need> {
    v.get("needs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|n| !n.get("ok").and_then(Value::as_bool).unwrap_or(false))
                .map(|n| Need {
                    id: s(n, "id"),
                    title: s(n, "title"),
                    detail: s(n, "detail"),
                    action: s(n, "action"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `eep run <id>`: Ok once it started.
fn start(backend: &Backend, id: String) -> Task<Result<(), String>> {
    match backend {
        Backend::Real(_) => Task::future(eep::eep_start(id)),
        Backend::Demo(d) => {
            let fail = d.fail_start;
            Task::future(async move {
                tokio::time::sleep(Duration::from_millis(500)).await; // ewe-lint: allow
                if fail {
                    Err(format!("{id} is not installed (no card in /Applications)"))
                } else {
                    Ok(())
                }
            })
        }
    }
}

// ---------------------------------------------------------------------------
// update
// ---------------------------------------------------------------------------

fn wrap(m: Msg) -> Message {
    Message::Installed(m)
}

/// The page opened, or a read is due: everything again (eep's apps too, so an
/// app installed in a terminal shows up).
pub fn load(app: &mut Komble) -> Task<Message> {
    app.installed.seq += 1;
    app.installed.seen = Some(fingerprint(app));
    let seq = app.installed.seq;
    read(&app.backend).map(move |l| wrap(Msg::Loaded(seq, Box::new(l))))
}

/// The page opened (Installed.svelte `onMount`): eep's apps again too (an
/// app installed outside Komble shows up), and everything the page lists.
pub fn open(app: &mut Komble) -> Task<Message> {
    let eep = app.backend.eep(false).map(|r| Message::Reply(Box::new(r)));
    Task::batch([load(app), eep])
}

/// After the back end answered something (app.rs's `Reply` arm): when what
/// the store says is installed moved, the lists follow — while the page
/// shows, or the Updates page reads them (an AppImage's version).
pub fn follow(app: &mut Komble) -> Task<Message> {
    if !matches!(app.page, Page::Installed | Page::Updates) || app.installed.seen.is_none() {
        return Task::none();
    }
    if app.installed.seen == Some(fingerprint(app)) {
        return Task::none();
    }
    load(app)
}

fn arm_timer(app: &mut Komble) -> Task<Message> {
    app.installed.timer += 1;
    let n = app.installed.timer;
    Task::future(async move {
        tokio::time::sleep(Duration::from_secs(4)).await;
        wrap(Msg::Disarm(n))
    })
}

/// Take an app away through the ops slice (removing an AppImage keeps its
/// tile "Removing…" until the operation ends).
fn take_away(app: &mut Komble, what: TakeAway) -> Task<Message> {
    match what {
        TakeAway::Eep { id, name } => ops::eep(app, ops::EepVerb::Remove, vec![(id, name)], None),
        TakeAway::Hide { id, name } => ops::eep(app, ops::EepVerb::Hide, vec![(id, name)], None),
        TakeAway::Package { pkg, name } => ops::remove_package(app, pkg, name, None),
        TakeAway::AppImage { id, name } => {
            app.installed.removing.insert(id.clone());
            ops::remove_appimage(app, id.clone(), name, Some(wrap(Msg::Removed(id))))
        }
    }
}

pub fn update(app: &mut Komble, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => load(app),
        Msg::Loaded(seq, lists) => {
            if seq != app.installed.seq {
                return Task::none();
            }
            // the store's own sets follow what was read (one truth)
            app.store.appimages = lists.appimages.iter().map(|a| a.id.clone()).collect();
            app.store.tracked = lists.tracked.iter().map(|d| d.package.clone()).collect();
            app.installed.lists = *lists;
            app.installed.seen = Some(fingerprint(app));
            let keys = app.installed.need_keys();
            read_needs(&app.backend, keys).map(|n| wrap(Msg::Needs(n)))
        }
        Msg::Needs(n) => {
            app.installed.needs = n;
            Task::none()
        }
        Msg::Query(q) => {
            app.installed.query = q;
            Task::none()
        }
        Msg::Open(key) => {
            let i = &app.installed;
            // AppTile's `starting`: a tile already starting waits
            if i.opening.as_deref() == Some(key.as_str()) {
                return Task::none();
            }
            let tiles = i.tiles(app);
            let Some(t) = tiles.iter().find(|t| t.key == key) else {
                return Task::none();
            };
            if t.locked {
                return Task::none();
            }
            if t.cli {
                app.toasts.push(toast(cli_words(&t.name)));
                return Task::none();
            }
            app.installed.opening = Some(key.clone());
            start(&app.backend, key.clone()).map(move |r| wrap(Msg::Started(key.clone(), r)))
        }
        Msg::Started(key, r) => {
            if app.installed.opening.as_deref() == Some(&key) {
                app.installed.opening = None;
            }
            if let Err(e) = r {
                app.toasts.push(toast(e).danger());
            }
            Task::none()
        }
        Msg::Hover(key, over) => {
            let h = &mut app.installed.hovered;
            if over {
                *h = Some(key);
            } else if h.as_deref() == Some(key.as_str()) {
                *h = None;
            }
            Task::none()
        }
        Msg::Menu(key, from_more) => {
            app.installed.menu = Some(TileMenu {
                key,
                from_more,
                armed: false,
            });
            app.installed.keep_menu = false;
            Task::none()
        }
        Msg::MenuClosed => {
            if std::mem::take(&mut app.installed.keep_menu) {
                return Task::none();
            }
            app.installed.menu = None;
            Task::none()
        }
        Msg::MenuTakeAway(key) => {
            let armed = app
                .installed
                .menu
                .as_ref()
                .is_some_and(|m| m.key == key && m.armed);
            if !armed {
                // the menu stays open on the armed item: the second press does it
                if let Some(m) = app.installed.menu.as_mut() {
                    m.armed = true;
                }
                app.installed.keep_menu = true;
                return arm_timer(app);
            }
            app.installed.menu = None;
            let tiles = app.installed.tiles(app);
            match tiles
                .into_iter()
                .find(|t| t.key == key)
                .and_then(|t| t.take_away)
            {
                Some(what) => take_away(app, what),
                None => Task::none(),
            }
        }
        Msg::Confirm(key) => {
            if app.installed.confirming.as_deref() != Some(&key) {
                app.installed.confirming = Some(key);
                return arm_timer(app);
            }
            app.installed.confirming = None;
            let l = &app.installed.lists;
            let what = if let Some(id) = key.strip_prefix("ai:") {
                l.appimages
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| TakeAway::AppImage {
                        id: a.id.clone(),
                        name: a.name.clone(),
                    })
            } else if let Some(pkg) = key.strip_prefix("pkg:") {
                Some(TakeAway::Package {
                    pkg: pkg.to_string(),
                    name: pkg.to_string(),
                })
            } else if let Some(id) = key.strip_prefix("eep:") {
                l.eep.iter().find(|a| a.id == id).map(|a| TakeAway::Eep {
                    id: a.id.clone(),
                    name: a.name.clone(),
                })
            } else {
                None
            };
            what.map(|w| take_away(app, w)).unwrap_or_else(Task::none)
        }
        Msg::Disarm(n) => {
            if n == app.installed.timer {
                app.installed.confirming = None;
                if let Some(m) = app.installed.menu.as_mut() {
                    m.armed = false;
                }
            }
            Task::none()
        }
        Msg::Removed(id) => {
            app.installed.removing.remove(&id);
            load(app)
        }
        Msg::Fix(need, name) => {
            if app.installed.fixing.is_some() {
                return Task::none();
            }
            app.installed.fixing = Some(need.clone());
            // what needs.rs knows the app by (read again after)
            let key = app
                .installed
                .needs
                .iter()
                .find(|(_, list)| list.iter().any(|n| n.id == need))
                .map(|(k, _)| k.clone())
                .unwrap_or_default();
            ops::fix_need(app, need, name, key, Some(wrap(Msg::Fixed)))
        }
        Msg::Block(b, near) => {
            let blocks = &mut app.installed.blocks;
            if near {
                blocks.insert(b);
            } else {
                blocks.remove(&b);
            }
            Task::none()
        }
        Msg::Fixed => {
            app.installed.fixing = None;
            let keys = app.installed.need_keys();
            read_needs(&app.backend, keys).map(|n| wrap(Msg::Needs(n)))
        }
    }
}

/// A `--shot` scene's clicks, once the lists are in: `toast-error` starts the
/// first tile (the mock's eep fails), `installed-menu[-armed]` opens Obsidian's
/// ⋯ menu (and presses Remove once), `installed-busy` shows each kind of
/// work in flight (what the ops slice's busy sets will say).
pub fn scene(app: &mut Komble, scene: &str) -> Task<Message> {
    let tiles = app.installed.tiles(app);
    match scene {
        "toast-error" => match tiles.iter().find(|t| !t.locked) {
            Some(t) => update(app, Msg::Open(t.key.clone())),
            None => Task::none(),
        },
        "installed-many" => {
            // 300 more found apps: the grid is built only near the view;
            // scrolled to the end, the last blocks must be there
            if let Cards::List(cards) = &mut app.installed.lists.cards {
                for n in 0..300 {
                    cards.push(Card {
                        id: format!("sys-many-{n}"),
                        name: format!("Zz app {n}"),
                        kind: "gui".into(),
                        source: "system".into(),
                        from: "local".into(),
                        present: true,
                        ..Card::default()
                    });
                }
            }
            ewe::iced::widget::operation::snap_to_end(PAGE_ID)
        }
        "installed-busy" => {
            app.installed.removing.insert("obsidian".into());
            app.store.busy_pkgs.insert("slack-desktop-wayland".into());
            app.store.busy_pkgs.insert("yt-dlp".into());
            app.store
                .eep_busy
                .insert("eep:firefox".into(), "update".into());
            app.store
                .eep_busy
                .insert("eep:sys-word".into(), "hide".into());
            app.installed.opening = Some("sys-steam".into());
            Task::none()
        }
        _ => {
            let Some(t) = tiles.iter().find(|t| t.name == "Obsidian") else {
                return Task::none();
            };
            let key = t.key.clone();
            let _ = update(app, Msg::Menu(key.clone(), true));
            if scene.ends_with("-armed") {
                let t = update(app, Msg::MenuTakeAway(key));
                let _ = update(app, Msg::MenuClosed);
                return t;
            }
            Task::none()
        }
    }
}

// ---------------------------------------------------------------------------
// The demo (dev-mock.html's answers)
// ---------------------------------------------------------------------------

/// What the mock's Applications holds (`mockCards`), its registries and
/// ewe's own apps, for `d`'s state.
pub fn demo_lists(d: &Demo) -> Lists {
    let appimages: Vec<AppImage> = if d.empty {
        Vec::new()
    } else {
        let mut v = Vec::new();
        if d.needs {
            v.push(AppImage {
                id: "stremio-enhanced".into(),
                name: "Stremio Enhanced".into(),
                version: "1.2.1".into(),
                path: "~/.local/share/appimages/stremio-enhanced-1-2-1.AppImage".into(),
                installed_at: 1_763_700_000,
                icon_url: String::new(),
            });
        }
        v.push(AppImage {
            id: "obsidian".into(),
            name: "Obsidian".into(),
            version: "1.9.12".into(),
            path: "~/.local/share/appimages/Obsidian.AppImage".into(),
            installed_at: 1_757_900_000,
            icon_url: String::new(),
        });
        v.push(AppImage {
            id: "freetube".into(),
            name: "FreeTube".into(),
            version: "0.23.4".into(),
            path: "~/.local/share/appimages/FreeTube.AppImage".into(),
            installed_at: 1_756_900_000,
            icon_url: String::new(),
        });
        v
    };
    let tracked = if d.empty {
        Vec::new()
    } else {
        tracked_of(&[
            json!({ "package": "gimp", "version": "3.0.4-2", "description": "GNU Image Manipulation Program", "source": "repo", "installedAt": 1_757_000_000u64 }),
            json!({ "package": "zen-browser-bin", "version": "1.15b-1", "description": "Performance-oriented Firefox-based browser", "source": "aur", "installedAt": 1_757_500_000u64 }),
            json!({ "package": "yt-dlp", "version": "2026.11.20-1", "description": "A feature-rich command-line audio/video downloader", "source": "repo", "installedAt": 1_762_000_000u64 }),
        ])
    };
    let first_party = if d.empty {
        Vec::new()
    } else {
        first_party_of(&[
            json!({ "pkg": "komble-arch", "summary": "The ewe desktop's software manager (this app)", "version": "0.20.3-beta" }),
            json!({ "pkg": "ewe-settings", "summary": "Settings for the ewe desktop — displays, input, theme, animations", "version": "0.20.0-beta" }),
            json!({ "pkg": "ewe-sync", "summary": "Your ewe account — the one file, your machines, your folders", "version": "0.15.1-beta" }),
            json!({ "pkg": "ewe-browser", "summary": "The web, your files and your music in one window", "version": "0.7.0-beta" }),
        ])
    };
    // eep's installed apps (`eep list`)
    let eep_av = crate::model::demo::eep_available(d);
    let eep: Vec<EepApp> = if d.no_eep {
        Vec::new()
    } else {
        eep_av["apps"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|x| !x["installed"].is_null())
                    .map(|x| EepApp {
                        id: s(x, "id"),
                        name: s(x, "name"),
                        kind: s(x, "kind"),
                        version: s(x, "installed"),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let cards = if d.no_eep || d.empty {
        Cards::List(Vec::new())
    } else if d.no_cards {
        Cards::Failed
    } else {
        Cards::List(demo_cards(d, &eep_av, &appimages))
    };
    Lists {
        cards,
        appimages,
        tracked,
        first_party,
        eep,
    }
}

fn demo_cards(d: &Demo, eep_av: &Value, appimages: &[AppImage]) -> Vec<Card> {
    let icons = std::env::var_os("KOMBLE_DEMO_ICONS").map(std::path::PathBuf::from);
    let ico = |f: &str| match &icons {
        Some(dir) => dir.join(f).to_string_lossy().into_owned(),
        None => String::new(),
    };
    let card = |id: &str, name: &str| Card {
        id: id.into(),
        name: name.into(),
        kind: "gui".into(),
        source: "system".into(),
        present: true,
        ..Card::default()
    };
    let sys = |id: &str, name: &str, from: &str| Card {
        entry: format!("{id}.desktop"),
        from: from.into(),
        ..card(&format!("sys-{id}"), name)
    };
    let pac = |id: &str, name: &str, pkg: &str, icon: &str| Card {
        package: pkg.into(),
        icon: if icon.is_empty() {
            String::new()
        } else {
            ico(icon)
        },
        ..sys(id, name, "pacman")
    };
    let mut out: Vec<Card> = Vec::new();
    // eep's own installed apps (their icons are the eep apps')
    for a in eep_av["apps"].as_array().into_iter().flatten() {
        if a["installed"].is_null() {
            continue;
        }
        out.push(Card {
            kind: s(a, "kind"),
            version: s(a, "installed"),
            source: "nix".into(),
            icon: s(a, "icon"),
            ..card(&s(a, "id"), &s(a, "name"))
        });
    }
    out.push(Card {
        source: "arch".into(),
        package: "godot".into(),
        entry: "org.godotengine.Godot.desktop".into(),
        version: "4.7.2-2".into(),
        icon: ico("godot.svg"),
        ..card("godot", "Godot")
    });
    for a in appimages {
        let id = format!("komble-{}", a.id);
        out.push(Card {
            icon: if a.id == "stremio-enhanced" {
                ico("stremio.png")
            } else {
                String::new()
            },
            ..sys(&id, &a.name, "appimage")
        });
    }
    out.push(Card {
        version: "3.0.4-2".into(),
        ..pac("gimp", "GNU Image Manipulation Program", "gimp", "gimp.svg")
    });
    out.push(Card {
        version: "1.15b-1".into(),
        aur: true,
        ..pac("zen", "Zen Browser", "zen-browser-bin", "zen.svg")
    });
    let with_ewe = |c: Card| Card {
        with_ewe: true,
        ..c
    };
    out.push(with_ewe(Card {
        version: "0.27.0beta-1".into(),
        ..pac("komble", "Komble", "komble-arch", "komble.png")
    }));
    out.push(with_ewe(pac(
        "ewe-settings",
        "ewe Settings",
        "ewe-settings",
        "ewe-settings.png",
    )));
    out.push(with_ewe(pac(
        "io-github-prj786-ewe-sync",
        "ewe Sync",
        "ewe-sync",
        "ewe-sync.png",
    )));
    out.push(with_ewe(pac(
        "ewe-files-app",
        "ewe Files",
        "ewe-apps",
        "ewe-files.png",
    )));
    out.push(pac(
        "ewe-browser",
        "ewe Browser",
        "ewe-browser",
        "ewe-browser.png",
    ));
    out.push(with_ewe(pac("kitty", "kitty", "kitty", "kitty.svg")));
    out.push(with_ewe(pac(
        "blueman-manager",
        "Bluetooth Manager",
        "blueman",
        "blueman.svg",
    )));
    out.push(Card {
        version: "1.0.0.87-3".into(),
        ..pac("steam", "Steam", "steam", "steam.svg")
    });
    out.push(pac(
        "com-obsproject-studio",
        "OBS Studio",
        "obs-studio",
        "obs.svg",
    ));
    out.push(Card {
        aur: true,
        ..pac("slack", "Slack", "slack-desktop-wayland", "slack.svg")
    });
    out.push(pac("lstopo", "Hardware Locality lstopo", "hwloc", ""));
    out.push(Card {
        icon: ico("dota2.png"),
        ..sys("dota-2", "Dota 2", "steam")
    });
    out.push(Card {
        icon: ico("claude.png"),
        ..sys("com-anthropic-claude", "Claude", "local")
    });
    out.push(Card {
        icon: ico("word.svg"),
        ..sys("word", "Word", "local")
    });
    let _ = d;
    out
}

/// needs.rs in the mock: Stremio Enhanced misses its streaming server.
fn demo_needs(d: &Demo, keys: &[String]) -> HashMap<String, Vec<Need>> {
    keys.iter()
        .map(|k| {
            let n = if d.needs && k.starts_with("stremio-enhanced") {
                vec![Need {
                    id: "stremio-server".into(),
                    title: "Needs Stremio’s streaming server to play".into(),
                    detail: "Stremio Enhanced looks for it as a Flatpak, which ewe doesn’t use. Komble can put Stremio’s own server (about 7 MB from strem.io) where the app finds it. Restart Stremio Enhanced afterwards.".into(),
                    action: "Get the streaming server".into(),
                }]
            } else {
                Vec::new()
            };
            (k.clone(), n)
        })
        .collect()
}

/// The demo's lists and needs in at once (tests, where no task runs).
pub fn demo_into(app: &mut Komble, d: &Demo) {
    let lists = demo_lists(d);
    app.installed.seq += 1;
    let seq = app.installed.seq;
    let _ = update(app, Msg::Loaded(seq, Box::new(lists)));
    let keys = app.installed.need_keys();
    app.installed.needs = demo_needs(d, &keys);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_as_a_person_reads_them() {
        let mut v = vec![
            "ewe Sync",
            "Zen Browser",
            "Dota 2",
            "Dota 10",
            "bluetooth",
            "Claude",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            vec![
                "bluetooth",
                "Claude",
                "Dota 2",
                "Dota 10",
                "ewe Sync",
                "Zen Browser"
            ]
        );
    }

    #[test]
    fn dates_read_as_the_page_wrote_them() {
        assert_eq!(format_date(1_757_900_000), "Sep 15, 2025");
        assert_eq!(format_date(1_756_900_000), "Sep 3, 2025");
        assert_eq!(format_date(1_762_000_000), "Nov 1, 2025");
        assert_eq!(format_date(951_782_400), "Feb 29, 2000");
        assert_eq!(format_date(0), "");
    }

    #[test]
    fn a_found_apps_origin_reads_in_words() {
        assert_eq!(from_words("local"), "Added by you");
        assert_eq!(from_words("toolbox"), "JetBrains Toolbox");
        assert_eq!(from_words("snap"), "Snap");
        assert_eq!(komble_appimage("komble-obsidian.desktop"), Some("obsidian"));
        assert_eq!(komble_appimage("obsidian.desktop"), None);
    }

    #[test]
    fn the_hint_names_the_package_when_it_differs() {
        let c = Card {
            name: "Komble".into(),
            version: "0.27".into(),
            package: "komble-arch".into(),
            ..Card::default()
        };
        assert_eq!(tip(&c), "Komble 0.27 · komble-arch");
        let c = Card {
            name: "kitty".into(),
            package: "kitty".into(),
            ..Card::default()
        };
        assert_eq!(tip(&c), "kitty");
    }
}
