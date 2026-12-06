//! The app: its state (the Svelte stores and each page's own), the
//! [`Message`] tree, `update`, the launch flags, the shortcut map, the
//! subscriptions and the `--shot=<scene>` scenes. The map is
//! `docs/KOMBLE-LIBEWE.md` ("Architecture"); the short version:
//!
//! - Pages speak their own arm (`Discover(..)`, `ForYou(..)`), the rail
//!   `Go(page)`, a card `Open(item)` (the app's page) and its button `Ops(..)`
//!   — the phase-2 seam where installs, updates and removals will run.
//! - The back end answers in `Reply(..)` (services/backend.rs); its events
//!   (`install-progress`, `eep-changed`) arrive as `Event(..)`.
//! - Nothing here touches the disk, the network or a process: every question
//!   is a `Task`.

use std::time::Duration;

use ewe::app::{App, Args, Core, Settings};
use ewe::iced::{Size, Subscription, Task, window};
use ewe::prelude::*;
use ewe::shortcuts::{Shortcut, Shortcuts};
use ewe::widget::{ToastEvent, Toasts, toast};
use komble_core::catalog::ReleaseInfo;
use komble_core::{Ctx, store as kstore};
use serde_json::Value;

use crate::model::aur::Aur;
use crate::model::demo::Demo;
use crate::model::discover::{Discover, Next, Source};
use crate::model::foryou::ForYou;
use crate::model::installed::{self, Installed};
use crate::model::updates::{self, Updates};
use crate::model::wizard::Wizard;
use crate::model::{Item, Page, Store};
use crate::services::backend::{Backend, Need, Reply};
use crate::services::events::{self, Event};
use crate::services::icons::{self, Icons};
use crate::services::launch::{Launch, Route};
use crate::services::trace;
use crate::view::aur::{self as aur_page, AurMsg};
use crate::view::wizard::{self as wizard_view, WizardMsg};

/// The version the rail's foot shows.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The window's first size: the Tauri window's 1180 × 760.
pub const WINDOW: Size = Size::new(1180.0, 760.0); // ewe-lint: allow

/// The app's page over the window (AppDetail.svelte's state).
#[derive(Debug, Clone)]
pub struct Detail {
    pub item: Item,
    pub release: Option<ReleaseInfo>,
    /// The GitHub page an AM recipe named.
    pub github: Option<String>,
    pub pkg_info: Option<Value>,
    /// Why the details could not be read (`relError`).
    pub error: String,
    pub loading: bool,
    /// Remove was pressed once (armed for 4 s).
    pub confirming: bool,
    pub needs: Vec<Need>,
}

/// What Discover does.
#[derive(Debug, Clone, PartialEq)]
pub enum DiscoverMsg {
    Query(String),
    Source(Source),
    Category(String),
    Repo(String),
    /// A curated chip ("" = none; the picked one again clears it).
    Curated(String),
    Refresh,
    RetryCatalog,
    RetryEep,
    /// "Search every category / repository".
    ClearFilters,
    /// A package search's pause is over: run search `seq` if it is the newest.
    Search(u64),
}

/// What For you does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForYouMsg {
    ReadAgain,
    DismissError,
}

/// What a card's or a row's button asks for: installs, updates and removals
/// (`app/src/ops.rs`).
pub use crate::ops::Op;

