//! Updates (Updates.svelte): the ewe desktop and its own apps (one Update
//! button for all of it), AppImages, eep apps, the system's packages (pacman
//! `-Syu` as a whole, then the AUR rebuilds), what a restart would finish, and
//! the checks that did not finish.
//!
//! The check is one task (`check_appimage_updates`, `list_upgradable` —
//! `checkupdates`, never `pacman -Sy` — then ewe's and its apps' status with
//! the repository's answer, and `eep updates` beside them). Updating is ops'
//! (`crate::ops`: the toasts, the busy state, the conflict and restart
//! dialogs); this page only says what to update in what order (a queue of
//! [`Job`]s, one at a time, as the page awaited them) and checks again after.
//! What a restart would finish is ops' `store.restart_need`.

use std::collections::{HashMap, VecDeque};

use ewe::iced::Task;
use komble_core::first_party::RepoUpdate;
use komble_core::{appimage, eep, first_party, pacman, system};
use serde_json::{Value, json};

use crate::app::{Komble, Message};
use crate::model::demo::Demo;
use crate::model::names::display_name;
use crate::ops::{EepApp, EepVerb, Op, Say};
use crate::services::backend::Backend;
use crate::services::events::Event;

/// The page's scroll area (`--shot=updates-end` scrolls it to the end).
pub const PAGE_ID: &str = "updates-page";

/// An AppImage with a newer release.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppImageUpdate {
    pub id: String,
    pub name: String,
    pub current: String,
    pub latest: String,
}

/// A package `checkupdates` (or the AUR) has newer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PkgUpdate {
    pub name: String,
    pub current: String,
    pub latest: String,
    /// repo | aur
    pub source: String,
}

/// An eep app with an update (`eep updates`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EepUpdate {
    pub id: String,
    pub name: String,
    pub from: String,
    pub to: String,
    /// The same version, rebuilt (newer libraries underneath).
    pub rebuild_only: bool,
    pub download: u64,
    pub download_full: u64,
}

/// `ewe_status`: the desktop itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EweStatus {
    pub installed: bool,
    pub version: String,
    pub latest: String,
    pub update: bool,
    /// The `ewe` pacman package (the [ewe] repo): its update is the system's.
    pub packaged: bool,
    /// A git checkout (update.sh).
    pub git: bool,
    pub behind: i64,
    pub dirty: bool,
}

/// `first_party_status`: one of the desktop's own apps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FpRow {
    pub pkg: String,
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub update: bool,
    /// repo | release
    pub managed: String,
    pub error: String,
}

/// The check's answer (`updatesInfo` with the desktop's rows).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Info {
    pub appimages: Vec<AppImageUpdate>,
    pub packages: Vec<PkgUpdate>,
    pub eep: Vec<EepUpdate>,
    pub errors: Vec<String>,
    /// The desktop's updates the system list does not count already.
    pub desktop: usize,
}

/// A whole check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checked {
    pub info: Info,
    pub ewe: Option<EweStatus>,
    pub fp: Vec<FpRow>,
    /// `checkupdates` is on PATH (pacman-contrib); `None` = not known.
    pub checkupdates: Option<bool>,
}

/// One row of the "ewe desktop" group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopRow {
    /// The package ("ewe" for the desktop itself).
    pub id: String,
    pub name: String,
    pub current: String,
    pub latest: String,
    pub update: bool,
    /// The [ewe] repository delivers it: its update is the system upgrade.
    pub via_repo: bool,
    pub note: String,
}

/// What follows an operation ops ran: the message it sends when
/// the operation is over, whatever came of it (ops' `Op::Then`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// An AppImage updated: the registry read again (`next`: a run goes on).
    AppImage { next: bool },
    /// eep updated: its pending list read again.
    Eep { next: bool },
    /// pacman-contrib installed: is checkupdates there now.
    Contrib,
    /// The run's next step.
    Next,
}

/// One step of an update run, in the order the page awaited them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    AppImage(AppImageUpdate),
    /// Every eep update, then eep's list read again.
    EepAll,
    /// A desktop app delivered by its GitHub release (`pacman -U`).
    FirstParty {
        pkg: String,
        latest: String,
    },
    /// A git or tarball desktop (update.sh).
    Ewe,
    /// `pacman -Syu` (repo), then the AUR rebuilds (aur).
    System {
        repo: bool,
        aur: bool,
    },
    /// "Refresh lists": checkupdates' own copy, the index dropped.
    RefreshLists,
    /// pacman-contrib (checkupdates).
    Contrib,
    Check,
}

