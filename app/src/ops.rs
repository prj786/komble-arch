//! Installs, updates and removals for every source, as Komble 0.28 ran them,
//! and the life of the process around them. The spec is the old page:
//! `actions.js` (`eepRun`), AppCard, CuratedCard, AppDetail, ForYou,
//! AppNeeds, Updates' system upgrade, ConflictDialog, RestartDialog, the
//! toasts of `stores.js`, App.svelte's events — and src-tauri's lib.rs: the
//! window goes but a transaction in flight finishes, a second launch brings
//! the window back, the check for updates every six hours and its
//! notification, the shell pokes (komble-core's own: `de::poke_updates` after
//! every privileged run, `updates working` around an upgrade).
//!
//! ## The API the pages use
//!
//! A button sends `Message::Ops(op)`; an `update` arm may call
//! [`Komble::op`] itself. Every transaction keeps the shared busy state in
//! [`Store`](crate::model::Store) (`busy_pkgs`, `eep_busy`, `progress`,
//! `removing`, `fixing`, `upgrading`, `restart_need`) so a card, the app page
//! and a row agree, says what `actions.js` / the component said in a toast,
//! and reads what changed again when it is over.
//!
//! | op | what (0.28) |
//! |---|---|
//! | `Install(item)` / `InstallCurated(item)` / `Update(item)` / `Remove(item)` | AppCard, CuratedCard, AppDetail (remove: two presses, 4 s apart at most) |
//! | `Review(pkg)` | the PKGBUILD review: `view::aur::review` opens it on the AUR page (For you's queue behind it) |
//! | `InstallPick`, `DismissPick`, `InstallMissing`, `InstallManifest`, `FixNeed{..}` | For you, AppNeeds |
//! | `Eep(verb, apps)` | `eepRun(verb, apps)` — Installed's remove / hide, Updates' eep updates |
//! | `RemovePackage{pkg,name}`, `RemoveAppImage{id,name}`, `UpdateAppImage{id,name,latest}` | Installed's and Updates' rows |
//! | `UpgradeSystem{repo,aur}` | Updates' `systemUpgradeAll`: `-Syu` with pacman's question as the conflict dialog, then the AUR rebuilds, then the restart dialog |
//! | `RestartState`, `Restart(kind)`, `PokeShell` | Updates' `restartState()` on open, its alert's button, `pokeShellUpdates()` after its check |
//! | `InstallFirstParty{pkg,latest}`, `UpdateEwe`, `UpdateEweInTerminal`, `InstallPacmanContrib` | Updates' desktop steps (a failure sends `updates::Msg::DesktopFailed`, "needs-terminal" included) and its pacman-contrib fix |
//! | `AurBuild{pkg,skip_pgp}`, `InstallFile(path)`, `InstallLocalAppImage{..}` | the AUR page's build and package file, the wizard's install: the answer goes back as `AurMsg::Built`, `AurMsg::LocalInstalled`, `WizardMsg::Installed` |
//! | `InstallPlugin{id,ok}`, `InstallFuse2` | Plugins' Install (missing packages through pacman first) → `plugins::Msg::Ran`; Settings' fix → `settings::Msg::FuseDone` |
//! | `Then(op, msg)` | run `op`, then send `msg` when it is over, whatever came of it (Updates' "check again") |
//!
//! Nothing here runs a transaction in a test or a `--shot`: [`Backend::Demo`]
//! answers with the stand-in below ([`fake`]), which sends the same
//! `install-progress` events dev-mock.html sends the old page.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use ewe::app::Core;
use ewe::iced::futures::SinkExt;
use ewe::iced::futures::channel::mpsc::Sender;
use ewe::iced::{Subscription, Task, window};
use ewe::prelude::Tone;
use ewe::widget::{ToastId, toast};
use komble_core::catalog::CatalogItem;
use komble_core::first_party;
use komble_core::{Ctx, appimage, catalog, eep, needs, notify, pacman, picks, util};
use serde_json::{Value, json};

use crate::app::{Komble, Message};
use crate::model::demo::Demo;
use crate::model::format::format_bytes;
use crate::model::foryou::pick_rows;
use crate::model::names::display_name;
use crate::model::store::{Progress, Restart};
use crate::model::{Item, Page};
use crate::services::backend::Backend;
use crate::services::events::Event;
use crate::view::glyph;

/// A message to send when an op is over.
pub type Then = Option<Box<Message>>;

/// What eep does to its apps (`actions.js` `EEP_VERBS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EepVerb {
    Install,
    Update,
    Remove,
    /// `eep remove` of an app eep only found here: it leaves Applications,
    /// nothing is uninstalled.
    Hide,
}

impl EepVerb {
    /// The busy word a card and a row read (`eepBusy`).
    pub fn slug(self) -> &'static str {
        match self {
            EepVerb::Install => "install",
            EepVerb::Update => "update",
            EepVerb::Remove => "remove",
            EepVerb::Hide => "hide",
        }
    }
    fn words(self) -> (&'static str, &'static str) {
        match self {
            EepVerb::Install => ("Installing", "Installed"),
            EepVerb::Update => ("Updating", "Updated"),
            EepVerb::Remove => ("Removing", "Removed"),
            EepVerb::Hide => ("Hiding", "Hid"),
        }
    }
}

/// One app for eep: the id eep knows and the name a toast says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EepApp {
    pub eep: String,
    pub name: String,
}

/// What the pages ask for, and what comes back (see the module's table).
#[derive(Debug, Clone)]
pub enum Op {
    // ---- the cards, the app page, For you, AppNeeds ----
    Install(Box<Item>),
    /// CuratedCard's Install: a package is named by its package in the toasts.
    InstallCurated(Box<Item>),
    /// An eep app's update (the card's Update, the page's "Update to …").
    Update(Box<Item>),
    /// The app page's Remove: the first press arms it for 4 s.
    Remove(Box<Item>),
    /// The PKGBUILD review for an AUR package: never a one-click build.
    Review(String),
    /// A pick: (package, source).
    InstallPick(String, String),
    /// "Dismiss" one pick, or all (`None`).
    DismissPick(Option<String>),
    /// Every missing repository app of the manifest, in one transaction.
    InstallMissing,
    /// One app of the manifest.
    InstallManifest(String),
    /// What an installed app needs (needs.rs): the need's id, the app's name
    /// (the toast), the key needs.rs knows the app by (read again after).
    FixNeed {
        need: String,
        app: String,
        key: String,
    },
    // ---- for the other pages ----
    Eep(EepVerb, Vec<EepApp>),
    /// Installed: `Removing **name** (pkg)…`, `Removed **pkg**`.
    RemovePackage {
        pkg: String,
        name: String,
    },
    RemoveAppImage {
        id: String,
        name: String,
    },
    UpdateAppImage {
        id: String,
        name: String,
        latest: String,
    },
    /// Updates' `systemUpgradeAll`: the repositories (`-Syu`), then the AUR.
    UpgradeSystem {
        repo: bool,
        aur: bool,
    },
    /// `restart_state` (a kernel updated by anyone still wants a restart).
    RestartState,
    /// Updates' alert: do what `restart_need` asks (reboot | logout | shell | komble).
    Restart(String),
    /// Nudge the bar's updates indicator to count again now (Updates' check:
    /// "its count moves with this one"). Every privileged run pokes it itself.
    PokeShell,
    /// Updates' first-party step: a desktop app from its GitHub release.
    InstallFirstParty {
        pkg: String,
        latest: String,
    },
    /// Updates' desktop step for a git or tarball ewe (update.sh, its
    /// `ewe-update` lines Updates' log).
    UpdateEwe,
    /// "Update in a terminal…": update.sh where sudo can ask.
    UpdateEweInTerminal,
    /// Updates' one-click fix: pacman-contrib (checkupdates).
    InstallPacmanContrib,
    /// Settings' one-click fix: fuse2 (the answer: `settings::Msg::FuseDone`).
    InstallFuse2,
    /// The AUR page: clone, makepkg as the person, install — only after its
    /// PKGBUILD review (the answer: `AurMsg::Built`).
    AurBuild {
        pkg: String,
        skip_pgp: bool,
    },
    /// The AUR page's package file, `pacman -U` (the answer: `AurMsg::LocalInstalled`).
    InstallFile(String),
    /// The wizard: a local AppImage as `name` (the answer: `WizardMsg::Installed`).
    InstallLocalAppImage {
        path: String,
        name: String,
        version: String,
    },
    /// Plugins' Install: a plugin from ewe, its missing packages through
    /// pacman first (the answer: `plugins::Msg::Ran` with `ok`, its toast).
    InstallPlugin {
        id: String,
        ok: Option<String>,
    },
    /// Run an op, then send the message when it is over.
    Then(Box<Op>, Box<Message>),
    /// Send these, one after the other (an op chained inside a chained op:
    /// its own message, then the outer one).
    Send(Vec<Message>),
    /// `exec` of the new Komble failed (Relaunch Komble).
    RelaunchFailed(String),
    // ---- the dialogs ----
    /// The conflict dialog's answer: remove them and update, or cancel.
    Conflict(bool),
    /// The restart dialog's primary button.
    RestartNow,
    /// "Later" (or Esc): the dialog goes, Updates keeps its alert.
    RestartLater,
    // ---- what comes back (tests send these for the back end) ----
    Done(Box<Done>),
    /// A busy toast's time is up (stores.js: 5 s, or its own).
    ToastOut(ToastId),
    /// The six-hourly check (src-tauri `background_update_loop`).
    CheckUpdates,
    /// …and its count (`None`: notifications are off in Settings).
    Checked(Option<usize>),
    /// A second while the window is closed and work goes on.
    Linger,
}

/// For you's installs (`installPick`, `install`, `installAllMissing`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForYouJob {
    Pick {
        pkg: String,
        name: String,
    },
    Manifest {
        name: String,
    },
    Missing {
        names: Vec<String>,
        aur_left: usize,
    },
    /// An AppImage of a pick or of the manifest ("… again"); `id` is held in
    /// `ops.starting` until it is over (one transaction per AppImage).
    AppImage {
        id: String,
        pick: bool,
        name: String,
        again: bool,
    },
}

/// Where a For you install is: the pending updates read, the system brought
/// up to date first, the install itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Pending,
    Upgraded,
    Installed,
}

/// Where a system upgrade is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Repo,
    Aur,
}