/// The `--shot` scene's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotStep {
    /// The data is in: set the scene up.
    Begin,
    /// Open the first card's page.
    Open,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The rail.
    Go(Page),
    Discover(DiscoverMsg),
    ForYou(ForYouMsg),
    /// Open the app's page.
    Open(Box<Item>),
    CloseDetail,
    /// Remove's arming ran out.
    Disarm,
    Reply(Box<Reply>),
    Event(Event),
    IconsWanted(Vec<icons::Want>),
    Icon(icons::Loaded),
    Toast(ToastEvent),
    Ops(Op),
    /// Open a web page in the default browser.
    Link(String),
    Opened(Result<(), String>),
    /// A second launch (single instance) handed its arguments over.
    Activated(Box<Launch>),
    /// The settings Komble keeps (`settings.json`): the GitHub token.
    Settings(Option<String>),
    Painted,
    Shot(ShotStep),
    Rescaled(f32),
    /// The window got the keyboard: For you reads its file again.
    Focused,
    Escape,
    Shortcut(Page),
    /// Installed (model/installed.rs).
    Installed(installed::Msg),
    /// Updates (model/updates.rs).
    Updates(updates::Msg),
    /// The AUR page (view/aur.rs).
    Aur(AurMsg),
    /// The AppImage install wizard (view/wizard.rs).
    Wizard(WizardMsg),
    /// A drag over the window: enter, leave, drop (services/drop.rs).
    Drop(ewe::transfer::DropEvent),
    /// Plugins: the list, the rows, the sheets (model/plugins.rs).
    Plugins(crate::model::plugins::Msg),
    /// Settings: settings.json, the system checks (model/settings.rs).
    Prefs(crate::model::settings::Msg),
}

pub struct Komble {
    pub backend: Backend,
    pub store: Store,
    pub page: Page,
    pub discover: Discover,
    pub foryou: ForYou,
    pub detail: Option<Detail>,
    pub installed: Installed,
    pub updates: Updates,
    /// The AUR page: search, the PKGBUILD review, the build, the queue.
    pub aur: Aur,
    /// The AppImage install wizard, while a file is handed over.
    pub wizard: Option<Wizard>,
    /// Files are dragged over the window: the drop zone shows.
    pub drag_hover: bool,
    pub icons: Icons,
    pub toasts: Toasts<Message>,
    /// The launch (its route is applied; the shot flags stay).
    pub launch: Launch,
    /// A page was asked for at launch: picks never move the window to For you.
    pub routed: bool,
    /// The personal access token GitHub calls use (Settings).
    pub github_token: Option<String>,
    /// The window's scale (icons are decoded at device pixels).
    pub scale: f32,
    /// The catalog is in and a frame has not been drawn since: `painted`.
    pub paint_pending: bool,
    pub painted: bool,
    /// The ops' dialog and the process's state (`app/src/ops.rs`).
    pub ops: crate::ops::Ops,
    /// Plugins' page (model/plugins.rs).
    pub plugins: crate::model::plugins::Plugins,
    /// Settings' page and what settings.json holds (model/settings.rs).
    pub prefs: crate::model::settings::Settings,
}

impl std::fmt::Debug for Komble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Komble")
            .field("page", &self.page)
            .field("backend", &self.backend)
            .finish()
    }
}

/// The demo's options for a `--shot` scene (dev-mock.html's query parameters).
pub fn demo_for(scene: &str) -> Demo {
    let mut d = Demo {
        loading: scene == "discover-loading",
        picks: scene.contains("picks"),
        no_manifest: scene.contains("nomanifest") || scene == "foryou-empty",
        no_eep: scene.contains("noeep"),
        eep_down: scene.contains("eepdown"),
        empty: scene.contains("-empty") && scene.starts_with("installed"),
        needs: scene.contains("needs"),
        no_cards: scene.contains("nocards"),
        up_to_date: scene.contains("uptodate"),
        fail_start: scene == "toast-error",
        ..Demo::default()
    };
    crate::ops::demo_for(scene, &mut d);
    d
}

impl Komble {
    /// The app with a back end and nothing read yet (tests and `init`).
    pub fn new(backend: Backend, launch: Launch) -> Komble {
        let cache = match &backend {
            // the folder only (made by the icon worker when it first writes):
            // nothing on the UI thread touches the disk
            Backend::Real(ctx) => Some(ctx.dirs().cache.clone()),
            Backend::Demo(_) => std::env::var_os("KOMBLE_ICON_CACHE").map(std::path::PathBuf::from),
        };
        Komble {
            backend,
            store: Store::new(),
            page: Page::Discover,
            discover: Discover::default(),
            foryou: ForYou::default(),
            detail: None,
            installed: Installed::default(),
            updates: Updates::default(),
            aur: Aur::default(),
            wizard: None,
            drag_hover: false,
            icons: Icons::new(cache),
            toasts: Toasts::new(),
            launch,
            routed: false,
            github_token: None,
            scale: 1.0,
            paint_pending: false,
            painted: false,
            ops: crate::ops::Ops::default(),
            plugins: crate::model::plugins::Plugins::new(),
            prefs: crate::model::settings::Settings::default(),
        }
    }