#[derive(Debug, Default)]
pub struct Updates {
    pub checking: bool,
    /// The system upgrade or "Refresh lists" runs.
    pub working: bool,
    pub updating_all: bool,
    pub fixing_contrib: bool,
    /// The eep group's "Update all".
    pub eep_working: bool,
    /// The desktop's update.
    pub ewe_working: bool,
    /// The desktop update needs sudo in a terminal.
    pub ewe_needs_terminal: bool,
    /// update.sh's lines while an in-app desktop update runs.
    pub ewe_log: Vec<String>,
    pub ewe: Option<EweStatus>,
    pub fp: Vec<FpRow>,
    pub info: Info,
    pub checkupdates: Option<bool>,
    /// What the AppImage registry says is installed now (an update landed).
    pub ai_versions: HashMap<String, String>,
    /// The run's steps still to go.
    pub queue: VecDeque<Job>,
    /// Only the newest check lands.
    pub seq: u64,
    /// A check has answered since the window opened.
    pub checked: bool,
    /// The blocks of a long list that are near the view (built; the rest
    /// are spaces as tall as their rows: `view::installed::windowed`).
    pub blocks: std::collections::HashSet<usize>,
}

/// What Updates does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// "Check again" (and the page opening).
    Check,
    Checked(u64, Box<Checked>),
    RefreshLists,
    Refreshed(Result<String, String>),
    UpdateAll,
    UpdateDesktop,
    UpdateInTerminal,
    UpdateSystem,
    UpdateEepAll,
    /// One eep app's Update.
    UpdateEep(String),
    /// One AppImage's Update.
    UpdateAppImage(String),
    InstallContrib,
    /// The restart alert's button.
    Restart,
    /// eep's pending updates read again (no server check).
    EepRead(Vec<EepUpdate>),
    /// The AppImage registry read again after an update: id → version.
    AppImageVersions(HashMap<String, String>),
    /// A desktop step failed (ops sends it; `true`: the desktop update needs
    /// sudo in a terminal): the desktop's other steps are off.
    DesktopFailed(bool),
    /// pacman-contrib is (or is not) there now (the run goes on).
    Contrib(Option<bool>),
    /// An operation ops ran is over (its `then`).
    After(After),
    /// A block of a long list came near the view (`true`) or left it.
    Block(usize, bool),
}

fn wrap(m: Msg) -> Message {
    Message::Updates(m)
}

impl Updates {
    /// A run is under way (an update, a fix, steps still queued) — a check
    /// alone is not: a windowless Komble waits for this (`ops::may_exit`).
    pub fn running(&self) -> bool {
        self.working
            || self.ewe_working
            || self.updating_all
            || self.eep_working
            || self.fixing_contrib
            || !self.queue.is_empty()
    }

    /// Any action runs: every action button waits (Update all and Upgrade
    /// system once ran two makepkg pipelines side by side).
    pub fn busy_any(&self) -> bool {
        self.working || self.ewe_working || self.updating_all || self.checking || self.eep_working
    }

    /// The desktop itself, then each of its apps.
    pub fn desktop_rows(&self) -> Vec<DesktopRow> {
        let mut rows = Vec::new();
        if let Some(e) = self.ewe.as_ref().filter(|e| e.installed) {
            rows.push(DesktopRow {
                id: "ewe".into(),
                name: display_name("ewe").into(),
                current: e.version.clone(),
                latest: if e.git {
                    if e.update {
                        format!("{} commit(s) behind", e.behind)
                    } else {
                        e.version.clone()
                    }
                } else if e.latest.is_empty() {
                    e.version.clone()
                } else {
                    e.latest.clone()
                },
                update: e.update,
                via_repo: e.packaged,
                note: if e.dirty {
                    "The working tree has local changes".into()
                } else {
                    String::new()
                },
            });
        }
        for f in &self.fp {
            rows.push(DesktopRow {
                id: f.pkg.clone(),
                name: display_name(&f.pkg).into(),
                current: f
                    .installed
                    .clone()
                    .unwrap_or_else(|| "not installed".into()),
                latest: f.latest.clone().unwrap_or_else(|| "?".into()),
                update: f.update,
                via_repo: f.managed == "repo",
                note: f.error.clone(),
            });
        }
        rows
    }

    pub fn desktop_updates(&self) -> usize {
        self.desktop_rows().iter().filter(|r| r.update).count()
    }

    /// An update waits that the [ewe] repository delivers.
    pub fn desktop_via_repo(&self) -> bool {
        self.desktop_rows().iter().any(|r| r.update && r.via_repo)
    }

    /// Every desktop update waiting is the repository's.
    pub fn desktop_only_via_repo(&self) -> bool {
        let rows = self.desktop_rows();
        rows.iter().any(|r| r.update && r.via_repo) && rows.iter().all(|r| !r.update || r.via_repo)
    }