/// A transaction's answer, with what its flow needs to finish.
#[derive(Debug, Clone)]
pub enum Done {
    /// A package installed or removed (cards, the app page, Installed).
    Package {
        pkg: String,
        /// The success toast.
        ok: String,
        remove: bool,
        result: Result<Value, String>,
        then: Then,
    },
    AppImage {
        id: String,
        ok: String,
        remove: bool,
        result: Result<Value, String>,
        then: Then,
    },
    Eep {
        verb: EepVerb,
        apps: Vec<EepApp>,
        result: Result<Value, String>,
        then: Then,
    },
    ForYou {
        job: ForYouJob,
        step: Step,
        result: Result<Value, String>,
        then: Then,
    },
    Fixed {
        app: String,
        key: String,
        result: Result<Value, String>,
        then: Then,
    },
    Dismissed {
        result: Result<Value, String>,
        then: Then,
    },
    Upgrade {
        stage: Stage,
        aur: bool,
        result: Result<Value, String>,
        then: Then,
    },
    RestartState(Result<Value, String>),
    /// One of Updates' desktop steps.
    Desktop {
        step: DesktopStep,
        result: Result<Value, String>,
        then: Then,
    },
    /// pacman-contrib installed (or not).
    Contrib {
        result: Result<Value, String>,
        then: Then,
    },
    /// A page's own transaction: the answer goes back to the page.
    Page {
        to: Back,
        result: Result<Value, String>,
    },
    Restarted {
        kind: String,
        /// From the dialog (it says "Restarting the shell…").
        dialog: bool,
        result: Result<Value, String>,
    },
}

/// Updates' desktop steps (Updates.svelte `updateDesktop`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopStep {
    FirstParty { pkg: String, latest: String },
    Ewe,
    Terminal,
}

/// Where a page's own transaction answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    /// `AurMsg::Built(pkg, ..)`.
    AurBuilt(String),
    /// `AurMsg::LocalInstalled`.
    File,
    /// `WizardMsg::Installed`.
    LocalAppImage,
    /// `plugins::Msg::Ran { ok, .. }` for plugin `id`.
    Plugin { id: String, ok: Option<String> },
    /// `settings::Msg::FuseDone`.
    Fuse2,
}

impl Back {
    fn message(self, result: Result<Value, String>) -> Message {
        use crate::view::aur::AurMsg;
        use crate::view::wizard::WizardMsg;
        // the core's words: a pacman / makepkg log, eep's or ewe-plugin's answer
        let text = |r: Result<Value, String>| {
            r.map(|v| match v {
                Value::String(s) => s,
                Value::Null => String::new(),
                v => v.to_string(),
            })
        };
        match self {
            Back::AurBuilt(pkg) => Message::Aur(AurMsg::Built(pkg, text(result))),
            Back::File => Message::Aur(AurMsg::LocalInstalled(text(result))),
            Back::LocalAppImage => Message::Wizard(WizardMsg::Installed(result.map(|_| ()))),
            Back::Plugin { ok, .. } => Message::Plugins(crate::model::plugins::Msg::Ran {
                ok,
                result: text(result),
            }),
            Back::Fuse2 => Message::Prefs(crate::model::settings::Msg::FuseDone(text(result))),
        }
    }
}

/// The dialog over the window.
#[derive(Debug, Clone)]
pub enum Dialog {
    /// pacman's "Remove Y?" (ConflictDialog): the upgrade waits for it.
    Conflict {
        conflicts: Vec<pacman::Conflict>,
        aur: bool,
        then: Then,
    },
    /// RestartDialog: what `store.restart_need` says, once.
    Restart,
}

/// The ops' own state.
#[derive(Debug, Default)]
pub struct Ops {
    pub dialog: Option<Dialog>,
    /// For you brought the system up to date this session (`ensureCurrent`).
    pub current: bool,
    /// Transactions asked for and not answered whose busy state the store
    /// does not show yet: an AppImage's id (install, update: no
    /// `install-progress` until its release resolved), `plugin:<id>`. A
    /// second press waits.
    pub starting: HashSet<String>,
    /// Transactions running (`job()` to its `Done`): the process stays
    /// windowless until it is 0 (with nothing else at work, [`may_exit`]).
    pub inflight: usize,
    /// A restart need came while another dialog was open (the conflict
    /// dialog): its dialog shows when the upgrade ends.
    pub restart_queued: bool,
    /// The update check's last count (it notifies only when it moves).
    pub last_count: Option<usize>,
    /// The window is closed.
    pub windowless: bool,
    /// …and a transaction goes on: the process stays until it is done.
    pub lingering: bool,
    /// The last toast's words (`**bold**` and all: a test reads them whole).
    pub said: String,
    /// What the pages asked for lately, oldest first (the last 32: tests, a
    /// bug report) — "remove_package yt-dlp", "eep Update firefox,libreoffice".
    pub asked: Vec<String>,
}

impl Ops {
    /// What was asked for since the last look (tests).
    pub fn take_asked(&mut self) -> Vec<String> {
        std::mem::take(&mut self.asked)
    }
}

/// One transaction: what komble-core runs, or the stand-in answers.
#[derive(Debug, Clone)]
pub enum Job {
    /// A repository package, or ewe's own (`ewe`: from its GitHub release).
    InstallPackage {
        pkg: String,
        ewe: bool,
    },
    InstallPackages(Vec<String>),
    RemovePackage(String),
    InstallAppImage(Box<Item>),
    RemoveAppImage(String),
    UpdateAppImage(String),
    Eep(EepVerb, Vec<String>),
    /// How many repository updates wait (For you's `ensureCurrent`).
    PendingUpdates,
    SystemUpgrade {
        accept: bool,
    },
    AurUpgrade,
    RestartState,
    RestartAction(String),
    FixNeed(String),
    DismissPick(Option<String>),
    EweUpdate,
    EweUpdateTerminal,
    PacmanContrib,
    Fuse2,
    AurBuild {
        pkg: String,
        skip_pgp: bool,
    },
    InstallFile(String),
    InstallLocalAppImage {
        path: String,
        name: String,
        version: String,
    },
    InstallPlugin(String),
}

/// What a transaction takes from Settings (settings.json, read at the start
/// and on Save: `app.prefs.saved`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Knobs {
    pub token: Option<String>,
    /// Where AppImages go (`appimageDir`; none: the default).
    pub dir: Option<String>,
    /// Settings' read has not landed yet: the job reads settings.json itself.
    pub from_file: bool,
}

const NO_RELEASE: &str =
    "No installable release found for this app. Try its download page instead.";
const PASSWORD: &str = "You may be asked for your password…";
/// The one-click fixes' packages (their busy mark in `store.busy_pkgs`).
const FUSE2: &str = "fuse2";
const CONTRIB: &str = "pacman-contrib";

impl Op {
    /// What a page asked for, as the journal (`Ops::asked`) says it; `None`
    /// for the ops' own messages.
    fn label(&self) -> Option<String> {
        let eep = |verb: &EepVerb, apps: &[EepApp]| {
            let ids: Vec<&str> = apps.iter().map(|a| a.eep.as_str()).collect();
            format!("eep {verb:?} {}", ids.join(","))
        };
        Some(match self {
            Op::Install(i) | Op::InstallCurated(i) => format!("install {}", i.id),
            Op::Update(i) => format!("update {}", i.id),
            Op::Remove(i) => format!("remove {}", i.id),
            Op::Review(p) => format!("review {p}"),
            Op::InstallPick(p, src) => format!("install_pick {p} {src}"),
            Op::DismissPick(p) => format!("dismiss_pick {}", p.as_deref().unwrap_or("*")),
            Op::InstallMissing => "install_missing".into(),
            Op::InstallManifest(n) => format!("install_manifest {n}"),
            Op::FixNeed { need, .. } => format!("fix_need {need}"),
            Op::Eep(verb, apps) => eep(verb, apps),
            Op::RemovePackage { pkg, .. } => format!("remove_package {pkg}"),
            Op::RemoveAppImage { id, .. } => format!("remove_appimage {id}"),
            Op::UpdateAppImage { id, .. } => format!("update_appimage {id}"),
            Op::UpgradeSystem { repo, aur } => format!("upgrade_system repo={repo} aur={aur}"),
            Op::RestartState => "restart_state".into(),
            Op::Restart(kind) => format!("restart {kind}"),
            Op::InstallFirstParty { pkg, .. } => format!("install_first_party {pkg}"),
            Op::UpdateEwe => "update_ewe".into(),
            Op::UpdateEweInTerminal => "update_ewe_in_terminal".into(),
            Op::InstallPacmanContrib => "install_pacman_contrib".into(),
            Op::InstallFuse2 => "install_fuse2".into(),
            Op::AurBuild { pkg, skip_pgp } => format!("aur_build {pkg} skip_pgp={skip_pgp}"),
            Op::InstallFile(path) => format!("install_file {path}"),
            Op::InstallLocalAppImage { path, .. } => format!("install_local_appimage {path}"),
            Op::InstallPlugin { id, .. } => format!("install_plugin {id}"),
            Op::PokeShell
            | Op::Then(..)
            | Op::Send(_)
            | Op::RelaunchFailed(_)
            | Op::Conflict(_)
            | Op::RestartNow
            | Op::RestartLater
            | Op::Done(_)
            | Op::ToastOut(_)
            | Op::CheckUpdates
            | Op::Checked(_)
            | Op::Linger => return None,
        })
    }
}

fn finish(then: Then) -> Task<Message> {
    then.map_or_else(Task::none, |m| Task::done(*m))
}

fn done(d: Done) -> Message {
    Message::Ops(Op::Done(Box::new(d)))
}