    /// The demo's answers applied at once, as if every task had run (tests,
    /// where no task runs).
    pub fn with_demo_data(mut self) -> Komble {
        use crate::model::demo;
        let Backend::Demo(d) = self.backend.clone() else {
            return self;
        };
        let replies = vec![
            Reply::Catalog(Ok(demo::catalog())),
            Reply::Tracked(demo::tracked(&d)),
            Reply::AppImages(demo::appimages(&d)),
            Reply::UpdatesCount {
                packages: demo::upgradable(&d),
                eep: demo::eep_update_count(&d),
            },
            Reply::Manifest(crate::services::backend::manifest_of(&demo::manifest(&d))),
        ];
        for r in replies {
            let _ = self.reply(r);
        }
        let eep = demo::eep_available(&d);
        let apps = eep["apps"]
            .as_array()
            .map(|a| a.iter().filter_map(Item::from_eep).collect())
            .unwrap_or_default();
        let _ = self.reply(Reply::Eep {
            on: eep["available"].as_bool().unwrap_or(false),
            apps,
            error: eep["error"].as_str().unwrap_or("").to_string(),
        });
        let picks = self.backend.clone();
        if let Backend::Demo(_) = picks {
            let v = demo::picks(&d);
            let list = v["picked"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| crate::services::backend::Pick {
                            pkg: p["pkg"].as_str().unwrap_or("").into(),
                            source: p["source"].as_str().unwrap_or("").into(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            self.store.picks = list;
        }
        self
    }

    /// Everything a start asks for: the catalogs, what is installed, the
    /// picks and the manifest (For you's count and its first look).
    pub fn load(&self) -> Task<Message> {
        let b = &self.backend;
        Task::batch([
            b.catalog(false),
            b.eep(false),
            b.eep_ready(),
            b.installed(),
            b.picks(),
            b.manifest(),
            b.updates_count(),
        ])
        .map(|r| Message::Reply(Box::new(r)))
    }

    /// Go where a launch asks (App.svelte `goRoute`).
    pub fn route(&mut self, route: &Route) -> Task<Message> {
        match route {
            Route::None => Task::none(),
            Route::Page(p) => {
                self.routed = true;
                self.go(*p)
            }
            Route::Search(q) => {
                self.routed = true;
                self.discover.query = q.clone();
                self.page = Page::Discover;
                self.discover_changed()
            }
            Route::Options(id) => {
                // Plugins opens that plugin's sheet once its list is read
                self.routed = true;
                self.plugins.pending_options = Some(id.clone());
                if self.page == Page::Plugins {
                    return crate::model::plugins::load(self);
                }
                self.go(Page::Plugins)
            }
        }
    }

    fn go(&mut self, page: Page) -> Task<Message> {
        // the page already open stays as it is (the Svelte page did not mount again)
        let again = self.page == page;
        self.page = page;
        match page {
            Page::ForYou => self.read_for_you(),
            Page::Installed if !again => installed::open(self),
            Page::Updates if !again => updates::open(self),
            Page::Plugins if !again => crate::model::plugins::shown(self),
            Page::Settings if !again => crate::model::settings::shown(self),
            _ => Task::none(),
        }
    }

    fn read_for_you(&self) -> Task<Message> {
        Task::batch([self.backend.manifest(), self.backend.picks()])
            .map(|r| Message::Reply(Box::new(r)))
    }

    /// A filter changed: the merged results again, and a package search after
    /// its pause.
    fn discover_changed(&mut self) -> Task<Message> {
        if self.discover.source == Source::Pkg && !self.discover.sections_loaded {
            self.discover.sections_loaded = true;
            let t = self.backend.sections().map(|r| Message::Reply(Box::new(r)));
            let next = self.schedule();
            return Task::batch([t, next]);
        }
        self.schedule()
    }

    fn schedule(&mut self) -> Task<Message> {
        let next = self.discover.schedule();
        self.discover.refresh(&self.store);
        let scroll = ewe::widget::virtual_list::scroll_to(crate::view::discover::GRID, 0);
        match next {
            Next::Nothing => scroll,
            Next::Search { seq, delay_ms, .. } => {
                let wait = Task::future(async move {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    Message::Discover(DiscoverMsg::Search(seq))
                });
                Task::batch([scroll, wait])
            }
        }
    }

    fn update_discover(&mut self, msg: DiscoverMsg) -> Task<Message> {
        let d = &mut self.discover;
        match msg {
            DiscoverMsg::Query(q) => {
                d.query = q;
                self.discover_changed()
            }
            DiscoverMsg::Source(s) => {
                d.source = s;
                self.discover_changed()
            }
            DiscoverMsg::Category(c) => {
                d.category = c;
                self.discover_changed()
            }
            DiscoverMsg::Repo(r) => {
                d.pkg_repo = r;
                self.discover_changed()
            }
            DiscoverMsg::Curated(id) => {
                // single-select chips: the picked one again clears it
                d.curated = if d.curated == id { String::new() } else { id };
                Task::none()
            }
            DiscoverMsg::ClearFilters => {
                d.category.clear();
                d.pkg_repo.clear();
                self.discover_changed()
            }
            DiscoverMsg::Refresh => {
                self.store.catalog_loading = true;
                self.store.catalog_error.clear();
                Task::batch([self.backend.catalog(true), self.backend.eep(true)])
                    .map(|r| Message::Reply(Box::new(r)))
            }
            DiscoverMsg::RetryCatalog => {
                self.store.catalog_loading = true;
                self.store.catalog_error.clear();
                self.backend
                    .catalog(true)
                    .map(|r| Message::Reply(Box::new(r)))
            }
            DiscoverMsg::RetryEep => self.backend.eep(true).map(|r| Message::Reply(Box::new(r))),
            DiscoverMsg::Search(seq) => {
                if seq != d.seq {
                    return Task::none();
                }
                let query = d.query.trim().to_string();
                let t = if d.source == Source::Aur {
                    self.backend.aur(seq, query)
                } else {
                    let browsing = d.source == Source::Pkg;
                    let section = if browsing {
                        d.pkg_repo.clone()
                    } else {
                        String::new()
                    };
                    self.backend
                        .browse(seq, query, section, if browsing { 2000 } else { 400 })
                };
                t.map(|r| Message::Reply(Box::new(r)))
            }
        }
    }

    fn reply(&mut self, r: Reply) -> Task<Message> {
        match r {
            Reply::Catalog(result) => {
                self.store.catalog_loading = false;
                match result {
                    Ok(items) => {
                        self.store.catalog = items;
                        self.store.catalog_error.clear();
                    }
                    Err(e) => self.store.catalog_error = e,
                }
                self.discover.refresh(&self.store);
                if !self.painted {
                    trace::mark("catalog");
                    self.paint_pending = true;
                }
            }
            Reply::Eep { on, apps, error } => {
                self.store.eep_on = on;
                self.store.eep_apps = apps;
                self.store.eep_error = error;
                self.discover.refresh(&self.store);
            }
            Reply::EepReady(m) => self.store.eep_ready = m,
            Reply::InstalledNames(n) => self.store.installed_names = n.into_iter().collect(),
            Reply::Tracked(n) => self.store.tracked = n.into_iter().collect(),
            Reply::AppImages(n) => self.store.appimages = n.into_iter().collect(),
            Reply::Sections(result) => match result {
                Ok(s) => {
                    self.discover.sections = s;
                    self.discover.index_ready = true;
                }
                Err(_) => self.discover.sections_loaded = false,
            },
            Reply::Packages { seq, query, result } => {
                self.discover.packages(seq, &query, result);
                self.discover.refresh(&self.store);
            }
            Reply::Picks(p) => {
                let any = !p.is_empty();
                self.store.picks = p;
                // apps picked while installing ewe open For you (unless the
                // launch asked for something else)
                if any && !self.routed && self.page == Page::Discover && self.launch.shot.is_none()
                {
                    self.page = Page::ForYou;
                }
            }
            Reply::Manifest(m) => self.foryou.manifest_read(m),
            Reply::PackageInfo { id, result } => {
                if let Some(d) = self.detail.as_mut().filter(|d| d.item.id == id) {
                    d.loading = false;
                    match result {
                        Ok(v) => d.pkg_info = Some(v),
                        Err(e) => d.error = e,
                    }
                }
            }
            Reply::Release { id, result } => {
                if let Some(d) = self.detail.as_mut().filter(|d| d.item.id == id) {
                    d.loading = false;
                    match result {
                        Ok((github, rel)) => {
                            d.github = github;
                            d.release = Some(rel);
                        }
                        Err(e) => d.error = e,
                    }
                }
            }
            Reply::UpdatesCount { packages, eep } => {
                // what a check found beside them still counts (`updatesCount`)
                self.store.updates_count = packages + eep + self.updates.checked_extra()
            }
            Reply::Needs { key, needs } => {
                if let Some(d) = self.detail.as_mut().filter(|d| need_key(&d.item) == key) {
                    d.needs = needs;
                }
            }
        }
        Task::none()
    }

    /// Open the app's page: its details and what it needs are asked for.
    fn open(&mut self, item: Item) -> Task<Message> {
        let installed = self.store.installed(&item);
        let mut d = Detail {
            item: item.clone(),
            release: None,
            github: None,
            pkg_info: None,
            error: String::new(),
            loading: false,
            confirming: false,
            needs: Vec::new(),
        };
        if item.is_eep() && !item.unavailable.is_empty() {
            d.error = format!("This release can’t install it: {}", item.unavailable);
        }
        let details = self.backend.details(&item, self.github_token.clone());
        d.loading = asks_details(&item);
        let mut tasks = vec![details.map(|r| Message::Reply(Box::new(r)))];
        if installed && !item.is_eep() {
            tasks.push(
                self.backend
                    .needs(need_key(&item))
                    .map(|r| Message::Reply(Box::new(r))),
            );
        }
        self.detail = Some(d);
        Task::batch(tasks)
    }

    /// `--shot=<scene>`: the scene's state, once the demo's answers are in
    /// (what `scripts/mock-shots.sh` clicks in the old page).
    fn shot(&mut self) -> Task<Message> {
        let Some(scene) = self.launch.shot.clone() else {
            return Task::none();
        };
        let base = scene
            .trim_start_matches("narrow-700-")
            .trim_start_matches("narrow-560-");
        if let Some(t) = crate::ops::scene(self, base) {
            return t;
        }
        if let Some(t) = crate::aur_shots::scene(self, base) {
            return t;
        }
        // the filters the old harness typed or clicked (the eep source only
        // exists once eep answered, so all of it waits for the data)
        let (query, source) = match base {
            "discover-search" => (Some("editor"), None),
            "discover-empty" => (Some("photoshop"), Some(Source::AppImage)),
            "discover-empty-all" => (Some("0"), None),
            "discover-repos" | "detail-repo" => (None, Some(Source::Pkg)),
            "discover-aur" => (None, Some(Source::Aur)),
            "discover-eep" | "discover-eepdown" => (None, Some(Source::Eep)),
            _ => (None, None),
        };
        if let Some(q) = query {
            self.discover.query = q.into();
        }
        if let Some(src) = source {
            self.discover.source = src;
        }
        if query.is_some() || source.is_some() {
            let filtered = self.discover_changed();
            if base == "detail-repo" {
                // the first card once the repositories answered
                return filtered.chain(Task::future(async {
                    tokio::time::sleep(Duration::from_millis(300)).await; // ewe-lint: allow
                    Message::Shot(ShotStep::Open)
                }));
            }
            return filtered;
        }
        // Plugins and Settings (model/plugins.rs, model/settings.rs)
        if let Some(t) = crate::model::plugins::scene(self, base) {
            return t;
        }
        if let Some(t) = crate::model::settings::scene(self, base) {
            return t;
        }
        match base {
            "discover-popular" => {
                self.discover.curated = "editors".into();
                Task::none()
            }
            "detail" => {
                let first = self
                    .discover
                    .hits
                    .first()
                    .and_then(|h| self.discover.item(&self.store, *h))
                    .cloned();
                match first {
                    Some(item) => self.open(item),
                    None => Task::none(),
                }
            }
            "detail-needs" => {
                // the mock's Stremio Enhanced: installed, missing its streaming server
                let c = komble_core::catalog::CatalogItem {
                    id: "stremio-enhanced".into(),
                    name: "Stremio Enhanced".into(),
                    description: Some("A Stremio client with plugins and themes.".into()),
                    categories: vec!["Video".into()],
                    authors: Vec::new(),
                    license: None,
                    github: None,
                    download: None,
                    icon: Some(String::new()),
                    screenshots: Vec::new(),
                    source: "am".into(),
                };
                let mut item = Item::from_catalog(&c);
                item.version = "1.2.1".into();
                self.open(item)
            }
            "toast-error"
            | "installed-menu"
            | "installed-menu-armed"
            | "installed-busy"
            | "installed-many" => installed::scene(self, base),
            "updates-end" | "updates-checking" | "updates-nocontrib" | "updates-restart"
            | "updates-busy" => updates::scene(self, base),
            _ => Task::none(),
        }
    }

    /// The page and filters a scene starts with (before any answer).
    fn scene_start(&mut self, scene: &str) -> Task<Message> {
        let base = scene
            .trim_start_matches("narrow-700-")
            .trim_start_matches("narrow-560-");
        let mut tasks = Vec::new();
        if base.starts_with("foryou") {
            self.page = Page::ForYou;
        }
        for p in Page::ALL {
            if base == p.slug() || base.starts_with(&format!("{}-", p.slug())) {
                self.page = p;
            }
        }
        if base == "toast-error" {
            self.page = Page::Installed;
        }
        match self.page {
            Page::Installed => tasks.push(installed::open(self)),
            Page::Updates => tasks.push(updates::open(self)),
            _ => {}
        }
        // the old harness waited for the page; the scene settles 600 ms in
        tasks.push(Task::future(async {
            tokio::time::sleep(Duration::from_millis(600)).await; // ewe-lint: allow
            Message::Shot(ShotStep::Begin)
        }));
        Task::batch(tasks)
    }
}

/// The key needs.rs knows an installed app by: its package, or its AppImage id.
fn need_key(item: &Item) -> String {
    if item.is_pkg() {
        item.pkg.clone()
    } else {
        item.id.clone()
    }
}

/// Whether the app page asks the back end for details (AppDetail `loadDetails`).
fn asks_details(item: &Item) -> bool {
    match item.kind {
        crate::model::Kind::Eep => false,
        crate::model::Kind::Pkg => {
            (item.section != "aur" && item.section != "ewe") || item.installed
        }
        crate::model::Kind::AppImage => item.github.is_some() || item.source == "am",
    }
}

impl App for Komble {
    type Message = Message;
    /// `komble` at the switch; beside the Tauri build it must not take the
    /// installed Komble's bus name, app id or window class.
    const ID: &'static str = "komble-next";
    const NAME: &'static str = "Komble";
    const VERSION: &'static str = VERSION;

    fn settings() -> Settings {
        // no minimum size: Hyprland gives a tiled window its tile whatever it
        // asks for (the Tauri window asked for none either); not remembered:
        // the Tauri window opened at 1180 × 760 every time
        // the window closes, the process stays while a transaction runs
        // (ops::window_closed decides)
        Settings {
            size: WINDOW,
            min_size: None,
            remember_windows: false,
            exit_on_close: false,
            ..Settings::default()
        }
    }

    fn init(core: &Core) -> (Self, Task<Message>) {
        trace::mark("window");
        let launch = Launch::parse(&core.args);
        let backend = match &launch.shot {
            Some(scene) => Backend::Demo(std::sync::Arc::new(demo_for(scene))),
            None => Backend::Real(Ctx::system(events::emitter())),
        };
        let mut app = Komble::new(backend, launch.clone());
        let mut tasks = vec![app.load(), crate::model::settings::start(&app)];
        tasks.push(app.route(&launch.route));
        if let Some(scene) = launch.shot.clone() {
            tasks.push(app.scene_start(&scene));
        }
        if let Backend::Real(ctx) = &app.backend {
            let ctx = ctx.clone();
            tasks.push(
                ewe::desktop::blocking(move || {
                    kstore::get(&ctx, "settings.json", "githubToken")
                        .and_then(|v| v.as_str().map(String::from))
                        .filter(|t| !t.trim().is_empty())
                })
                .map(Message::Settings),
            );
        }
        tasks.push(crate::ops::start(&app));
        // `komble <file>`: an .AppImage opens the install wizard, a package
        // file the AUR page's installer
        if let Some(path) = launch.open.as_deref() {
            tasks.push(wizard_view::open(&mut app, path));
        }
        (app, Task::batch(tasks))
    }

    fn update(&mut self, _core: &Core, message: Message) -> Task<Message> {
        match message {
            Message::Go(p) | Message::Shortcut(p) => self.go(p),
            Message::Discover(m) => self.update_discover(m),
            Message::ForYou(ForYouMsg::ReadAgain) => self.read_for_you(),
            Message::ForYou(ForYouMsg::DismissError) => {
                self.foryou.install_error.clear();
                Task::none()
            }
            Message::Open(item) => self.open(*item),
            Message::CloseDetail => {
                self.detail = None;
                Task::none()
            }
            Message::Disarm => {
                if let Some(d) = self.detail.as_mut() {
                    d.confirming = false;
                }
                Task::none()
            }
            Message::Reply(r) => {
                let t = self.reply(*r);
                Task::batch([t, installed::follow(self)])
            }
            Message::Event(e) => {
                self.updates.event(&e);
                aur_page::event(self, &e);
                wizard_view::event(self, &e);
                crate::ops::event(self, e)
            }
            Message::IconsWanted(w) => self.icons.wanted(w).map(Message::Icon),
            Message::Icon(l) => {
                self.icons.loaded(l);
                Task::none()
            }
            Message::Toast(e) => match self.toasts.update(e) {
                Some(m) => Task::done(m),
                None => Task::none(),
            },
            Message::Ops(op) => self.op(op),
            Message::Link(url) => {
                ewe::desktop::open(url).map(|r| Message::Opened(r.map_err(|e| e.to_string())))
            }
            Message::Opened(r) => {
                if let Err(e) = r {
                    self.toasts.push(toast(e).danger());
                }
                Task::none()
            }
            Message::Activated(l) => {
                // a second launch: its route, its file, the window raised
                let file = match l.open.as_deref() {
                    Some(path) => wizard_view::open(self, path),
                    None => Task::none(),
                };
                Task::batch([self.route(&l.route), file])
            }
            Message::Settings(t) => {
                self.github_token = t;
                Task::none()
            }
            Message::Painted => {
                if self.paint_pending {
                    self.paint_pending = false;
                    self.painted = true;
                    trace::mark("painted");
                }
                Task::none()
            }
            Message::Shot(ShotStep::Begin) => self.shot(),
            Message::Shot(ShotStep::Open) => {
                let first = self
                    .discover
                    .hits
                    .first()
                    .and_then(|h| self.discover.item(&self.store, *h))
                    .cloned();
                first.map(|i| self.open(i)).unwrap_or_else(Task::none)
            }
            Message::Rescaled(s) => {
                self.scale = s;
                Task::none()
            }
            Message::Focused if self.page == Page::ForYou && self.foryou.busy.is_empty() => {
                self.read_for_you()
            }
            Message::Focused => crate::model::plugins::focused(self),
            Message::Escape => {
                // the top layer first: the plugin sheet (or its colour
                // popover), the wizard, the app page
                if self.plugins.sheet.is_some() || self.plugins.color_open.is_some() {
                    return crate::model::plugins::escape(self);
                }
                if !wizard_view::escape(self) {
                    self.detail = None;
                }
                Task::none()
            }
            Message::Installed(m) => installed::update(self, m),
            Message::Updates(m) => updates::update(self, m),
            Message::Aur(m) => aur_page::update(self, m),
            Message::Wizard(m) => wizard_view::update(self, m),
            Message::Drop(e) => wizard_view::dropped(self, e),
            Message::Plugins(m) => crate::model::plugins::update(self, m),
            Message::Prefs(m) => crate::model::settings::update(self, m),
        }
    }

    fn view<'a>(&'a self, core: &'a Core) -> Element<'a, Message> {
        crate::view::window(self, core)
    }

    fn title(&self) -> String {
        Self::NAME.to_string()
    }

    fn activate(&mut self, core: &Core, args: Args) -> Task<Message> {
        // a window again when the last one closed while work went on
        let window = crate::ops::reopen(self, core);
        Task::batch([
            window,
            Task::done(Message::Activated(Box::new(Launch::parse(&args)))),
        ])
    }

    fn window_closed(&mut self, core: &Core, _window: ewe::app::Window) -> Task<Message> {
        crate::ops::window_closed(self, core)
    }

    fn shortcuts(&self) -> Shortcuts<Message> {
        // Ctrl+1 … Ctrl+7: the rail's sections in their order on screen
        let mut list: Vec<Shortcut<Message>> = Page::ALL
            .iter()
            .enumerate()
            .map(|(i, p)| Shortcut::new(&format!("Ctrl+{}", i + 1), Message::Shortcut(*p)).global())
            .collect();
        // Esc closes the app's page (bits-ui's Dialog did); with none open it
        // does nothing
        list.push(Shortcut::new("Esc", Message::Escape).global());
        Shortcuts::new(list)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            events::subscription().map(Message::Event),
            icons::subscription().map(Message::IconsWanted),
            self.toasts.subscription().map(Message::Toast),
            crate::services::drop::subscription().map(Message::Drop),
            window::events().filter_map(|(_, e)| match e {
                window::Event::Rescaled(f) => Some(Message::Rescaled(f)),
                window::Event::Focused => Some(Message::Focused),
                _ => None,
            }),
        ];
        if self.page == Page::ForYou && self.foryou.busy.is_empty() {
            // For you reads the file again once a minute while it is open
            // (a restore in ewe Sync shows up by itself), and on focus
            subs.push(
                ewe::iced::time::every(Duration::from_secs(60))
                    .map(|_| Message::ForYou(ForYouMsg::ReadAgain)),
            );
        }
        subs.push(crate::model::plugins::subscription(self));
        if self.paint_pending {
            // one frame after the catalog is in: the mark that says "painted"
            subs.push(window::frames().map(|_| Message::Painted));
        }
        subs.push(crate::ops::subscription(self));
        Subscription::batch(subs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_pick_their_demo() {
        assert!(demo_for("discover-loading").loading);
        assert!(demo_for("foryou-picks-nomanifest").picks);
        assert!(demo_for("foryou-picks-nomanifest").no_manifest);
        assert!(demo_for("foryou-empty").no_manifest);
        assert!(!demo_for("discover").picks);
    }
}