    /// The system's packages minus the ones the desktop group shows.
    pub fn system_pkgs(&self) -> Vec<&PkgUpdate> {
        let rows = self.desktop_rows();
        self.info
            .packages
            .iter()
            .filter(|p| !rows.iter().any(|r| r.via_repo && r.id == p.name))
            .collect()
    }

    /// The AppImage updates still waiting (one whose new version is in the
    /// registry now has landed).
    pub fn appimages(&self) -> Vec<&AppImageUpdate> {
        self.info
            .appimages
            .iter()
            .filter(|u| self.ai_versions.get(&u.id) != Some(&u.latest))
            .collect()
    }

    /// Every update the page lists.
    pub fn total(&self) -> usize {
        self.appimages().len()
            + self.info.eep.len()
            + self.system_pkgs().len()
            + self.desktop_updates()
    }

    /// The header's line.
    pub fn subtitle(&self) -> String {
        if self.checking {
            return "Checking…".into();
        }
        match self.total() {
            0 => "You’re up to date".into(),
            1 => "1 update available".into(),
            n => format!("{n} updates available"),
        }
    }

    /// pacman-contrib is missing: repository updates cannot be listed.
    pub fn contrib_missing(&self) -> bool {
        self.checkupdates == Some(false)
    }

    /// The rail's count (`updatesCount`): every update the check found.
    pub fn count(&self) -> usize {
        self.appimages().len() + self.info.packages.len() + self.info.eep.len() + self.info.desktop
    }

    /// What only a check knows beside the packages and eep's count (the
    /// AppImages, the desktop's own): the rail adds it to the start's count.
    pub fn checked_extra(&self) -> usize {
        self.appimages().len() + self.info.desktop
    }

    /// An `ewe-update` event: update.sh's lines, while an in-app update runs.
    pub fn event(&mut self, e: &Event) {
        if e.name != "ewe-update" {
            return;
        }
        let v = &e.payload;
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let line = match s("event").as_str() {
            "log" => s("line"),
            "phase" => {
                let msg = s("message");
                format!(
                    "{}: {}{}",
                    s("name"),
                    s("status"),
                    if msg.is_empty() {
                        String::new()
                    } else {
                        format!(" — {msg}")
                    }
                )
            }
            "error" => format!("error: {}", s("message")),
            _ => String::new(),
        };
        if !line.is_empty() {
            let keep = self.ewe_log.len().saturating_sub(400);
            self.ewe_log.drain(..keep);
            self.ewe_log.push(line);
        }
    }