/// "s" when `n` is not one.
fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The tones of stores.js `toast(message, type, ms)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    Info,
    Success,
    Warning,
    Error,
}

impl Komble {
    /// stores.js `toast()`: one at a time (a new one replaces it), with the
    /// close button; 5 s, 8 s for a failure, or `ms`. An info line ending in
    /// "…" is something still going on: a spinner instead of the icon.
    pub fn say(&mut self, words: impl Into<String>, tone: Say, ms: Option<u64>) -> Task<Message> {
        let words = words.into();
        self.ops.said = words.clone();
        let ms = ms.unwrap_or(if tone == Say::Error { 8000 } else { 5000 });
        let ongoing = tone == Say::Info && words.trim_end().ends_with('…');
        let t = toast(words).close_button(true);
        let t = match tone {
            Say::Info => t.icon(glyph("info")),
            Say::Success => t.icon(glyph("success")).tone(Tone::Success),
            Say::Warning => t.icon(glyph("warning")).tone(Tone::Warning),
            Say::Error => t.icon(glyph("alert")).tone(Tone::Danger),
        };
        if !ongoing {
            self.toasts.push(t.timeout(Duration::from_millis(ms)));
            return Task::none();
        }
        // libewe's busy toast waits until it is replaced; the page's went
        // after its time like any other
        let id = self.toasts.push(t.busy());
        Task::future(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Message::Ops(Op::ToastOut(id))
        })
    }

    /// Run an op (a button's, or one a page's `update` chains).
    pub fn op(&mut self, op: Op) -> Task<Message> {
        self.run(op, None)
    }

    fn run(&mut self, op: Op, then: Then) -> Task<Message> {
        if let Some(l) = op.label() {
            let asked = &mut self.ops.asked;
            asked.push(l);
            if asked.len() > 32 {
                asked.remove(0);
            }
        }
        match op {
            Op::Then(op, m) => {
                // chained inside a chained op: both, its own message first
                let next = match then {
                    None => m,
                    Some(outer) => Box::new(Message::Ops(Op::Send(vec![*m, *outer]))),
                };
                self.run(*op, Some(next))
            }
            Op::Send(msgs) => msgs
                .into_iter()
                .fold(Task::none(), |t, m| t.chain(Task::done(m))),
            Op::RelaunchFailed(e) => Task::batch([
                self.say(format!("Couldn’t relaunch Komble: {e}"), Say::Error, None),
                finish(then),
            ]),
            Op::Install(item) => self.install(*item, false, then),
            Op::InstallCurated(item) => self.install(*item, true, then),
            Op::Update(item) => {
                let live = self.store.live(&item).clone();
                if self.store.busy(&item).is_some() || !item.is_eep() {
                    return finish(then);
                }
                self.eep_run(EepVerb::Update, vec![eep_app(&live)], then)
            }
            Op::Remove(item) => self.remove(*item, then),
            Op::Review(pkg) => {
                // For you walks the rest of the file's AUR list after it;
                // elsewhere (Discover, the app's page) the queue stays as it is
                let queue = (self.page == Page::ForYou && self.detail.is_none()).then(|| {
                    self.foryou
                        .missing()
                        .iter()
                        .filter(|a| a.aur && a.name != pkg)
                        .map(|a| a.name.clone())
                        .collect()
                });
                self.review(pkg, queue, then)
            }
            Op::InstallPick(pkg, source) => self.install_pick(pkg, source, then),
            Op::DismissPick(pkg) => self.job(Job::DismissPick(pkg), |result| Done::Dismissed {
                result,
                then,
            }),
            Op::InstallManifest(name) => self.install_manifest(name, then),
            Op::InstallMissing => self.install_missing(then),
            Op::FixNeed { need, app, key } => {
                if self.store.fixing.is_some() {
                    return finish(then);
                }
                self.store.fixing = Some(need.clone());
                self.job(Job::FixNeed(need), move |result| Done::Fixed {
                    app,
                    key,
                    result,
                    then,
                })
            }
            Op::Eep(verb, apps) => self.eep_run(verb, apps, then),
            Op::RemovePackage { pkg, name } => {
                let what = if name == pkg {
                    format!("**{pkg}**")
                } else {
                    format!("**{name}** ({pkg})")
                };
                let ok = format!("Removed **{pkg}**");
                self.remove_package(pkg, what, ok, then)
            }
            Op::RemoveAppImage { id, name } => {
                // one transaction per AppImage at a time
                if self.appimage_busy(&id) {
                    return finish(then);
                }
                self.store.removing.insert(id.clone());
                let ok = format!("Removed **{name}**");
                self.job(Job::RemoveAppImage(id.clone()), move |result| {
                    Done::AppImage {
                        id,
                        ok,
                        remove: true,
                        result,
                        then,
                    }
                })
            }
            Op::UpdateAppImage { id, name, latest } => {
                // its first install-progress comes after the registry read and
                // the release's resolve (a GitHub call): until then `starting`
                // holds it, and a second press (or Update all) waits
                if self.appimage_busy(&id) {
                    return finish(then);
                }
                self.ops.starting.insert(id.clone());
                let ok = format!("Updated **{name}** to {latest}");
                self.job(Job::UpdateAppImage(id.clone()), move |result| {
                    Done::AppImage {
                        id,
                        ok,
                        remove: false,
                        result,
                        then,
                    }
                })
            }
            Op::UpgradeSystem { repo, aur } => {
                if self.store.upgrading {
                    return finish(then);
                }
                self.upgrade(repo, aur, then)
            }
            Op::RestartState => Task::batch([
                self.job(Job::RestartState, Done::RestartState),
                finish(then),
            ]),
            Op::Restart(kind) => self.restart(kind, false, then),
            Op::PokeShell => {
                let poke = match self.backend {
                    Backend::Real(_) => {
                        ewe::desktop::blocking(komble_core::de::poke_shell_updates).discard()
                    }
                    Backend::Demo(_) => Task::none(),
                };
                Task::batch([poke, finish(then)])
            }
            Op::InstallFirstParty { pkg, latest } => {
                if !self.store.busy_pkgs.insert(pkg.clone()) {
                    return finish(then);
                }
                let name = display_name(&pkg);
                let say = self.say(format!("Updating **{name}** to {latest}…"), Say::Info, None);
                let step = DesktopStep::FirstParty {
                    pkg: pkg.clone(),
                    latest,
                };
                let run = self.job(Job::InstallPackage { pkg, ewe: true }, move |result| {
                    Done::Desktop { step, result, then }
                });
                Task::batch([say, run])
            }
            Op::UpdateEwe => {
                let say = self.say("Updating the ewe desktop…", Say::Info, None);
                let run = self.job(Job::EweUpdate, move |result| Done::Desktop {
                    step: DesktopStep::Ewe,
                    result,
                    then,
                });
                Task::batch([say, run])
            }
            Op::UpdateEweInTerminal => {
                self.job(Job::EweUpdateTerminal, move |result| Done::Desktop {
                    step: DesktopStep::Terminal,
                    result,
                    then,
                })
            }
            Op::InstallPacmanContrib => {
                if !self.store.busy_pkgs.insert(CONTRIB.into()) {
                    return finish(then);
                }
                let say = self.say(
                    format!("Installing **pacman-contrib**. {PASSWORD}"),
                    Say::Info,
                    None,
                );
                let run = self.job(Job::PacmanContrib, move |result| Done::Contrib {
                    result,
                    then,
                });
                Task::batch([say, run])
            }
            Op::InstallFuse2 => {
                if !self.store.busy_pkgs.insert(FUSE2.into()) {
                    return finish(then);
                }
                self.page_job(Job::Fuse2, Back::Fuse2, then)
            }
            Op::AurBuild { pkg, skip_pgp } => self.page_job(
                Job::AurBuild {
                    pkg: pkg.clone(),
                    skip_pgp,
                },
                Back::AurBuilt(pkg),
                then,
            ),
            Op::InstallFile(path) => self.page_job(Job::InstallFile(path), Back::File, then),
            Op::InstallLocalAppImage {
                path,
                name,
                version,
            } => self.page_job(
                Job::InstallLocalAppImage {
                    path,
                    name,
                    version,
                },
                Back::LocalAppImage,
                then,
            ),
            Op::InstallPlugin { id, ok } => {
                if !self.ops.starting.insert(format!("plugin:{id}")) {
                    return finish(then);
                }
                let to = Back::Plugin { id: id.clone(), ok };
                match &self.backend {
                    // the dev mock's plugins answer from their own copy (Plugins'
                    // demo; never the real ewe-plugin: no copy, no answer but a no)
                    Backend::Demo(_) => {
                        let call = crate::model::plugins::Call::Install(id);
                        let r = match self.plugins.demo.as_mut() {
                            Some(state) => crate::model::plugins_demo::answer(state, &call),
                            None => Err("The demo has no plugins.".into()),
                        };
                        // counted like a job: its Done uncounts it
                        self.ops.inflight += 1;
                        let result = r.map(Value::String);
                        Task::batch([Task::done(done(Done::Page { to, result })), finish(then)])
                    }
                    Backend::Real(_) => self.page_job(Job::InstallPlugin(id), to, then),
                }
            }
            Op::Conflict(yes) => {
                let Some(Dialog::Conflict { aur, then, .. }) = self.ops.dialog.take() else {
                    return Task::none();
                };
                if yes {
                    self.job(Job::SystemUpgrade { accept: true }, move |result| {
                        Done::Upgrade {
                            stage: Stage::Repo,
                            aur,
                            result,
                            then,
                        }
                    })
                } else {
                    self.upgraded(Err("Update canceled. Nothing was changed.".into()), then)
                }
            }
            Op::RestartNow => match self.store.restart_need.clone() {
                Some(r) => self.restart(r.level, true, then),
                None => finish(then),
            },
            Op::RestartLater => {
                if matches!(self.ops.dialog, Some(Dialog::Restart)) {
                    self.ops.dialog = None;
                }
                finish(then)
            }
            Op::Done(d) => {
                self.ops.inflight = self.ops.inflight.saturating_sub(1);
                self.done(*d)
            }
            Op::ToastOut(id) => {
                self.toasts.dismiss(id);
                finish(then)
            }
            Op::CheckUpdates => match &self.backend {
                // Settings' notification switch and token as the file has them
                Backend::Real(ctx) if self.prefs.saved.notify_updates => {
                    Task::perform(check_updates(ctx.clone(), self.prefs.saved.token()), |n| {
                        Message::Ops(Op::Checked(Some(n)))
                    })
                }
                Backend::Real(_) => Task::done(Message::Ops(Op::Checked(None))),
                Backend::Demo(_) => Task::none(),
            },
            Op::Checked(n) => {
                let Some(n) = n else {
                    return Task::none();
                };
                let last = self.ops.last_count.replace(n);
                if n > 0 && last != Some(n) && matches!(self.backend, Backend::Real(_)) {
                    // a note nobody received is not worth a word (notify.rs)
                    return Task::future(async move {
                        let _ = notify::updates_ready(n).await;
                    })
                    .discard();
                }
                Task::none()
            }
            Op::Linger => {
                if may_exit(self, util::working()) {
                    return ewe::app::exit();
                }
                Task::none()
            }
        }
    }

    // ---- the transactions --------------------------------------------------

    /// AppCard / CuratedCard / AppDetail `install()`.
    fn install(&mut self, item: Item, curated: bool, then: Then) -> Task<Message> {
        let busy = self.store.busy(&item).is_some();
        if self.store.progress.contains_key(&item.id) || busy {
            return finish(then);
        }
        if item.is_eep() {
            let live = self.store.live(&item).clone();
            let installed = live.installed_version.is_some();
            if !live.unavailable.is_empty() || (installed && !live.update) {
                return finish(then);
            }
            let verb = if installed {
                EepVerb::Update
            } else {
                EepVerb::Install
            };
            return self.eep_run(verb, vec![eep_app(&live)], then);
        }
        let installed = if curated {
            self.store.curated_installed(&item)
        } else {
            self.store.installed(&item)
        };
        if installed {
            return finish(then);
        }
        // AUR packages build from a PKGBUILD the person reviewed, never one-click
        if item.is_aur() {
            return self.review(item.pkg.clone(), None, then);
        }
        if item.is_pkg() {
            let name = if curated {
                item.pkg.clone()
            } else {
                item.name.clone()
            };
            self.store.busy_pkgs.insert(item.pkg.clone());
            let say = self.say(
                format!("Installing **{name}**. {PASSWORD}"),
                Say::Info,
                None,
            );
            let pkg = item.pkg.clone();
            let ok = format!("Installed **{name}**");
            let job = Job::InstallPackage {
                pkg: pkg.clone(),
                ewe: item.is_ewe(),
            };
            let run = self.job(job, move |result| Done::Package {
                pkg,
                ok,
                remove: false,
                result,
                then,
            });
            return Task::batch([say, run]);
        }
        // an AppImage: its progress is the card's state (install-progress)
        if self.appimage_busy(&item.id) {
            return finish(then);
        }
        self.ops.starting.insert(item.id.clone());
        let (id, ok) = (item.id.clone(), format!("Installed **{}**", item.name));
        self.job(Job::InstallAppImage(Box::new(item)), move |result| {
            Done::AppImage {
                id,
                ok,
                remove: false,
                result,
                then,
            }
        })
    }

    /// AppDetail `remove()`: two presses; eep's apps through eep.
    fn remove(&mut self, item: Item, then: Then) -> Task<Message> {
        if let Some(d) = self.detail.as_mut() {
            if !d.confirming {
                d.confirming = true;
                return Task::batch([
                    Task::future(async {
                        tokio::time::sleep(Duration::from_secs(4)).await;
                        Message::Disarm
                    }),
                    finish(then),
                ]);
            }
            d.confirming = false;
        }
        if item.is_eep() {
            let live = self.store.live(&item).clone();
            return self.eep_run(EepVerb::Remove, vec![eep_app(&live)], then);
        }
        let name = item.name.clone();
        if item.is_pkg() {
            let ok = format!("Removed **{name}**");
            return self.remove_package(item.pkg.clone(), format!("**{name}**"), ok, then);
        }
        if self.appimage_busy(&item.id) {
            return finish(then);
        }
        // eep's (in Applications): eep asks for the password
        let say = if self
            .store
            .twin(&item)
            .is_some_and(|t| t.installed_version.is_some())
        {
            self.say(format!("Removing **{name}**. {PASSWORD}"), Say::Info, None)
        } else {
            Task::none()
        };
        self.store.removing.insert(item.id.clone());
        let (id, ok) = (item.id.clone(), format!("Removed **{name}**"));
        let run = self.job(Job::RemoveAppImage(id.clone()), move |result| {
            Done::AppImage {
                id,
                ok,
                remove: true,
                result,
                then,
            }
        });
        Task::batch([say, run])
    }

    fn remove_package(
        &mut self,
        pkg: String,
        what: String,
        ok: String,
        then: Then,
    ) -> Task<Message> {
        // one pacman run per package at a time
        if !self.store.busy_pkgs.insert(pkg.clone()) {
            return finish(then);
        }
        let say = self.say(format!("Removing {what}. {PASSWORD}"), Say::Info, None);
        let run = self.job(Job::RemovePackage(pkg.clone()), move |result| {
            Done::Package {
                pkg,
                ok,
                remove: true,
                result,
                then,
            }
        });
        Task::batch([say, run])
    }

    /// `actions.js` `eepRun`: busy while eep runs, the toasts every source
    /// has, eep's own words on a failure, the list read again after.
    pub fn eep_run(&mut self, verb: EepVerb, mut apps: Vec<EepApp>, then: Then) -> Task<Message> {
        // an app eep already works on is not asked twice
        apps.retain(|a| !self.store.eep_busy.contains_key(&format!("eep:{}", a.eep)));
        if apps.is_empty() {
            return finish(then);
        }
        let (doing, _) = verb.words();
        for a in &apps {
            self.store
                .eep_busy
                .insert(format!("eep:{}", a.eep), verb.slug().into());
        }
        let what = what(&apps);
        let words = if verb == EepVerb::Hide {
            format!("{doing} {what}…")
        } else {
            format!("{doing} {what}. {PASSWORD}")
        };
        let say = self.say(words, Say::Info, None);
        let ids = apps.iter().map(|a| a.eep.clone()).collect();
        let run = self.job(Job::Eep(verb, ids), move |result| Done::Eep {
            verb,
            apps,
            result,
            then,
        });
        Task::batch([say, run])
    }

    /// Hand an AUR package to its PKGBUILD review on the AUR page (the one
    /// review path: `view::aur::review`); `queue` is the rest of a restore's
    /// AUR list (`None` leaves the page's queue as it is).
    fn review(&mut self, pkg: String, queue: Option<Vec<String>>, then: Then) -> Task<Message> {
        let open = crate::view::aur::review(self, pkg, queue);
        Task::batch([open, finish(then)])
    }

    // ---- For you -------------------------------------------------------------

    fn install_pick(&mut self, pkg: String, source: String, then: Then) -> Task<Message> {
        self.foryou.install_error.clear();
        let rows = pick_rows(&self.store.picks);
        let row = rows.iter().find(|r| r.pkg == pkg).cloned();
        if source == "aur" {
            // the review gate, as everywhere; the other AUR picks queue behind it
            let queue = rows
                .iter()
                .filter(|r| r.source == "aur" && r.pkg != pkg)
                .map(|r| r.pkg.clone())
                .collect();
            return self.review(pkg, Some(queue), then);
        }
        let name = row.as_ref().map_or_else(|| pkg.clone(), |r| r.name.clone());
        self.foryou.busy = pkg.clone();
        if source == "appimage" {
            let Some(item) = row.and_then(|r| r.item) else {
                self.foryou.busy.clear();
                self.page = Page::Discover;
                let say = self.say(
                    format!("Search for “{name}” in Discover to install it."),
                    Say::Info,
                    Some(5000),
                );
                return Task::batch([say, finish(then)]);
            };
            if self.appimage_busy(&item.id) {
                // Discover (or the app page) is at it already
                self.foryou.busy.clear();
                return finish(then);
            }
            self.ops.starting.insert(item.id.clone());
            self.foryou.install_note = format!("Installing {name}…");
            let job = ForYouJob::AppImage {
                id: item.id.clone(),
                pick: true,
                name,
                again: false,
            };
            return self.foryou_job(
                Job::InstallAppImage(Box::new(item)),
                job,
                Step::Installed,
                then,
            );
        }
        self.ensure_current(ForYouJob::Pick { pkg, name }, then)
    }

    fn install_manifest(&mut self, name: String, then: Then) -> Task<Message> {
        self.foryou.install_error.clear();
        let Some(a) = self
            .foryou
            .manifest
            .iter()
            .flatten()
            .find(|a| a.name == name)
            .cloned()
        else {
            return finish(then);
        };
        if a.appimage {
            let Some(github) = a.github.clone() else {
                // no release source in the manifest (a local .AppImage
                // install): Discover is the only road back
                self.page = Page::Discover;
                let say = self.say(
                    format!("Search for “{name}” in Discover to install it again."),
                    Say::Info,
                    Some(5000),
                );
                return Task::batch([say, finish(then)]);
            };
            self.foryou.busy = name.clone();
            let item = Item::from_catalog(CatalogItem {
                id: a.id.clone(),
                name: name.clone(),
                description: None,
                categories: Vec::new(),
                authors: Vec::new(),
                license: None,
                github: Some(github),
                download: None,
                icon: None,
                screenshots: Vec::new(),
                source: String::new(),
            });
            if self.appimage_busy(&item.id) {
                self.foryou.busy.clear();
                return finish(then);
            }
            self.ops.starting.insert(item.id.clone());
            let job = ForYouJob::AppImage {
                id: item.id.clone(),
                pick: false,
                name,
                again: true,
            };
            return self.foryou_job(
                Job::InstallAppImage(Box::new(item)),
                job,
                Step::Installed,
                then,
            );
        }
        if a.aur {
            return self.run(Op::Review(name), then);
        }
        self.foryou.busy = name.clone();
        self.ensure_current(ForYouJob::Manifest { name }, then)
    }

    fn install_missing(&mut self, then: Then) -> Task<Message> {
        self.foryou.install_error.clear();
        let missing = self.foryou.missing();
        let names: Vec<String> = missing
            .iter()
            .filter(|a| !a.aur && !a.appimage)
            .map(|a| a.name.clone())
            .collect();
        let aur_left = missing.iter().filter(|a| a.aur).count();
        if names.is_empty() {
            return Task::batch([self.aur_left(aur_left), finish(then)]);
        }
        self.foryou.busy = "*".into();
        self.ensure_current(ForYouJob::Missing { names, aur_left }, then)
    }

    fn aur_left(&mut self, n: usize) -> Task<Message> {
        if n == 0 {
            return Task::none();
        }
        self.say(
            format!(
                "{n} AUR package{} left. “Review AUR apps” walks you through each PKGBUILD.",
                s(n)
            ),
            Say::Info,
            Some(6000),
        )
    }

    /// ForYou `ensureCurrent`: a fresh install carries its install day's
    /// databases, so the full upgrade comes first — one prompt, once a session.
    fn ensure_current(&mut self, job: ForYouJob, then: Then) -> Task<Message> {
        if self.ops.current {
            return self.foryou_install(job, then);
        }
        self.foryou_job(Job::PendingUpdates, job, Step::Pending, then)
    }

    fn foryou_job(&mut self, j: Job, job: ForYouJob, step: Step, then: Then) -> Task<Message> {
        self.job(j, move |result| Done::ForYou {
            job,
            step,
            result,
            then,
        })
    }

    fn foryou_install(&mut self, job: ForYouJob, then: Then) -> Task<Message> {
        let (note, j) = match &job {
            ForYouJob::Pick { pkg, name } => (
                format!("Installing {name}. {PASSWORD}"),
                Job::InstallPackage {
                    pkg: pkg.clone(),
                    ewe: false,
                },
            ),
            ForYouJob::Manifest { name } => (
                format!("Installing {name}. {PASSWORD}"),
                Job::InstallPackage {
                    pkg: name.clone(),
                    ewe: false,
                },
            ),
            ForYouJob::Missing { names, .. } => (
                format!(
                    "Installing {} app{} from the repositories in one go. {PASSWORD}",
                    names.len(),
                    s(names.len())
                ),
                Job::InstallPackages(names.clone()),
            ),
            ForYouJob::AppImage { .. } => return finish(then),
        };
        self.foryou.install_note = note;
        self.foryou_job(j, job, Step::Installed, then)
    }

    fn foryou_done(
        &mut self,
        job: ForYouJob,
        step: Step,
        result: Result<Value, String>,
        then: Then,
    ) -> Task<Message> {
        if let ForYouJob::AppImage { id, .. } = &job {
            self.ops.starting.remove(id);
        }
        match step {
            Step::Pending => {
                let n = result.ok().and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if n == 0 {
                    self.ops.current = true;
                    return self.foryou_install(job, then);
                }
                let note = format!(
                    "Updating the system first ({n} update{} pending), so pacman can fetch the apps. {PASSWORD}",
                    s(n)
                );
                self.foryou.install_note = note.clone();
                let say = self.say(note, Say::Info, Some(6000));
                let run = self.foryou_job(
                    Job::SystemUpgrade { accept: false },
                    job,
                    Step::Upgraded,
                    then,
                );
                Task::batch([say, run])
            }
            Step::Upgraded => match result {
                Ok(_) => {
                    self.ops.current = true;
                    let refresh = self.refresh_installed();
                    Task::batch([refresh, self.foryou_install(job, then)])
                }
                Err(e) => self.foryou_failed(job, e, then),
            },
            Step::Installed => match result {
                Err(e) => self.foryou_failed(job, e, then),
                Ok(_) => {
                    let words = match &job {
                        ForYouJob::Pick { name, .. } | ForYouJob::Manifest { name } => {
                            format!("Installed **{name}**")
                        }
                        ForYouJob::Missing { names, .. } => {
                            format!("Installed {} app{}", names.len(), s(names.len()))
                        }
                        ForYouJob::AppImage { name, again, .. } => {
                            format!("Installed **{name}**{}", if *again { " again" } else { "" })
                        }
                    };
                    let say = self.say(words, Say::Success, None);
                    // what the file lists as missing is here now
                    let here: Vec<String> = match &job {
                        ForYouJob::Manifest { name } => vec![name.clone()],
                        ForYouJob::Missing { names, .. } => names.clone(),
                        ForYouJob::AppImage {
                            pick: false, name, ..
                        } => vec![name.clone()],
                        _ => Vec::new(),
                    };
                    for a in self.foryou.manifest.iter_mut().flatten() {
                        if here.contains(&a.name) {
                            a.installed = true;
                        }
                    }
                    let refresh = self.refresh_installed();
                    let after = self.foryou_after(&job, then);
                    Task::batch([say, refresh, after])
                }
            },
        }
    }

    fn foryou_failed(&mut self, job: ForYouJob, e: String, then: Then) -> Task<Message> {
        self.foryou.install_error = match &job {
            ForYouJob::Pick { name, .. } | ForYouJob::Manifest { name } => format!("{name}: {e}"),
            ForYouJob::Missing { .. } => e.clone(),
            ForYouJob::AppImage {
                pick: true, name, ..
            } => format!("{name}: {e}"),
            // the manifest's AppImages said it only in the toast
            ForYouJob::AppImage { pick: false, .. } => String::new(),
        };
        let say = self.say(e, Say::Error, None);
        let after = self.foryou_after(&job, then);
        Task::batch([say, after])
    }

    /// What every For you install does at its end.
    fn foryou_after(&mut self, job: &ForYouJob, then: Then) -> Task<Message> {
        self.foryou.install_note.clear();
        self.foryou.busy.clear();
        let mut tasks = vec![];
        match job {
            // an installed pick leaves the list (and the file)
            ForYouJob::Pick { .. } | ForYouJob::AppImage { pick: true, .. } => {
                tasks.push(self.backend.picks().map(|r| Message::Reply(Box::new(r))));
            }
            ForYouJob::Missing { aur_left, .. } => tasks.push(self.aur_left(*aur_left)),
            _ => {}
        }
        tasks.push(finish(then));
        Task::batch(tasks)
    }

    // ---- Updates: the system upgrade, the restart ----------------------------

    fn upgrade(&mut self, repo: bool, aur: bool, then: Then) -> Task<Message> {
        self.store.upgrading = true;
        if repo {
            let say = self.say(
                format!("Updating system packages. {PASSWORD}"),
                Say::Info,
                None,
            );
            let run = self.job(Job::SystemUpgrade { accept: false }, move |result| {
                Done::Upgrade {
                    stage: Stage::Repo,
                    aur,
                    result,
                    then,
                }
            });
            return Task::batch([say, run]);
        }
        if aur {
            return self.rebuild_aur(then);
        }
        self.upgraded(Ok(Value::Null), then)
    }

    fn rebuild_aur(&mut self, then: Then) -> Task<Message> {
        let say = self.say(
            "Rebuilding AUR packages: clone, build, install…",
            Say::Info,
            None,
        );
        let run = self.job(Job::AurUpgrade, move |result| Done::Upgrade {
            stage: Stage::Aur,
            aur: false,
            result,
            then,
        });
        Task::batch([say, run])
    }

    /// The end of a system upgrade: one toast, the lists read again.
    fn upgraded(&mut self, r: Result<Value, String>, then: Then) -> Task<Message> {
        self.store.upgrading = false;
        // a restart need that came while the conflict dialog was open
        if std::mem::take(&mut self.ops.restart_queued) && self.ops.dialog.is_none() {
            self.ops.dialog = Some(Dialog::Restart);
        }
        let say = match r {
            Ok(_) => self.say("System updated", Say::Success, None),
            Err(e) => self.say(e, Say::Error, None),
        };
        Task::batch([say, self.refresh_installed(), finish(then)])
    }

    /// A restart need came: Updates keeps its alert, the dialog shows once.
    fn need_restart(&mut self, r: Restart) {
        self.store.restart_need = Some(r);
        match self.ops.dialog {
            None => self.ops.dialog = Some(Dialog::Restart),
            Some(Dialog::Restart) => {}
            // the conflict dialog waits for its answer (and holds the upgrade's
            // `then`): the restart dialog comes after it
            Some(Dialog::Conflict { .. }) => self.ops.restart_queued = true,
        }
    }

    fn restart(&mut self, kind: String, dialog: bool, then: Then) -> Task<Message> {
        let k = kind.clone();
        Task::batch([
            self.job(Job::RestartAction(kind), move |result| Done::Restarted {
                kind: k,
                dialog,
                result,
            }),
            finish(then),
        ])
    }

    // ---- the answers -----------------------------------------------------------

    fn done(&mut self, d: Done) -> Task<Message> {
        match d {
            Done::Package {
                pkg,
                ok,
                remove,
                result,
                then,
            } => {
                self.store.busy_pkgs.remove(&pkg);
                let say = match result {
                    Ok(_) => {
                        self.mark_package(&pkg, !remove);
                        self.say(ok, Say::Success, None)
                    }
                    Err(e) => self.say(e, Say::Error, None),
                };
                Task::batch([say, self.refresh_installed(), finish(then)])
            }
            Done::AppImage {
                id,
                ok,
                remove,
                result,
                then,
            } => {
                self.ops.starting.remove(&id);
                self.store.removing.remove(&id);
                // the done event may come before or never (a failed resolve)
                self.store.progress.remove(&id);
                let say = match result {
                    Ok(_) => {
                        if remove {
                            self.store.appimages.remove(&id);
                        } else {
                            self.store.appimages.insert(id);
                        }
                        self.say(ok, Say::Success, None)
                    }
                    Err(e) => self.say(e, Say::Error, None),
                };
                Task::batch([say, self.refresh_installed(), finish(then)])
            }
            Done::Eep {
                verb,
                apps,
                result,
                then,
            } => {
                for a in &apps {
                    self.store.eep_busy.remove(&format!("eep:{}", a.eep));
                }
                let say = match result {
                    Ok(v) => {
                        let (_, did) = verb.words();
                        let got = v.get("download").and_then(Value::as_u64).unwrap_or(0);
                        let size = if verb != EepVerb::Remove && got > 0 {
                            format!(" ({} downloaded)", format_bytes(got))
                        } else {
                            String::new()
                        };
                        self.eep_changed(verb, &apps, &v);
                        self.say(format!("{did} {}{size}", what(&apps)), Say::Success, None)
                    }
                    Err(e) => self.say(e, Say::Error, None),
                };
                let refresh = match self.backend {
                    Backend::Real(_) => {
                        self.backend.eep(false).map(|r| Message::Reply(Box::new(r)))
                    }
                    Backend::Demo(_) => Task::none(),
                };
                Task::batch([say, refresh, finish(then)])
            }
            Done::ForYou {
                job,
                step,
                result,
                then,
            } => self.foryou_done(job, step, result, then),
            Done::Fixed {
                app,
                key,
                result,
                then,
            } => {
                self.store.fixing = None;
                match result {
                    Ok(_) => {
                        let say = self.say(
                            format!("Done. Restart **{app}** to use it."),
                            Say::Success,
                            None,
                        );
                        let again = self.backend.needs(key).map(|r| Message::Reply(Box::new(r)));
                        Task::batch([say, again, finish(then)])
                    }
                    Err(e) => Task::batch([self.say(e, Say::Error, None), finish(then)]),
                }
            }
            Done::Dismissed { result, then } => {
                let say = match result {
                    Ok(_) => Task::none(),
                    Err(e) => self.say(e, Say::Error, None),
                };
                let picks = self.backend.picks().map(|r| Message::Reply(Box::new(r)));
                Task::batch([say, picks, finish(then)])
            }
            Done::Upgrade {
                stage,
                aur,
                result,
                then,
            } => match (stage, result) {
                (_, Err(e)) => self.upgraded(Err(e), then),
                (Stage::Aur, Ok(v)) => self.upgraded(Ok(v), then),
                (Stage::Repo, Ok(v)) => {
                    if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                        let conflicts = conflicts_of(&v);
                        if !conflicts.is_empty() {
                            // pacman's question, asked of the person
                            self.ops.dialog = Some(Dialog::Conflict {
                                conflicts,
                                aur,
                                then,
                            });
                            return Task::none();
                        }
                        let e = v
                            .get("error")
                            .and_then(Value::as_str)
                            .filter(|e| !e.is_empty())
                            .unwrap_or("The update failed.")
                            .to_string();
                        return self.upgraded(Err(e), then);
                    }
                    if let Some(r) = restart_of(v.get("restart")) {
                        self.need_restart(r);
                    }
                    if aur {
                        return self.rebuild_aur(then);
                    }
                    self.upgraded(Ok(v), then)
                }
            },
            Done::RestartState(r) => {
                if let Some(r) = r.ok().and_then(|v| restart_of(Some(&v)))
                    && self.store.restart_need.is_none()
                {
                    self.need_restart(r);
                }
                Task::none()
            }
            Done::Desktop { step, result, then } => {
                if let DesktopStep::FirstParty { pkg, .. } = &step {
                    self.store.busy_pkgs.remove(pkg);
                }
                let failed = |needs_terminal: bool| {
                    Task::done(Message::Updates(crate::model::updates::Msg::DesktopFailed(
                        needs_terminal,
                    )))
                };
                let said = match (step, result) {
                    (DesktopStep::FirstParty { pkg, latest }, Ok(_)) => self.say(
                        format!("Updated **{}** to {latest}", display_name(&pkg)),
                        Say::Success,
                        None,
                    ),
                    (DesktopStep::Ewe, Ok(_)) => self.say(
                        "Updated the ewe desktop. The shell restarts by itself.",
                        Say::Success,
                        None,
                    ),
                    (DesktopStep::Terminal, Ok(_)) => self.say(
                        "Continuing in the terminal. This list refreshes on the next check.",
                        Say::Info,
                        Some(6000),
                    ),
                    (DesktopStep::Ewe, Err(e)) if e == "needs-terminal" => Task::batch([
                        self.say(
                            "The desktop update needs a terminal for sudo. Use “Update in a terminal”.",
                            Say::Warning,
                            Some(7000),
                        ),
                        failed(true),
                    ]),
                    (DesktopStep::Terminal, Err(e)) => self.say(e, Say::Error, None),
                    (_, Err(e)) => Task::batch([self.say(e, Say::Error, None), failed(false)]),
                };
                // the failure's message goes before the run's next step
                said.chain(finish(then))
            }
            Done::Contrib { result, then } => {
                self.store.busy_pkgs.remove(CONTRIB);
                let said = match result {
                    Ok(_) => self.say(
                        "Installed **pacman-contrib**. Checking for system updates…",
                        Say::Info,
                        None,
                    ),
                    Err(e) => self.say(e, Say::Error, None),
                };
                Task::batch([said, finish(then)])
            }
            Done::Page { to, result } => {
                match &to {
                    Back::Fuse2 => {
                        self.store.busy_pkgs.remove(FUSE2);
                    }
                    Back::Plugin { id, .. } => {
                        self.ops.starting.remove(&format!("plugin:{id}"));
                    }
                    _ => {}
                }
                Task::done(to.message(result))
            }
            Done::Restarted {
                kind,
                dialog,
                result,
            } => match result {
                Ok(again) => {
                    if dialog && matches!(self.ops.dialog, Some(Dialog::Restart)) {
                        self.ops.dialog = None;
                    }
                    if again.as_bool() == Some(true) {
                        return self.relaunch();
                    }
                    if kind == "shell" {
                        self.store.restart_need = None;
                        if dialog {
                            return self.say("Restarting the shell…", Say::Info, None);
                        }
                    }
                    Task::none()
                }
                Err(e) => self.say(e, Say::Error, None),
            },
        }
    }

    /// A package came or went: the card and the app page say so at once
    /// (AppCard's `item.installed = …`); the lists read again confirm it.
    fn mark_package(&mut self, pkg: &str, installed: bool) {
        for i in &mut self.discover.pkg_results {
            if i.pkg == pkg {
                i.installed = installed;
            }
        }
        if let Some(d) = self.detail.as_mut().filter(|d| d.item.pkg == pkg) {
            d.item.installed = installed;
        }
        if installed {
            self.store.installed_names.insert(pkg.to_string());
        } else {
            self.store.installed_names.remove(pkg);
            self.store.tracked.remove(pkg);
        }
    }

    /// What eep said it changed, on the cards at once (`eep available`
    /// read again confirms it).
    fn eep_changed(&mut self, verb: EepVerb, apps: &[EepApp], v: &Value) {
        let changed: Vec<(String, String)> = v
            .get("apps")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|x| {
                        let s =
                            |k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                        (s("id"), s("version"))
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                apps.iter()
                    .map(|a| (a.eep.clone(), String::new()))
                    .collect()
            });
        for (id, version) in changed {
            let Some(a) = self.store.eep_apps.iter_mut().find(|a| a.eep == id) else {
                continue;
            };
            if matches!(verb, EepVerb::Remove | EepVerb::Hide) {
                a.installed_version = None;
            } else {
                let v = if version.is_empty() {
                    a.version.clone()
                } else {
                    version
                };
                a.installed_version = Some(v);
                a.update = false;
            }
        }
    }

    /// App.svelte `refreshInstalled` / `refreshPkgs`. The demo's lists never
    /// move, so a stand-in transaction leaves what it marked.
    fn refresh_installed(&self) -> Task<Message> {
        match self.backend {
            Backend::Real(_) => self
                .backend
                .installed()
                .map(|r| Message::Reply(Box::new(r))),
            Backend::Demo(_) => Task::none(),
        }
    }

    /// Restart Komble ("komble": the core said so): the new binary in place
    /// of this process, on the Updates page, once no work is in flight.
    fn relaunch(&mut self) -> Task<Message> {
        if !matches!(self.backend, Backend::Real(_)) {
            return Task::none();
        }
        Task::future(async {
            while util::working() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        })
        .then(|()| ewe::desktop::blocking(|| relaunch_now().to_string()))
        .map(|e| Message::Ops(Op::RelaunchFailed(e)))
    }

    /// A page's own transaction: its answer goes back to the page.
    fn page_job(&mut self, job: Job, to: Back, then: Then) -> Task<Message> {
        Task::batch([
            self.job(job, move |result| Done::Page { to, result }),
            finish(then),
        ])
    }

    /// Run a transaction: komble-core in a task, or the stand-in.
    fn job(
        &mut self,
        job: Job,
        then: impl FnOnce(Result<Value, String>) -> Done + Send + 'static,
    ) -> Task<Message> {
        // counted until its Done: a windowless Komble waits for it
        self.ops.inflight += 1;
        match &self.backend {
            Backend::Real(ctx) => {
                let knobs = self.knobs();
                Task::perform(real(ctx.clone(), job, knobs), move |r| done(then(r)))
            }
            Backend::Demo(d) => {
                let d = d.clone();
                Task::run(
                    ewe::iced::stream::channel(16, async move |mut out: Sender<Message>| {
                        // a stand-in transaction keeps the process like a real one
                        let _working = util::Working::begin();
                        let r = fake(&d, &job, &mut out).await;
                        let _ = out.send(done(then(r))).await;
                    }),
                    |m| m,
                )
            }
        }
    }
}

impl Komble {
    /// An AppImage with a transaction in flight: asked for (`starting`),
    /// downloading or integrating (`progress`), being removed (`removing`).
    pub fn appimage_busy(&self, id: &str) -> bool {
        self.ops.starting.contains(id)
            || self.store.progress.contains_key(id)
            || self.store.removing.contains(id)
    }

    /// What a transaction takes from Settings: what settings.json holds once
    /// Settings read it at the start; until then the job reads the file
    /// itself (a transaction started in the first instant still gets the
    /// person's AppImage folder and token).
    pub fn knobs(&self) -> Knobs {
        if !self.prefs.loaded {
            return Knobs {
                from_file: true,
                ..Knobs::default()
            };
        }
        let saved = &self.prefs.saved;
        Knobs {
            token: saved.token(),
            dir: Some(saved.appimage_dir.clone()).filter(|d| !d.trim().is_empty()),
            from_file: false,
        }
    }
}

/// Whether a windowless Komble may quit now: no transaction running
/// (`working`: komble-core's own count; `ops.inflight`: from `job()` to its
/// `Done`, which covers a job not yet polled) and no page in the middle of a
/// run whose next step is still to come (Updates' queue, For you's install,
/// a system upgrade, a build, the wizard, a plugin command, a fix).
pub fn may_exit(app: &Komble, working: bool) -> bool {
    app.ops.windowless
        && !working
        && app.ops.inflight == 0
        && !app.updates.running()
        && app.foryou.busy.is_empty()
        && !app.store.upgrading
        && app.store.fixing.is_none()
        && !app.aur.building
        && !app.aur.installing_local
        && !app.wizard.as_ref().is_some_and(|w| !w.can_close())
        && app.plugins.busy.is_empty()
}

/// "**Name**", or "3 apps".
fn what(apps: &[EepApp]) -> String {
    if apps.len() == 1 {
        format!("**{}**", apps[0].name)
    } else {
        format!("{} apps", apps.len())
    }
}

fn eep_app(item: &Item) -> EepApp {
    EepApp {
        eep: item.eep.clone(),
        name: item.name.clone(),
    }
}

fn conflicts_of(v: &Value) -> Vec<pacman::Conflict> {
    v.get("conflicts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| {
                    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                    pacman::Conflict {
                        keep: s("keep"),
                        remove: s("remove"),
                        reason: s("reason"),
                    }
                })
                .filter(|c| !c.remove.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn restart_of(v: Option<&Value>) -> Option<Restart> {
    let v = v?;
    let list = |k: &str| {
        v.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let need = pacman::RestartNeed {
        level: v
            .get("level")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        reasons: list("reasons"),
        packages: list("packages"),
    };
    Restart::of(&need)
}

// ---- komble-core ------------------------------------------------------------------

async fn real(ctx: Ctx, job: Job, knobs: Knobs) -> Result<Value, String> {
    let log = |r: Result<String, String>| r.map(Value::String);
    let Knobs { token, dir, .. } = if knobs.from_file {
        // Settings' read has not landed: settings.json, off this thread
        let c = ctx.clone();
        let p = tokio::task::spawn_blocking(move || crate::model::settings::read(&c))
            .await
            .unwrap_or_default();
        Knobs {
            token: p.token(),
            dir: Some(p.appimage_dir).filter(|d| !d.trim().is_empty()),
            from_file: false,
        }
    } else {
        knobs
    };
    match job {
        Job::InstallPackage { pkg, ewe: false } => log(pacman::install_package(ctx, pkg).await),
        Job::InstallPackage { pkg, ewe: true } => {
            log(first_party::install_first_party(ctx, pkg, token).await)
        }
        Job::InstallPackages(p) => log(pacman::install_packages(ctx, p).await),
        Job::RemovePackage(p) => log(pacman::remove_package(ctx, p).await),
        Job::InstallAppImage(item) => install_from_item(ctx, *item, token, dir).await,
        Job::RemoveAppImage(id) => appimage::remove_appimage(ctx, id)
            .await
            .map(|()| Value::Null),
        Job::UpdateAppImage(id) => appimage::update_appimage(ctx, id, token).await,
        Job::Eep(verb, ids) => match verb {
            EepVerb::Install => eep::eep_install(ctx, ids).await,
            EepVerb::Update => eep::eep_update(ctx, ids).await,
            EepVerb::Remove | EepVerb::Hide => eep::eep_remove(ctx, ids).await,
        },
        Job::PendingUpdates => {
            let n = pacman::list_upgradable()
                .await
                .map(|l| l.iter().filter(|u| u.source == "repo").count())
                .unwrap_or(0);
            Ok(Value::from(n))
        }
        Job::SystemUpgrade { accept } => {
            let r = if accept {
                pacman::system_upgrade_accept_removals().await
            } else {
                pacman::system_upgrade().await
            };
            r.map(|o| to_json(&o))
        }
        Job::AurUpgrade => log(pacman::aur_upgrade(ctx).await),
        Job::RestartState => Ok(to_json(&pacman::restart_state().await)),
        Job::RestartAction(kind) => pacman::restart_action(kind).await.map(Value::Bool),
        Job::FixNeed(id) => needs::fix_app_need(id).await,
        Job::DismissPick(pkg) => picks::install_picks_dismiss(pkg).await,
        Job::EweUpdate => log(first_party::ewe_update(ctx).await),
        Job::EweUpdateTerminal => first_party::ewe_update_terminal()
            .await
            .map(|()| Value::Null),
        Job::PacmanContrib => log(komble_core::system::install_pacman_contrib().await),
        Job::Fuse2 => log(komble_core::system::install_fuse2().await),
        Job::AurBuild { pkg, skip_pgp } => log(pacman::aur_install(ctx, pkg, Some(skip_pgp)).await),
        Job::InstallFile(path) => log(pacman::install_package_file(ctx, path).await),
        Job::InstallLocalAppImage {
            path,
            name,
            version,
        } => {
            let version = (!version.is_empty()).then_some(version);
            appimage::install_local_appimage(ctx, path, name, version, dir).await
        }
        Job::InstallPlugin(id) => komble_core::plugins::plugin_install(id).await,
    }
}

/// The core's answers as the page had them (they are only `Serialize`).
fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// api.js `installFromItem`: GitHub-backed apps take their release's
/// .AppImage, AM catalog apps go through their AM recipe (GitHub for most:
/// then updates are tracked too), a direct .AppImage link as it is.
async fn install_from_item(
    ctx: Ctx,
    item: Item,
    token: Option<String>,
    dir: Option<String>,
) -> Result<Value, String> {
    let (url, version, repo) = if let Some(gh) = item.github.clone() {
        let rel = catalog::resolve_release(ctx.clone(), gh.clone(), token).await?;
        let a = rel.assets.first().ok_or(NO_RELEASE)?;
        (a.url.clone(), Some(rel.version.clone()), Some(gh))
    } else if item.source == "am" {
        let r = catalog::resolve_am_app(ctx.clone(), item.id.clone(), token).await?;
        let a = r.release.assets.first().ok_or(NO_RELEASE)?;
        (
            a.url.clone(),
            Some(r.release.version.clone()),
            r.github.clone(),
        )
    } else if let Some(d) = item.download.clone().filter(|d| {
        d.split(['?', '#'])
            .next()
            .is_some_and(|p| p.to_ascii_lowercase().ends_with(".appimage"))
    }) {
        (d, None, None)
    } else {
        return Err(NO_RELEASE.into());
    };
    let req = appimage::InstallRequest {
        id: item.id,
        name: item.name,
        url,
        version,
        repo,
        icon_url: (!item.icon.is_empty()).then_some(item.icon),
        dir,
    };
    appimage::install_appimage(ctx, req).await
}

/// The six-hourly count: repository and AUR updates (`checkupdates`),
/// AppImage releases, eep's cheap count (Settings' switch is asked first).
async fn check_updates(ctx: Ctx, token: Option<String>) -> usize {
    let mut n = 0;
    if let Ok(l) = pacman::upgradable_inner().await {
        n += l.len();
    }
    if let Ok(r) = appimage::check_updates_inner(&ctx, token).await {
        n += r.updates.len();
    }
    n + eep::update_count().await
}

/// `exec` the new Komble in place of this one: the same path (a package
/// upgrade replaced the file; `/proc/self/exe` still names the old one),
/// on the Updates page. Returns only when it could not.
fn relaunch_now() -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe()
        .ok()
        .map(|p| {
            let s = p.to_string_lossy();
            PathBuf::from(s.strip_suffix(" (deleted)").unwrap_or(&s).to_string())
        })
        .filter(|p| p.is_file())
        .or_else(|| std::env::args_os().next().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("komble"));
    relaunch_command(exe).exec()
}

/// The environment variable that tells a Komble it replaced the one before
/// it (Relaunch Komble): it waits for the old one's bus name to go.
pub const RELAUNCHED: &str = "KOMBLE_RELAUNCHED";

/// `exe --updates`, marked as a relaunch.
pub fn relaunch_command(exe: PathBuf) -> std::process::Command {
    let mut c = std::process::Command::new(exe);
    c.arg("--updates").env(RELAUNCHED, "1");
    c
}

/// libewe's single-instance bus name for an app id (`app/single.rs`
/// `bus_name`: `org.ewe.<id>`, every other character `_`).
pub fn bus_name(id: &str) -> String {
    let clean: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("org.ewe.{clean}")
}

/// Ask `owned()` (is the name still owned? `None`: no bus) up to `tries`
/// times, `pause` apart, until it is free; whether it is.
pub fn wait_free(mut owned: impl FnMut() -> Option<bool>, tries: u32, pause: Duration) -> bool {
    for i in 0..tries {
        if owned() != Some(true) {
            return true;
        }
        if i + 1 < tries {
            std::thread::sleep(pause);
        }
    }
    false
}

/// The start of a relaunched Komble (main, before the app runs): `exec`
/// closed the old process's bus connection, but the bus may not have
/// dropped its name yet — claimed too early, the new process would hand its
/// arguments to the dying one and run without being the one instance. Wait
/// for the name to go (3 s at most).
pub fn after_relaunch(id: &str) {
    let name = bus_name(id);
    wait_free(
        || komble_core::rt::block_on(komble_core::de::bus_name_owned(&name)),
        30,
        // a poll of the bus, not motion: 30 × 100 ms = 3 s at most
        Duration::from_millis(100), // ewe-lint: allow - a bus poll's pace, not motion
    );
}

// ---- the stand-in (dev-mock.html's answers) -----------------------------------------

fn progress_event(id: &str, phase: &str, done: u64, total: u64) -> Message {
    Message::Event(Event {
        name: "install-progress".into(),
        payload: json!({ "id": id, "phase": phase, "downloaded": done, "total": total }),
    })
}

/// What dev-mock.html answers for a transaction, with the events it sends:
/// six pieces of progress (a tenth of a second each here, a quarter there),
/// `Demo::fail` failing it halfway, `Demo::hold` stopping it there for a
/// `--shot`. Nothing is installed.
async fn fake(d: &Demo, job: &Job, out: &mut Sender<Message>) -> Result<Value, String> {
    // the mock's pace (its `later()` and its fetch steps), not motion
    let step = Duration::from_millis(100); // ewe-lint: allow
    let a_while = Duration::from_millis(700); // ewe-lint: allow
    let hold = || std::future::pending::<Result<Value, String>>();
    match job {
        Job::InstallAppImage(_) | Job::UpdateAppImage(_) => {
            let id = match job {
                Job::InstallAppImage(item) => item.id.clone(),
                Job::UpdateAppImage(id) => id.clone(),
                _ => String::new(),
            };
            let total = 98_566_144u64;
            if d.hold {
                let m = if id == "kdenlive" {
                    progress_event(&id, "integrating", 0, 0)
                } else {
                    progress_event(&id, "downloading", total * 42 / 100, total)
                };
                let _ = out.send(m).await;
                return hold().await;
            }
            for i in 1..=6 {
                let _ = out
                    .send(progress_event(&id, "downloading", total * i / 6, total))
                    .await;
                tokio::time::sleep(step).await;
            }
            let _ = out.send(progress_event(&id, "integrating", 0, 0)).await;
            tokio::time::sleep(step).await;
            let _ = out.send(progress_event(&id, "done", 0, 0)).await;
            if d.fail == "appimage" {
                return Err("Download failed: HTTP 404 Not Found".into());
            }
            Ok(json!({ "id": id }))
        }
        Job::Eep(verb, ids) => {
            let apps: Vec<Value> = crate::model::demo::eep_available(d)["apps"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let remove = matches!(verb, EepVerb::Remove | EepVerb::Hide);
            let total = if remove { 0 } else { 6 * ids.len() as u64 };
            let fails = d.fail == verb.slug();
            let report = async |out: &mut Sender<Message>, phase: &str, done: u64| {
                for id in ids {
                    let _ = out
                        .send(progress_event(&format!("eep:{id}"), phase, done, total))
                        .await;
                }
            };
            if d.hold {
                if total > 0 {
                    report(out, "downloading", total / 2).await;
                }
                return hold().await;
            }
            let mut done = 0;
            while done < total && !(fails && done >= total / 2) {
                done += 1;
                report(out, "downloading", done).await;
                tokio::time::sleep(step).await;
            }
            report(out, "done", done).await;
            if fails {
                return Err(if remove {
                    "taking eep's lock: Permission denied (os error 13)".into()
                } else {
                    format!("nix-store --realise of {total} paths failed (exit status: 1)")
                });
            }
            let of = |id: &str| apps.iter().find(|a| a["id"] == id);
            let download: u64 = ids
                .iter()
                .filter_map(|id| of(id))
                .map(|a| {
                    let n = a["download"].as_u64().unwrap_or(0);
                    match verb {
                        EepVerb::Install => n,
                        EepVerb::Update => n / 10,
                        _ => 0,
                    }
                })
                .sum();
            let changed: Vec<Value> = ids
                .iter()
                .map(|id| {
                    let v = if remove {
                        ""
                    } else {
                        of(id).and_then(|a| a["version"].as_str()).unwrap_or("")
                    };
                    json!({ "id": id, "version": v })
                })
                .collect();
            Ok(
                json!({ "download": download, "downloadFull": download, "seconds": 2.4, "apps": changed }),
            )
        }
        Job::InstallPackage { pkg, .. } | Job::RemovePackage(pkg) => {
            if d.hold {
                return hold().await;
            }
            tokio::time::sleep(a_while).await;
            if d.fail == "package" {
                return Err(format!("error: target not found: {pkg}"));
            }
            Ok(Value::String(String::new()))
        }
        Job::InstallPackages(names) => {
            if d.hold {
                return hold().await;
            }
            tokio::time::sleep(a_while).await;
            if d.fail == "package" {
                return Err(format!("error: target not found: {}", names.join(", ")));
            }
            Ok(Value::String(String::new()))
        }
        Job::RemoveAppImage(_) | Job::AurUpgrade => {
            tokio::time::sleep(a_while).await;
            Ok(Value::Null)
        }
        Job::FixNeed(_) => {
            if d.hold {
                return hold().await;
            }
            tokio::time::sleep(a_while).await;
            Ok(json!({ "ok": true }))
        }
        // the demo's system is current: For you installs at once
        Job::PendingUpdates => Ok(Value::from(0)),
        Job::SystemUpgrade { accept } => {
            if d.conflict && !accept {
                return Ok(
                    json!({ "ok": false, "log": "", "error": "unresolvable package conflicts detected",
                    "conflicts": [
                        { "remove": "jack2", "keep": "pipewire-jack", "reason": "in conflict" },
                        { "remove": "iptables", "keep": "iptables-nft", "reason": "replaced" }
                    ], "restart": { "level": "none", "reasons": [], "packages": [] } }),
                );
            }
            tokio::time::sleep(a_while).await;
            Ok(
                json!({ "ok": true, "log": "", "conflicts": [], "error": "", "restart": demo_restart(d) }),
            )
        }
        Job::RestartState => Ok(demo_restart(d)),
        // the stand-in never restarts anything
        Job::RestartAction(_) => Ok(Value::Bool(false)),
        Job::DismissPick(_) => Ok(json!({ "ok": true })),
        Job::EweUpdate
        | Job::PacmanContrib
        | Job::Fuse2
        | Job::AurBuild { .. }
        | Job::InstallFile(_)
        | Job::InstallLocalAppImage { .. } => {
            if d.hold {
                return hold().await;
            }
            tokio::time::sleep(a_while).await;
            Ok(Value::String(String::new()))
        }
        // nothing to wait for: the terminal takes it from here
        Job::EweUpdateTerminal => Ok(Value::Null),
        // the dev mock's plugins answer from Plugins' own copy (Op::InstallPlugin)
        Job::InstallPlugin(_) => Ok(Value::Null),
    }
}

/// `restart_state` of the mock (`?dialog=restart`), or Komble's own.
fn demo_restart(d: &Demo) -> Value {
    match d.restart.as_str() {
        "reboot" => {
            json!({ "level": "reboot", "reasons": ["linux 7.2.6 is installed; 7.2.5 is running", "nvidia-open was rebuilt for it"], "packages": ["linux"] })
        }
        "komble" => {
            json!({ "level": "komble", "reasons": ["komble is this app"], "packages": ["komble"] })
        }
        _ => json!({ "level": "none", "reasons": [], "packages": [] }),
    }
}

// ---- the process: the window, the events, the six-hourly check ------------------------

/// What a start does besides the window (src-tauri `background_update_loop`
/// and App.svelte's `onMount`): the installed-apps manifest written into
/// ewe.conf (RFC-002: a machine that never installs anything still describes
/// itself), the AppImage run dirs made where missing, and the "Start at
/// login" entry an old version left in autostart taken away.
pub fn start(app: &Komble) -> Task<Message> {
    let Backend::Real(ctx) = &app.backend else {
        return Task::none();
    };
    let ctx = ctx.clone();
    ewe::desktop::blocking(move || {
        let home = ctx.dirs().home.clone();
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        let _ = std::fs::remove_file(config.join("autostart/Komble.desktop"));
        // the icon disk cache kept in bounds (a catalogue's worth of icons)
        crate::services::icons::prune(
            &ctx.dirs().cache.join("icons"),
            crate::services::icons::DISK_MAX,
            std::time::SystemTime::now(),
        );
        komble_core::registry::mirror_manifest(&ctx);
        appimage::ensure_run_dirs(ctx);
    })
    .discard()
}

/// The back end spoke (App.svelte's `listen`s): the progress every page reads
/// and eep's lists. `ewe-update` is Updates' (its log), `install-log` the AUR
/// page's (the build's log), `install-progress` the wizard's too (app.rs
/// hands each event to them as well).
pub fn event(app: &mut Komble, e: Event) -> Task<Message> {
    let p = &e.payload;
    let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    match e.name.as_str() {
        "install-progress" => {
            let id = text("id");
            if id.is_empty() {
                return Task::none();
            }
            if text("phase") == "done" {
                app.store.progress.remove(&id);
                return app.refresh_installed();
            }
            let n = |k: &str| p.get(k).and_then(Value::as_u64).unwrap_or(0);
            let stage = text("stage");
            app.store.progress.insert(
                id,
                Progress {
                    downloaded: n("downloaded"),
                    total: n("total"),
                    integrating: text("phase") == "integrating",
                    stage,
                },
            );
            Task::none()
        }
        // a package or an AppImage the back end installed or removed through eep
        "eep-changed" => app.backend.eep(false).map(|r| Message::Reply(Box::new(r))),
        _ => Task::none(),
    }
}

/// The window closed (`Settings::exit_on_close` is off): Komble quits,
/// unless work is in flight ([`may_exit`]: a transaction — a pacman run under
/// pkexec, a makepkg build, a download — or a run whose next step is to come).
/// Then the process stays without a window until it is done (a tick a second
/// asks again), and a second launch brings the window back.
pub fn window_closed(app: &mut Komble, core: &Core) -> Task<Message> {
    if !core.windows.is_empty() {
        return Task::none();
    }
    app.ops.windowless = true;
    if !may_exit(app, util::working()) {
        app.ops.lingering = true;
        return Task::none();
    }
    ewe::app::exit()
}

/// A second launch (`App::activate`): with no window, a new one — fresh, as
/// the Tauri build's window was (Discover, or where the launch asks); with
/// one, that one raised (the runtime raises the first window's id, which is
/// gone once the window was made again).
///
/// The new window is the runtime's: libewe opens the main window for a second
/// launch before `activate` (`Settings`' 1180 × 760, no minimum, not
/// remembered). Asking for one more here made TWO Komble windows drawing the
/// same view — every dialog in both (0.29.2 and before); `open_main_window`
/// only opens one when none is on its way.
pub fn reopen(app: &mut Komble, core: &Core) -> Task<Message> {
    if core.windows.is_empty() {
        app.ops.windowless = false;
        app.ops.lingering = false;
        app.page = Page::Discover;
        app.detail = None;
        return core.open_main_window();
    }
    match (core.window, core.windows.first()) {
        (Some(main), Some(w)) if !core.windows.iter().any(|x| x.id == main) => {
            window::gain_focus(w.id)
        }
        _ => Task::none(),
    }
}

/// What the ops listen to: a second's tick while the window is closed and
/// work goes on, and (the real back end only) the update check five
/// minutes after the start and every six hours after.
pub fn subscription(app: &Komble) -> Subscription<Message> {
    let mut subs = Vec::new();
    if app.ops.lingering {
        subs.push(ewe::iced::time::every(Duration::from_secs(1)).map(|_| Message::Ops(Op::Linger)));
    }
    if matches!(app.backend, Backend::Real(_)) {
        subs.push(Subscription::run(update_ticks).map(|()| Message::Ops(Op::CheckUpdates)));
    }
    Subscription::batch(subs)
}

fn update_ticks() -> impl ewe::iced::futures::Stream<Item = ()> {
    ewe::iced::stream::channel(1, async |mut out: Sender<()>| {
        tokio::time::sleep(Duration::from_secs(5 * 60)).await;
        loop {
            if out.send(()).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    })
}

// ---- --shot scenes ------------------------------------------------------------------------

/// The stand-in's states for the ops' `--shot` scenes.
pub fn demo_for(scene: &str, d: &mut Demo) {
    d.hold = matches!(
        scene,
        "ops-installing"
            | "ops-installing-appimage"
            | "ops-installing-repo"
            | "ops-detail-installing"
            | "ops-detail-updating"
            | "ops-detail-removing"
            | "ops-foryou-installing"
            | "ops-needs-fixing"
    );
    d.fail = match scene {
        "ops-failed" => "install",
        "ops-foryou-failed" => "package",
        _ => "",
    }
    .into();
    d.conflict = scene == "conflict";
    d.restart = match scene {
        "restart" => "reboot",
        "ops-restart-komble" => "komble",
        _ => "",
    }
    .into();
}

/// The ops' scenes, once the demo's answers are in: each runs the op a
/// person would (the stand-in answers), the way `mock-shots.sh` sets the old
/// page up.
pub fn scene(app: &mut Komble, scene: &str) -> Option<Task<Message>> {
    use crate::model::discover::Source;
    let eep = |app: &Komble, id: &str| {
        app.store
            .eep_apps
            .iter()
            .find(|a| a.eep == id)
            .cloned()
            .map(Box::new)
    };
    let am = |app: &Komble, id: &str| {
        app.store
            .catalog
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .map(Box::new)
    };
    let task = match scene {
        "ops-installing" | "ops-failed" | "ops-installed" => {
            let calculator = eep(app, "calculator")?;
            let mut t = vec![app.op(Op::Install(calculator))];
            if scene == "ops-installing" {
                let firefox = eep(app, "firefox")?;
                t.push(app.op(Op::Update(firefox)));
            }
            Task::batch(t)
        }
        "ops-installing-appimage" | "ops-detail-installing" => {
            app.discover.source = Source::AppImage;
            app.discover.refresh(&app.store);
            let zed = am(app, "zed")?;
            let mut t = vec![app.op(Op::Install(zed.clone()))];
            if scene == "ops-detail-installing" {
                t.push(Task::done(Message::Open(zed)));
            } else {
                let kdenlive = am(app, "kdenlive")?;
                t.push(app.op(Op::Install(kdenlive)));
            }
            Task::batch(t)
        }
        "ops-installing-repo" => {
            let item = Item::from_package(
                "gimp-help-en",
                "GIMP help files in English",
                "extra",
                "2.10.34-1",
                false,
            );
            Task::batch([
                Task::done(Message::Discover(crate::app::DiscoverMsg::Source(
                    Source::Pkg,
                ))),
                app.op(Op::Install(Box::new(item))),
            ])
        }
        "ops-detail-updating" | "ops-detail-confirm" | "ops-detail-removing" => {
            let firefox = eep(app, "firefox")?;
            let open = Task::done(Message::Open(firefox.clone()));
            let ops: Vec<Op> = match scene {
                "ops-detail-updating" => vec![Op::Update(firefox)],
                "ops-detail-confirm" => vec![Op::Remove(firefox)],
                _ => vec![Op::Remove(firefox.clone()), Op::Remove(firefox)],
            };
            // one after the other: the page is open before its button is pressed
            ops.into_iter()
                .fold(open, |t, o| t.chain(Task::done(Message::Ops(o))))
        }
        // Updates opened (scene_start), its check in: "Update system" pressed
        "conflict" => Task::done(Message::Updates(crate::model::updates::Msg::UpdateSystem)),
        "restart" | "ops-restart-komble" => app.op(Op::RestartState),
        "ops-foryou-installing" | "ops-foryou-failed" => {
            app.page = Page::ForYou;
            app.op(Op::InstallManifest("inkscape".into()))
        }
        "ops-needs-fixing" => {
            // the mock's Stremio Enhanced (detail-needs), its fix pressed
            let c = CatalogItem {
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
            let mut item = Item::from_catalog(c);
            item.version = "1.2.1".into();
            let fix = Op::FixNeed {
                need: "stremio-server".into(),
                app: item.name.clone(),
                key: item.id.clone(),
            };
            Task::done(Message::Open(Box::new(item))).chain(Task::done(Message::Ops(fix)))
        }
        _ => return None,
    };
    Some(task)
}