    /// The restart alert's words: its title and its button.
    pub fn restart_words(level: &str) -> (&'static str, &'static str) {
        match level {
            "reboot" => ("Restart to finish updating", "Restart now"),
            "logout" => ("Sign out and back in to finish updating", "Sign out"),
            "shell" => ("Restart the shell to finish updating", "Restart shell"),
            _ => ("Relaunch Komble to run the new version", "Relaunch Komble"),
        }
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn ewe_of(v: &Value) -> Option<EweStatus> {
    v.is_object().then(|| EweStatus {
        installed: v.get("installed").and_then(Value::as_bool).unwrap_or(false),
        version: s(v, "version"),
        latest: s(v, "latest"),
        update: v
            .get("updateAvailable")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        packaged: v.get("packaged").and_then(Value::as_bool).unwrap_or(false),
        git: v.get("git").and_then(Value::as_bool).unwrap_or(false),
        behind: v.get("behind").and_then(Value::as_i64).unwrap_or(0),
        dirty: v.get("dirty").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn fp_of(list: &[Value]) -> Vec<FpRow> {
    list.iter()
        .map(|v| FpRow {
            pkg: s(v, "pkg"),
            installed: v.get("installed").and_then(Value::as_str).map(String::from),
            latest: v.get("latest").and_then(Value::as_str).map(String::from),
            update: v
                .get("updateAvailable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            managed: s(v, "managed"),
            error: s(v, "error"),
        })
        .collect()
}

fn eep_rows(v: &Value) -> Vec<EepUpdate> {
    v.get("updates")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|u| EepUpdate {
                    id: s(u, "id"),
                    name: s(u, "name"),
                    from: s(u, "from"),
                    to: s(u, "to"),
                    rebuild_only: u
                        .get("rebuildOnly")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    download: u.get("download").and_then(Value::as_u64).unwrap_or(0),
                    download_full: u.get("downloadFull").and_then(Value::as_u64).unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The desktop's own updates the system list does not count already.
fn desktop_count(ewe: Option<&EweStatus>, fp: &[FpRow]) -> usize {
    usize::from(ewe.is_some_and(|e| e.update && !e.packaged))
        + fp.iter()
            .filter(|r| r.update && r.managed != "repo")
            .count()
}

/// The whole check, on the back end.
fn check_task(app: &Komble) -> Task<Checked> {
    match &app.backend {
        Backend::Real(ctx) => {
            let ctx = ctx.clone();
            let token = app.prefs.saved.token();
            Task::future(async move {
                // eep's, beside the rest: a newer app list from eep's server
                // first (a failure there is a warning)
                let eep_check = eep::eep_updates(false, true);
                let rest = async {
                    let mut info = Info::default();
                    match appimage::check_appimage_updates(ctx.clone(), token.clone()).await {
                        Ok(r) => {
                            info.appimages = r
                                .updates
                                .into_iter()
                                .map(|u| AppImageUpdate {
                                    id: u.id,
                                    name: u.name,
                                    current: u.current,
                                    latest: u.latest,
                                })
                                .collect();
                            info.errors = r.errors;
                        }
                        Err(e) => info.errors = vec![e],
                    }
                    match pacman::list_upgradable().await {
                        Ok(l) => {
                            info.packages = l
                                .into_iter()
                                .map(|p| PkgUpdate {
                                    name: p.name,
                                    current: p.current,
                                    latest: p.latest,
                                    source: p.source,
                                })
                                .collect()
                        }
                        Err(e) => info.errors.push(e),
                    }
                    // the desktop and its apps, handed the repository's
                    // updates: a package [ewe] carries reads the same here
                    let repo = || -> Vec<RepoUpdate> {
                        info.packages
                            .iter()
                            .filter(|p| p.source == "repo")
                            .map(|p| RepoUpdate {
                                name: p.name.clone(),
                                latest: p.latest.clone(),
                            })
                            .collect()
                    };
                    let (st, rows, sys) = tokio::join!(
                        first_party::ewe_status(token.clone(), Some(repo())),
                        first_party::first_party_status(token.clone(), Some(repo())),
                        system::system_check(ctx.clone()),
                    );
                    (
                        info,
                        st.ok().as_ref().and_then(ewe_of),
                        fp_of(&rows.unwrap_or_default()),
                        sys.ok().map(|s| s.checkupdates),
                    )
                };
                let (eu, (mut info, ewe, fp, checkupdates)) = tokio::join!(eep_check, rest);
                info.desktop = desktop_count(ewe.as_ref(), &fp);
                let (rows, why) = match eu {
                    Ok(v) => (eep_rows(&v), vec![s(&v, "warning")]),
                    Err(e) => (Vec::new(), vec![e]),
                };
                info.eep = rows;
                for w in why.into_iter().filter(|w| !w.is_empty()) {
                    info.errors.push(format!("eep: {w}"));
                }
                Checked {
                    info,
                    ewe,
                    fp,
                    checkupdates,
                }
            })
        }
        Backend::Demo(d) => Task::done(demo_check(d)),
    }
}

/// eep's pending updates read again (no server check).
fn eep_task(backend: &Backend) -> Task<Vec<EepUpdate>> {
    match backend {
        Backend::Real(_) => Task::perform(eep::eep_updates(false, false), |r| {
            r.map(|v| eep_rows(&v)).unwrap_or_default()
        }),
        Backend::Demo(d) => Task::done(demo_check(d).info.eep),
    }
}

fn versions_task(backend: &Backend) -> Task<HashMap<String, String>> {
    match backend {
        Backend::Real(ctx) => Task::perform(appimage::list_appimages(ctx.clone()), |r| {
            r.unwrap_or_default()
                .iter()
                .map(|v| (s(v, "id"), s(v, "version")))
                .collect()
        }),
        Backend::Demo(_) => Task::none(),
    }
}

fn contrib_task(app: &Komble) -> Task<Option<bool>> {
    match &app.backend {
        Backend::Real(ctx) => Task::perform(system::system_check(ctx.clone()), |r| {
            r.ok().map(|s| s.checkupdates)
        }),
        Backend::Demo(_) => Task::done(app.updates.checkupdates),
    }
}

// ---------------------------------------------------------------------------
// update
// ---------------------------------------------------------------------------

/// The page opened (Updates.svelte `onMount`): a check, and what a restart
/// would finish (ops' `RestartState`: a kernel updated by anyone).
pub fn open(app: &mut Komble) -> Task<Message> {
    let restart = app.op(Op::RestartState);
    Task::batch([check(app), restart])
}

/// Run `op`, then send `after` when it is over (whatever came of it).
fn then(app: &mut Komble, op: Op, after: After) -> Task<Message> {
    app.op(Op::Then(Box::new(op), Box::new(wrap(Msg::After(after)))))
}

fn check(app: &mut Komble) -> Task<Message> {
    let u = &mut app.updates;
    u.checking = true;
    u.seq += 1;
    let seq = u.seq;
    check_task(app).map(move |c| wrap(Msg::Checked(seq, Box::new(c))))
}

/// Start a run of `jobs` (one at a time; the busy flags hold until it ends).
fn run(app: &mut Komble, jobs: Vec<Job>) -> Task<Message> {
    app.updates.queue = jobs.into();
    next(app)
}

/// The run's next step, or its end.
fn next(app: &mut Komble) -> Task<Message> {
    let Some(job) = app.updates.queue.pop_front() else {
        let u = &mut app.updates;
        u.working = false;
        u.ewe_working = false;
        u.updating_all = false;
        u.eep_working = false;
        u.fixing_contrib = false;
        return Task::none();
    };
    match job {
        Job::AppImage(u) => then(
            app,
            Op::UpdateAppImage {
                id: u.id,
                name: u.name,
                latest: u.latest,
            },
            After::AppImage { next: true },
        ),
        Job::EepAll => {
            app.updates.eep_working = true;
            let list = app
                .updates
                .info
                .eep
                .iter()
                .map(|u| EepApp {
                    eep: u.id.clone(),
                    name: u.name.clone(),
                })
                .collect();
            then(
                app,
                Op::Eep(EepVerb::Update, list),
                After::Eep { next: true },
            )
        }
        Job::FirstParty { pkg, latest } => {
            app.updates.ewe_working = true;
            then(app, Op::InstallFirstParty { pkg, latest }, After::Next)
        }
        Job::Ewe => {
            app.updates.ewe_working = true;
            app.updates.ewe_log.clear();
            then(app, Op::UpdateEwe, After::Next)
        }
        Job::System { repo, aur } => {
            app.updates.working = true;
            then(app, Op::UpgradeSystem { repo, aur }, After::Next)
        }
        Job::RefreshLists => {
            app.updates.working = true;
            let t = match &app.backend {
                Backend::Real(_) => {
                    Task::perform(pacman::refresh_lists(), |r| wrap(Msg::Refreshed(r)))
                }
                Backend::Demo(_) => Task::done(wrap(Msg::Refreshed(Ok(String::new())))),
            };
            t.chain(Task::done(wrap(Msg::After(After::Next))))
        }
        Job::Contrib => {
            app.updates.fixing_contrib = true;
            then(app, Op::InstallPacmanContrib, After::Contrib)
        }
        Job::Check => check(app).chain(Task::done(wrap(Msg::After(After::Next)))),
    }
}

/// The system upgrade's two halves, as the list has them.
fn system_job(u: &Updates) -> Option<Job> {
    let repo = u.info.packages.iter().any(|p| p.source == "repo");
    let aur = u.info.packages.iter().any(|p| p.source == "aur");
    (repo || aur).then_some(Job::System { repo, aur })
}

/// The desktop's own steps (release-delivered apps first, then a git or
/// tarball desktop); what [ewe] delivers goes with the system upgrade.
fn desktop_jobs(u: &Updates) -> Vec<Job> {
    let mut jobs: Vec<Job> =
        u.fp.iter()
            .filter(|f| f.update && f.managed != "repo")
            .map(|f| Job::FirstParty {
                pkg: f.pkg.clone(),
                latest: f.latest.clone().unwrap_or_default(),
            })
            .collect();
    if u.ewe.as_ref().is_some_and(|e| e.update && !e.packaged) {
        jobs.push(Job::Ewe);
    }
    jobs
}

pub fn update(app: &mut Komble, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Check => {
            if app.updates.busy_any() {
                return Task::none();
            }
            check(app)
        }
        Msg::Checked(seq, c) => {
            if seq != app.updates.seq {
                return Task::none();
            }
            let u = &mut app.updates;
            u.checking = false;
            u.checked = true;
            u.info = c.info;
            u.ewe = c.ewe;
            u.fp = c.fp;
            if c.checkupdates.is_some() {
                u.checkupdates = c.checkupdates;
            }
            u.ai_versions.clear();
            app.store.updates_count = app.updates.count();
            // nudge the bar to look again, so its count moves with this one
            app.op(Op::PokeShell)
        }
        Msg::RefreshLists => {
            if app.updates.busy_any() {
                return Task::none();
            }
            run(app, vec![Job::RefreshLists, Job::Check])
        }
        Msg::Refreshed(r) => match r {
            Ok(_) => app.say("Refreshed the package lists", Say::Success, None),
            Err(e) => {
                // nothing to check after a failure
                app.updates.queue.retain(|j| *j != Job::Check);
                app.say(e, Say::Error, None)
            }
        },
        Msg::UpdateAll => {
            if app.updates.busy_any() {
                return Task::none();
            }
            let u = &mut app.updates;
            u.updating_all = true;
            let mut jobs: Vec<Job> = u
                .appimages()
                .into_iter()
                .cloned()
                .map(Job::AppImage)
                .collect();
            if !u.info.eep.is_empty() {
                jobs.push(Job::EepAll);
            }
            jobs.extend(desktop_jobs(u));
            // the repository-delivered desktop rows are packages of the system
            // list: one system upgrade covers them
            jobs.extend(system_job(u));
            jobs.push(Job::Check);
            run(app, jobs)
        }
        Msg::UpdateDesktop => {
            if app.updates.busy_any() {
                return Task::none();
            }
            let u = &mut app.updates;
            u.ewe_working = true;
            u.ewe_needs_terminal = false;
            u.ewe_log.clear();
            let mut jobs = desktop_jobs(u);
            if u.desktop_via_repo() {
                jobs.extend(system_job(u));
            }
            jobs.push(Job::Check);
            run(app, jobs)
        }
        Msg::UpdateInTerminal => app.op(Op::UpdateEweInTerminal),
        Msg::UpdateSystem => {
            if app.updates.busy_any() {
                return Task::none();
            }
            let mut jobs: Vec<Job> = system_job(&app.updates).into_iter().collect();
            jobs.push(Job::Check);
            run(app, jobs)
        }
        Msg::UpdateEepAll => {
            if app.updates.busy_any() {
                return Task::none();
            }
            run(app, vec![Job::EepAll])
        }
        Msg::UpdateEep(id) => {
            if app.updates.eep_working {
                return Task::none();
            }
            let Some(u) = app.updates.info.eep.iter().find(|u| u.id == id).cloned() else {
                return Task::none();
            };
            then(
                app,
                Op::Eep(
                    EepVerb::Update,
                    vec![EepApp {
                        eep: u.id,
                        name: u.name,
                    }],
                ),
                After::Eep { next: false },
            )
        }
        Msg::UpdateAppImage(id) => {
            let Some(u) = app
                .updates
                .info
                .appimages
                .iter()
                .find(|u| u.id == id)
                .cloned()
            else {
                return Task::none();
            };
            then(
                app,
                Op::UpdateAppImage {
                    id: u.id,
                    name: u.name,
                    latest: u.latest,
                },
                After::AppImage { next: false },
            )
        }
        Msg::InstallContrib => {
            if app.updates.fixing_contrib {
                return Task::none();
            }
            run(app, vec![Job::Contrib, Job::Check])
        }
        Msg::Restart => match app.store.restart_need.clone() {
            // ops' answer clears a shell restart once it went through
            Some(r) => app.op(Op::Restart(r.level)),
            None => Task::none(),
        },
        Msg::EepRead(l) => {
            app.updates.info.eep = l;
            app.store.updates_count = app.updates.count();
            Task::none()
        }
        Msg::AppImageVersions(v) => {
            app.updates.ai_versions = v;
            app.store.updates_count = app.updates.count();
            Task::none()
        }
        Msg::DesktopFailed(needs_terminal) => {
            let u = &mut app.updates;
            if needs_terminal {
                u.ewe_needs_terminal = true;
            }
            // updateDesktop's one try: its other steps go, and so does the
            // system upgrade it would have run for [ewe] (Update all still
            // runs its own)
            let all = u.updating_all;
            u.queue.retain(|j| match j {
                Job::FirstParty { .. } | Job::Ewe => false,
                Job::System { .. } => all,
                _ => true,
            });
            Task::none()
        }
        Msg::Block(b, near) => {
            let blocks = &mut app.updates.blocks;
            if near {
                blocks.insert(b);
            } else {
                blocks.remove(&b);
            }
            Task::none()
        }
        Msg::Contrib(c) => {
            if c.is_some() {
                app.updates.checkupdates = c;
            }
            if c != Some(true) {
                // not there: nothing new to check
                app.updates.queue.retain(|j| *j != Job::Check);
            }
            next(app)
        }
        Msg::After(a) => match a {
            After::AppImage { next: go } => {
                let read = versions_task(&app.backend).map(|v| wrap(Msg::AppImageVersions(v)));
                Task::batch([read, if go { next(app) } else { Task::none() }])
            }
            After::Eep { next: go } => {
                let read = eep_task(&app.backend).map(|l| wrap(Msg::EepRead(l)));
                Task::batch([read, if go { next(app) } else { Task::none() }])
            }
            After::Contrib => contrib_task(app).map(|c| wrap(Msg::Contrib(c))),
            After::Next => next(app),
        },
    }
}

// ---------------------------------------------------------------------------
// The demo (dev-mock.html's answers)
// ---------------------------------------------------------------------------

/// What the mock answers a check (`?uptodate`: nothing waits).
pub fn demo_check(d: &Demo) -> Checked {
    let up = d.up_to_date;
    let pkg = |name: &str, current: &str, latest: &str, source: &str| PkgUpdate {
        name: name.into(),
        current: current.into(),
        latest: latest.into(),
        source: source.into(),
    };
    let packages = if up {
        Vec::new()
    } else {
        vec![
            pkg("linux", "7.2.5.arch1-1", "7.2.6.arch1-1", "repo"),
            pkg("mesa", "1:26.1.2-1", "1:26.1.3-1", "repo"),
            pkg("paru-bin", "2.1.0-1", "2.1.1-1", "aur"),
            pkg("ewe", "0.38.0beta-1", "0.39.0beta-1", "repo"),
            pkg("komble-arch", "0.20.3beta-1", "0.21.0beta-1", "repo"),
            pkg("ewe-settings", "0.20.0beta-1", "0.21.0beta-1", "repo"),
            pkg("ewe-safe", "0.3.0beta-1", "0.4.0beta-1", "repo"),
            pkg("ewe-companion", "0.2.1beta-1", "0.3.0beta-1", "repo"),
        ]
    };
    let appimages = if up || d.empty {
        Vec::new()
    } else {
        vec![AppImageUpdate {
            id: "obsidian".into(),
            name: "Obsidian".into(),
            current: "1.9.12".into(),
            latest: "1.9.14".into(),
        }]
    };
    let ewe = if up {
        json!({ "installed": true, "version": "0.39.0-beta", "latest": "0.39.0-beta", "updateAvailable": false, "packaged": true, "git": false })
    } else {
        json!({ "installed": true, "version": "0.38.0-beta", "latest": "0.39.0-beta", "updateAvailable": true, "packaged": true, "git": false })
    };
    let row = |pkg: &str, installed: &str, latest: &str, update: bool| json!({ "pkg": pkg, "installed": installed, "latest": latest, "updateAvailable": update, "managed": "repo" });
    let fp = if up {
        vec![
            row("komble-arch", "0.21.0-beta", "0.21.0-beta", false),
            row("ewe-settings", "0.21.0-beta", "0.21.0-beta", false),
            row("ewe-sync", "0.15.1-beta", "0.15.1-beta", false),
        ]
    } else {
        vec![
            row("komble-arch", "0.20.3-beta", "0.21.0-beta", true),
            row("ewe-settings", "0.20.0-beta", "0.21.0-beta", true),
            row("ewe-sync", "0.15.1-beta", "0.15.1-beta", false),
            row("ewe-cast", "0.12.3-beta", "0.12.3-beta", false),
            row("ewe-browser", "0.7.0-beta", "0.7.0-beta", false),
        ]
    };
    // eep's pending updates: the installed apps with one (.dev-mock/eep/updates.json)
    let eep = if d.no_eep || d.empty || up {
        Vec::new()
    } else {
        vec![
            EepUpdate {
                id: "firefox".into(),
                name: "Firefox".into(),
                from: "159.0.2".into(),
                to: "160.0.1".into(),
                rebuild_only: false,
                download: 3_215_872,
                download_full: 34_150_959,
            },
            EepUpdate {
                id: "libreoffice".into(),
                name: "LibreOffice".into(),
                from: "26.8.3.1".into(),
                to: "26.8.3.1".into(),
                rebuild_only: true,
                download: 1_843_200,
                download_full: 61_231_104,
            },
        ]
    };
    let ewe = ewe_of(&ewe);
    let fp = fp_of(&fp);
    let mut info = Info {
        appimages,
        packages,
        eep,
        errors: Vec::new(),
        desktop: 0,
    };
    info.desktop = desktop_count(ewe.as_ref(), &fp);
    Checked {
        info,
        ewe,
        fp,
        checkupdates: Some(true),
    }
}

/// A `--shot` scene's step once the check is in: `updates-end` scrolls to
/// the end of the page.
///
/// The rest set a state up the mock cannot answer with: `updates-checking`
/// (the first check still out), `updates-nocontrib` (no pacman-contrib: only
/// the AUR's updates listed), `updates-restart` (a kernel waits for a
/// restart), `updates-busy` (Update all at work: a download at half, eep at
/// work, the desktop updating).
pub fn scene(app: &mut Komble, scene: &str) -> Task<Message> {
    let u = &mut app.updates;
    match scene {
        "updates-end" => return ewe::iced::widget::operation::snap_to_end(PAGE_ID),
        "updates-checking" => {
            u.seq += 1;
            u.checking = true;
            u.info = Info::default();
            u.ewe = None;
            u.fp.clear();
        }
        "updates-nocontrib" => {
            u.checkupdates = Some(false);
            u.info.packages.retain(|p| p.source == "aur");
        }
        "updates-restart" => {
            app.store.restart_need = Some(crate::model::store::Restart {
                level: "reboot".into(),
                reasons: vec![
                    "linux 7.2.6 is installed; 7.2.5 is running".into(),
                    "nvidia-open was rebuilt for it".into(),
                ],
                packages: vec!["linux".into()],
            });
        }
        "updates-busy" => {
            u.updating_all = true;
            u.ewe_working = true;
            app.store.progress.insert(
                "obsidian".into(),
                crate::model::store::Progress {
                    downloaded: 1,
                    total: 2,
                    integrating: false,
                    stage: String::new(),
                },
            );
            app.store
                .eep_busy
                .insert("eep:firefox".into(), "update".into());
            app.store.progress.insert(
                "eep:firefox".into(),
                crate::model::store::Progress {
                    downloaded: 3,
                    total: 6,
                    integrating: false,
                    stage: String::new(),
                },
            );
        }
        _ => {}
    }
    Task::none()
}

/// The demo's check in at once (tests, where no task runs).
pub fn demo_into(app: &mut Komble, d: &Demo) {
    app.updates.seq += 1;
    let seq = app.updates.seq;
    let _ = update(app, Msg::Checked(seq, Box::new(demo_check(d))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(d: &Demo) -> Updates {
        let c = demo_check(d);
        Updates {
            info: c.info,
            ewe: c.ewe,
            fp: c.fp,
            checkupdates: c.checkupdates,
            ..Updates::default()
        }
    }

    #[test]
    fn the_desktop_rows_leave_the_system_list() {
        let u = checked(&Demo::default());
        let rows = u.desktop_rows();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].latest, "0.39.0-beta");
        assert_eq!(rows[1].name, "Komble");
        assert_eq!(u.desktop_updates(), 3);
        assert!(u.desktop_only_via_repo());
        // ewe, komble-arch and ewe-settings ride the system upgrade
        let names: Vec<&str> = u.system_pkgs().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["linux", "mesa", "paru-bin", "ewe-safe", "ewe-companion"]
        );
        // 1 AppImage + 2 eep + 5 system + 3 desktop
        assert_eq!(u.total(), 11);
        assert_eq!(u.subtitle(), "11 updates available");
        // the rail: 1 + 8 packages + 2 eep + 0 desktop the system list lacks
        assert_eq!(u.count(), 11);
    }

    #[test]
    fn up_to_date_says_so() {
        let u = checked(&Demo {
            up_to_date: true,
            ..Demo::default()
        });
        assert_eq!(u.total(), 0);
        assert_eq!(u.subtitle(), "You’re up to date");
        assert!(!u.desktop_via_repo());
    }

    #[test]
    fn update_all_runs_each_step_once() {
        let u = checked(&Demo::default());
        let mut jobs: Vec<Job> = u
            .appimages()
            .into_iter()
            .cloned()
            .map(Job::AppImage)
            .collect();
        jobs.push(Job::EepAll);
        jobs.extend(desktop_jobs(&u));
        jobs.extend(system_job(&u));
        // everything the desktop waits for comes from [ewe]: no step of its own
        assert_eq!(jobs.len(), 3);
        assert_eq!(
            jobs[2],
            Job::System {
                repo: true,
                aur: true
            }
        );
    }

    #[test]
    fn a_landed_appimage_update_leaves_the_list() {
        let mut u = checked(&Demo::default());
        assert_eq!(u.appimages().len(), 1);
        u.ai_versions.insert("obsidian".into(), "1.9.14".into());
        assert!(u.appimages().is_empty());
    }

    #[test]
    fn update_sh_lines_become_the_log() {
        let mut u = Updates::default();
        let ev = |p: Value| Event {
            name: "ewe-update".into(),
            payload: p,
        };
        u.event(&ev(json!({"event": "log", "line": "pulling"})));
        u.event(&ev(
            json!({"event": "phase", "name": "deploy", "status": "done"}),
        ));
        u.event(&ev(json!({"event": "error", "message": "boom"})));
        u.event(&Event {
            name: "install-progress".into(),
            payload: json!({}),
        });
        assert_eq!(u.ewe_log, ["pulling", "deploy: done", "error: boom"]);
    }
}
