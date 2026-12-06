//! eep apps, through the `eep` CLI (ewe's app manager). Since 2026-11-30 an
//! app eep installs lives in `/Applications`, one `<Name>.eep` folder each,
//! delivered the fastest way eep's catalog names: `arch` (a package of
//! Arch's repositories, linked into /usr by a small pacman package
//! `eep-<id>`), `appimage` or `nix`. The CLI is the single implementation —
//! it plans, fetches, asks for the password itself (polkit) and writes the
//! folder and the launcher entry; this file only runs it and hands its JSON
//! to the UI. Komble never wraps eep in its own pkexec.
//!
//! Every eep command prints ONE JSON object on stdout and exits 0; a failure
//! is `{"ok":false,"error":"…"}`. So the reply decides, never the exit
//! status. Without `eep` on PATH the source does not exist: nothing is
//! spawned and the UI shows no eep anything.
//!
//! An app of eep's catalog that Komble finds elsewhere — a repository
//! package, an AppImage — goes through eep as well, so Komble and `eep`
//! leave the machine the same way ([`Knows`]).
use crate::ctx::Ctx;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const BIN: &str = "eep";
const NO_ANSWER: &str = "eep gave no answer Komble could read";

/// Is eep on PATH? (The one check that decides whether the source shows.)
pub fn present() -> bool {
    crate::util::which(BIN)
}

/// An app id as eep's catalog has them (`firefox`, `libreoffice`). Checked
/// before it reaches the argv; the first character is never `-`, so an id
/// cannot become a flag.
fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(format!("“{id}” is not an eep app"))
    }
}

/// eep's reply: the one JSON object on stdout (the last line that is not
/// empty — eep prints it last). `ok: false` is a failure whatever the exit
/// status was; output that is not a JSON object is one too.
fn reply(stdout: &str) -> Result<Value, String> {
    let last = stdout.lines().rev().map(str::trim).find(|l| !l.is_empty());
    let v = last
        .and_then(|l| serde_json::from_str::<Value>(l).ok())
        .or_else(|| serde_json::from_str::<Value>(stdout.trim()).ok())
        .filter(Value::is_object)
        .ok_or_else(|| NO_ANSWER.to_string())?;
    if v.get("ok") == Some(&Value::Bool(false)) {
        let why = string_of(v.get("error"));
        return Err(if why.is_empty() {
            "eep failed without saying why".into()
        } else {
            why
        });
    }
    Ok(v)
}

/// The last line eep wrote on stderr: what it said when it died before
/// printing its JSON (a panic, a missing library).
fn with_stderr(r: Result<Value, String>, stderr: &str) -> Result<Value, String> {
    let last = stderr.lines().rev().map(str::trim).find(|l| !l.is_empty());
    r.map_err(|e| match last {
        Some(last) if e == NO_ANSWER => format!("{e}: {last}"),
        _ => e,
    })
}

/// Run one eep command and read its reply.
async fn run(args: &[&str]) -> Result<Value, String> {
    run_bin(BIN, args).await
}

/// The same, with the program injectable: `eep` is the program and any
/// leading arguments (`["eep"]`; a test's stand-in is `["sh", script]`).
async fn run_as(eep: &[&str], args: &[&str]) -> Result<Value, String> {
    let Some((bin, lead)) = eep.split_first() else {
        return Err(NO_ANSWER.into());
    };
    let argv: Vec<&str> = lead.iter().chain(args).copied().collect();
    run_bin(bin, &argv).await
}

async fn run_bin(bin: &str, args: &[&str]) -> Result<Value, String> {
    let out = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("couldn’t start eep: {e}"))?;
    with_stderr(
        reply(&String::from_utf8_lossy(&out.stdout)),
        &String::from_utf8_lossy(&out.stderr),
    )
}

/// Pieces fetched so far, read off Nix's own lines on eep's stderr: "these
/// 38 paths will be fetched (…)" (or "this path will be fetched") first,
/// then one "copying path '…' from '…'" per piece, patched ones included.
/// The progress of an eep from before its activity file ([`activity_of`]);
/// when Nix words it differently the bar simply stays indeterminate.
#[derive(Debug, Default, PartialEq, Eq)]
struct Fetching {
    total: u64,
    done: u64,
}

impl Fetching {
    /// Feed one stderr line; true when the numbers moved.
    fn feed(&mut self, line: &str) -> bool {
        let l = line.trim();
        if l.starts_with("this path will be fetched") {
            self.total += 1;
            return true;
        }
        if let Some(rest) = l.strip_prefix("these ") {
            let n = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok());
            if let (Some(n), true) = (n, rest.contains("will be fetched")) {
                self.total += n;
                return true;
            }
            return false;
        }
        if l.starts_with("copying path ") && self.total > 0 {
            self.done = (self.done + 1).min(self.total);
            return true;
        }
        false
    }
}

/// `install-progress` for one app of a running command — the same event
/// the AppImage downloads send, under the key its card has: `eep:<id>`
/// for an eep app, `pkg:<name>` or an AppImage's id for one found there.
fn emit(app: &Ctx, key: &str, phase: &str, done: u64, total: u64) {
    app.emit(
        "install-progress",
        json!({ "id": key, "phase": phase, "downloaded": done, "total": total }),
    );
}

/// `$XDG_RUNTIME_DIR/eep/activity.json`: what eep is doing, rewritten
/// several times a second while it works and gone once it is idle.
fn activity_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("eep/activity.json"))
}

fn pid_alive(pid: u64) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

/// One app's entry of the activity file as the UI's progress: (phase, done,
/// total bytes). An entry whose `pid` no longer runs is a leftover; `failed`
/// says nothing here (eep's reply carries the error).
fn activity_of(
    v: &Value,
    id: &str,
    alive: impl Fn(u64) -> bool,
) -> Option<(&'static str, u64, u64)> {
    let a = items(v, "apps").find(|a| {
        string_of(a.get("id")) == id && a.get("pid").and_then(Value::as_u64).is_none_or(&alive)
    })?;
    match string_of(a.get("state")).as_str() {
        "waiting" => Some(("downloading", 0, 0)),
        "downloading" => Some(("downloading", u64_of(a.get("done")), u64_of(a.get("total")))),
        "finishing" => Some(("integrating", 0, 0)),
        _ => None,
    }
}

/// Read the activity file every quarter second until aborted; `on_change`
/// hears each new content. A missing or half-written file is skipped.
async fn watch_activity<F: Fn(&Value) + Send + 'static>(file: PathBuf, on_change: F) {
    let mut last = String::new();
    loop {
        if let Ok(text) = tokio::fs::read_to_string(&file).await {
            if text != last {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    on_change(&v);
                    last = text;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Run an install or update with its progress streamed to the UI, each app
/// (`ids[i]`) under its card's key (`keys[i]`): eep's activity file, or Nix's
/// fetch lines from an eep that has none.
async fn run_watched(
    app: &Ctx,
    ids: &[String],
    keys: &[String],
    args: &[&str],
) -> Result<Value, String> {
    let heard = Arc::new(AtomicBool::new(false));
    let watcher = activity_file().map(|file| {
        let pairs: Vec<(String, String)> = ids.iter().cloned().zip(keys.iter().cloned()).collect();
        let (app, heard) = (app.clone(), heard.clone());
        tokio::spawn(watch_activity(file, move |v| {
            for (id, key) in &pairs {
                if let Some((phase, done, total)) = activity_of(v, id, pid_alive) {
                    heard.store(true, Ordering::Relaxed);
                    emit(&app, key, phase, done, total);
                }
            }
        }))
    });
    let (app, keys) = (app.clone(), keys.to_vec());
    let r = run_streamed(BIN, args, move |f| {
        if !heard.load(Ordering::Relaxed) {
            for key in &keys {
                emit(&app, key, "downloading", f.done, f.total);
            }
        }
    })
    .await;
    // stopped for good before the caller's `done`: no late bar after it
    if let Some(w) = watcher {
        w.abort();
        let _ = w.await;
    }
    r
}

/// Run one command, reading its stderr as it comes: `on_fetch` hears every
/// move of the fetch, and the last line is kept for a reply-less death.
async fn run_streamed<F>(bin: &str, args: &[&str], on_fetch: F) -> Result<Value, String>
where
    F: Fn(&Fetching) + Send + 'static,
{
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("couldn’t start eep: {e}"))?;
    let stderr = child.stderr.take();
    let watcher = tokio::spawn(async move {
        let mut last = String::new();
        let Some(stderr) = stderr else {
            return last;
        };
        let mut f = Fetching::default();
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if f.feed(&line) {
                on_fetch(&f);
            }
            if !line.trim().is_empty() {
                last = line;
            }
        }
        last
    });
    let out = child.wait_with_output().await.map_err(crate::util::estr)?;
    let last = watcher.await.unwrap_or_default();
    with_stderr(reply(&String::from_utf8_lossy(&out.stdout)), &last)
}

const NOT_HERE: &str = "eep is not installed on this machine";

/// install / update / remove of eep's own apps (eep asks for the password
/// when it needs one), each shown under `eep:<id>`.
async fn change(app: &Ctx, verb: &str, ids: Vec<String>) -> Result<Value, String> {
    let keys: Vec<String> = ids.iter().map(|id| format!("eep:{id}")).collect();
    change_as(app, verb, &ids, &keys)
        .await
        .map(|v| changed_of(&v))
}

/// The same, each app under its card's key. Holds a `Working` guard:
/// closing the window mid-download lets it finish (lib.rs). `done` always
/// follows, so a card never stays "Installing…" after a failure.
async fn change_as(
    app: &Ctx,
    verb: &str,
    ids: &[String],
    keys: &[String],
) -> Result<Value, String> {
    if !present() {
        return Err(NOT_HERE.into());
    }
    for id in ids {
        check_id(id)?;
    }
    if ids.is_empty() && verb != "update" {
        return Err("no app to change".into());
    }
    let _working = crate::util::Working::begin();
    let mut args = vec![verb];
    args.extend(ids.iter().map(String::as_str));
    let r = if verb == "remove" {
        run(&args).await
    } else {
        run_watched(app, ids, keys, &args).await
    };
    for key in keys {
        emit(app, key, "done", 0, 0);
    }
    r
}

// ── apps Komble finds elsewhere ─────────────────────────────────────────────
// A repository package or an AppImage that eep's catalog offers is installed
// and removed through eep, whichever page the person found it on: Komble and
// `eep` then leave the machine the same way (the app in /Applications). What
// is not eep's — libraries, AUR builds, a package eep's catalog lacks —
// stays with Komble's pacman and AppImage code; so does everything while eep
// is missing or not ready for that source. The UI marks the same apps
// installed by the same match (stores.js `eepTwins`).

/// What Komble is about to install or remove, as its own pages know it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wanted<'a> {
    /// a package of the repositories: the `arch` app whose `package` it is
    Package(&'a str),
    /// an AppImage of Komble's catalog: the eep app of the same id
    AppImage(&'a str),
    /// an .AppImage file, downloaded or picked from disk
    File,
}

/// The way an install takes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// `eep install <id>`
    Install(String),
    /// `eep add <file>`: an AppImage eep's catalog does not offer
    Add,
    /// eep refuses an `arch` app while this many system updates wait
    Behind(u64),
    /// Komble's own code, as before eep
    Komble,
}

/// What eep says about this machine, read once per action: its catalog
/// (`eep available`), its readiness (`eep doctor`), its own apps (`eep list
/// --all`). None = no answer — no eep, or it could not say — and Komble
/// does what it did before.
#[derive(Debug, Default)]
pub(crate) struct Knows {
    available: Option<Value>,
    doctor: Option<Value>,
    list: Option<Value>,
}

impl Knows {
    /// Before installing these.
    pub(crate) async fn for_install(wanted: &[Wanted<'_>]) -> Self {
        if !present() {
            return Self::default();
        }
        Self::read_for_install(&[BIN], wanted).await
    }

    async fn read_for_install(eep: &[&str], wanted: &[Wanted<'_>]) -> Self {
        let mut k = Self::default();
        if wanted.iter().any(|w| !matches!(w, Wanted::File)) {
            k.available = run_as(eep, &["available"]).await.ok();
        }
        // the doctor counts the system's waiting updates: asked only when
        // its answer decides something
        if wanted
            .iter()
            .any(|w| !matches!(w, Wanted::Package(_)) || k.twin(w).is_some())
        {
            k.doctor = run_as(eep, &["doctor"]).await.ok();
        }
        k
    }

    /// Before removing, or telling whether something is here.
    pub(crate) async fn installed() -> Self {
        if !present() {
            return Self::default();
        }
        Self::read_installed(&[BIN]).await
    }

    async fn read_installed(eep: &[&str]) -> Self {
        let (available, list) =
            tokio::join!(run_as(eep, &["available"]), run_as(eep, &["list", "--all"]));
        Self {
            available: available.ok(),
            doctor: None,
            list: list.ok(),
        }
    }

    /// The catalog app `w` is, whatever its state.
    fn twin(&self, w: &Wanted) -> Option<&Value> {
        items(self.available.as_ref()?, "apps").find(|a| match w {
            Wanted::Package(p) => {
                string_of(a.get("source")) == "arch" && string_of(a.get("package")) == *p
            }
            Wanted::AppImage(id) => string_of(a.get("id")) == *id,
            Wanted::File => false,
        })
    }

    pub(crate) fn install_way(&self, w: &Wanted) -> Way {
        // an eep from before /Applications has no `pacman` in its doctor:
        // it installs its own Nix apps, nothing found elsewhere
        let Some(doctor) = self.doctor.as_ref().filter(|d| routes(d)) else {
            return Way::Komble;
        };
        match self.twin(w).filter(|a| offered(a)) {
            Some(a) => {
                let source = string_of(a.get("source"));
                let behind = u64_of(doctor.pointer("/pacman/behind"));
                if source == "arch" && behind > 0 {
                    Way::Behind(behind)
                } else if ready_for(doctor, &source) {
                    Way::Install(string_of(a.get("id")))
                } else {
                    Way::Komble
                }
            }
            None if matches!(w, Wanted::Package(_)) => Way::Komble,
            None if ready_for(doctor, "appimage") => Way::Add,
            None => Way::Komble,
        }
    }

    /// The eep app to remove for `w`: one eep installed, never one pacman
    /// itself has (`by: "pacman"`).
    pub(crate) fn removal(&self, w: &Wanted) -> Option<String> {
        if let Some(a) = self.twin(w) {
            if is_installed(a) && string_of(a.get("by")) != "pacman" {
                return Some(string_of(a.get("id")));
            }
        }
        items(self.list.as_ref()?, "apps")
            .find(|a| {
                bool_of(a.get("bundle"))
                    && match w {
                        Wanted::Package(p) => string_of(a.get("package")) == *p,
                        Wanted::AppImage(id) => string_of(a.get("id")) == *id,
                        Wanted::File => false,
                    }
            })
            .map(|a| string_of(a.get("id")))
    }

    /// Is `w` here as eep sees it? (pacman's own name for it may be
    /// `eep-<id>`, so `pacman -Q` alone cannot tell.)
    pub(crate) fn has(&self, w: &Wanted) -> bool {
        self.twin(w).is_some_and(is_installed) || self.removal(w).is_some()
    }
}

/// An eep that installs into /Applications: its doctor has a `pacman` part.
fn routes(doctor: &Value) -> bool {
    doctor.get("pacman").is_some_and(Value::is_object)
}

/// Is eep ready to install from `source`? Its doctor's word for that source
/// (`pacman` for an `arch` app) when it has one, else its overall `ready`.
fn ready_for(doctor: &Value, source: &str) -> bool {
    let key = if source == "arch" { "pacman" } else { source };
    doctor
        .get(key)
        .and_then(|s| s.get("ready"))
        .and_then(Value::as_bool)
        .or_else(|| doctor.get("ready").and_then(Value::as_bool))
        .unwrap_or(false)
}

/// Can eep install it from this release? (`unavailable` says why not.)
fn offered(a: &Value) -> bool {
    match a.get("unavailable") {
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Bool(b)) => !b,
        _ => true,
    }
}

fn is_installed(a: &Value) -> bool {
    matches!(
        a.get("installed"),
        Some(Value::String(_) | Value::Bool(true))
    )
}

/// What the person reads when eep would refuse an `arch` app.
pub(crate) fn behind(n: u64) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!(
        "{n} system update{s} waiting. Update the system first (Updates), then install the app."
    )
}

/// `eep install` for apps found elsewhere, each under its card's key.
pub(crate) async fn install_for(
    app: &Ctx,
    ids: &[String],
    keys: &[String],
) -> Result<Value, String> {
    let r = change_as(app, "install", ids, keys).await;
    app.emit("eep-changed", ());
    r
}

/// `eep remove` for an app found elsewhere, under its card's key.
pub(crate) async fn remove_for(app: &Ctx, id: &str, key: &str) -> Result<Value, String> {
    let r = change_as(app, "remove", &[id.to_string()], &[key.to_string()]).await;
    app.emit("eep-changed", ());
    r
}

/// `eep add <file>`: an .AppImage becomes an app in /Applications, and eep
/// takes the file.
pub(crate) async fn add_file(app: &Ctx, file: &Path, key: &str) -> Result<Value, String> {
    if !present() {
        return Err(NOT_HERE.into());
    }
    let path = file
        .to_str()
        .filter(|p| p.starts_with('/'))
        .ok_or_else(|| "the AppImage needs an absolute path".to_string())?;
    let _working = crate::util::Working::begin();
    emit(app, key, "integrating", 0, 0);
    let r = run(&["add", path]).await;
    emit(app, key, "done", 0, 0);
    app.emit("eep-changed", ());
    r
}

// ── the replies, normalised ─────────────────────────────────────────────────
// eep's JSON is the contract (docs/CARD.md in the eep repo); every field but
// `id` is optional here so a field an eep does not send yet never hides the
// whole list.

fn string_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn u64_of(v: Option<&Value>) -> u64 {
    v.and_then(|n| n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)))
        .unwrap_or(0)
}

fn bool_of(v: Option<&Value>) -> bool {
    v.and_then(Value::as_bool).unwrap_or(false)
}

fn items<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| check_id(&string_of(a.get("id"))).is_ok())
}

/// One app of `eep available`.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EepApp {
    pub id: String,
    pub name: String,
    /// gui | cli | tool
    pub kind: String,
    pub version: String,
    /// how eep delivers it: arch | appimage | nix ("" from an older eep)
    pub source: String,
    /// an `arch` app's pacman package; "" = none
    pub package: String,
    /// "pacman" when pacman itself (not eep) has it installed
    pub by: String,
    /// one line (the catalog's descriptions carry hard line breaks)
    pub description: String,
    /// what the page shows: see [`icon_of`]; "" = the initial on its tile
    pub icon: String,
    /// http(s) only; "" = none
    pub homepage: String,
    /// bytes to download for a first install, and on disk afterwards
    pub download: u64,
    pub disk: u64,
    /// why it cannot be installed from this release; "" = it can
    pub unavailable: String,
    /// the installed version; None = not installed
    pub installed: Option<String>,
    pub update: bool,
}

fn apps_of(v: &Value) -> Vec<EepApp> {
    items(v, "apps")
        .map(|a| {
            let id = string_of(a.get("id"));
            let name = string_of(a.get("name"));
            EepApp {
                name: if name.is_empty() { id.clone() } else { name },
                kind: string_of(a.get("kind")),
                version: string_of(a.get("version")),
                source: string_of(a.get("source")),
                package: string_of(a.get("package")),
                by: string_of(a.get("by")),
                description: string_of(a.get("description"))
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                icon: icon_of(a),
                homepage: Some(string_of(a.get("homepage")))
                    .filter(|h| h.starts_with("https://") || h.starts_with("http://"))
                    .unwrap_or_default(),
                download: u64_of(a.get("download")),
                disk: u64_of(a.get("disk")),
                unavailable: match a.get("unavailable") {
                    Some(Value::String(s)) => s.trim().to_string(),
                    Some(Value::Bool(true)) => "not in this release".into(),
                    _ => String::new(),
                },
                installed: match a.get("installed") {
                    Some(Value::String(s)) => Some(s.trim().to_string()),
                    Some(Value::Bool(true)) => Some(String::new()),
                    _ => None,
                },
                update: bool_of(a.get("update")),
                id,
            }
        })
        .collect()
}

/// The icon the page shows: eep's cached copy (`icon_file`, written on `eep
/// index update`) as a data: URL; else `icon_url` when it is https (the
/// page loads https and data: images only); else none.
fn icon_of(a: &Value) -> String {
    let file = string_of(a.get("icon_file"));
    if let Some(url) = Some(Path::new(&file))
        .filter(|p| p.is_absolute())
        .and_then(icon_data_url)
    {
        return url;
    }
    Some(string_of(a.get("icon_url")))
        .filter(|u| u.starts_with("https://"))
        .unwrap_or_default()
}

/// Bigger than any app icon (eep's cards cap theirs at 96 KB).
const ICON_MAX: u64 = 512 * 1024;

/// A local PNG or SVG as a data: URL, cached by path and mtime: the list is
/// read again after every install, and each icon is encoded once.
fn icon_data_url(path: &Path) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (SystemTime, String)>>> = OnceLock::new();
    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > ICON_MAX {
        return None;
    }
    let mtime = meta.modified().ok()?;
    let cache = CACHE.get_or_init(Default::default);
    let hit = cache.lock().ok().and_then(|c| {
        c.get(path)
            .filter(|(t, _)| *t == mtime)
            .map(|(_, url)| url.clone())
    });
    if hit.is_some() {
        return hit;
    }
    let url = format!("data:{mime};base64,{}", base64(&std::fs::read(path).ok()?));
    if let Ok(mut c) = cache.lock() {
        c.insert(path.to_path_buf(), (mtime, url.clone()));
    }
    Some(url)
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() {
                ABC[((n >> (18 - 6 * i)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// What install / update / remove did, whatever the shape: one app's
/// fields at the top level next to the totals (install or remove of one),
/// a list under `apps` (several), or under `updated` (update).
fn changed_of(v: &Value) -> Value {
    let one = check_id(&string_of(v.get("id"))).is_ok().then_some(v);
    let apps: Vec<Value> = one
        .into_iter()
        .chain(items(v, "apps"))
        .chain(items(v, "updated"))
        .map(|a| json!({ "id": string_of(a.get("id")), "version": string_of(a.get("version")) }))
        .collect();
    json!({
        "download": u64_of(v.get("download")),
        "downloadFull": u64_of(v.get("download_full")),
        "seconds": v.get("seconds").and_then(Value::as_f64).unwrap_or(0.0),
        "apps": apps,
    })
}

/// One installed app of `eep list` (its card).
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EepInstalled {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub version: String,
}

fn installed_of(v: &Value) -> Vec<EepInstalled> {
    items(v, "apps")
        .map(|a| {
            let id = string_of(a.get("id"));
            let name = string_of(a.get("name"));
            EepInstalled {
                name: if name.is_empty() { id.clone() } else { name },
                kind: string_of(a.get("kind")),
                version: string_of(a.get("version")),
                id,
            }
        })
        .collect()
}

// ── every app in Applications ───────────────────────────────────────────────
// `eep list --all`: eep's own apps and every app eep found on the computer
// (`source = "system"`, id `sys-…`: pacman's, an AppImage, Steam, the
// person's own launcher entries) — one card each, what ewe Files shows as
// the Applications folder. The Installed page is that folder as a grid.

/// One card of `eep list --all`.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EepCard {
    pub id: String,
    pub name: String,
    /// gui | cli | tool
    pub kind: String,
    pub version: String,
    /// nix | arch | appimage (eep's own) | system (found on the computer)
    pub source: String,
    /// a found app's origin: pacman | appimage | steam | flatpak | local |
    /// toolbox | system; "" for eep's own
    pub from: String,
    /// pacman's package, when known
    pub package: String,
    /// the launcher entry (`firefox.desktop`), when the card names one
    pub entry: String,
    /// the card: a file, or a folder for an app that lives in Applications
    /// (`bundle`)
    pub card: String,
    pub bundle: bool,
    /// eep has fetched it (an app that just arrived is still coming)
    pub present: bool,
    /// the card's own icon as a data: URL ([`card_icon`]); "" = none
    pub icon: String,
    /// a package the `ewe` package depends on: it comes with ewe (pacman
    /// would refuse to remove it)
    pub with_ewe: bool,
    /// a foreign package (`pacman -Qm`): from the AUR, or built here
    pub aur: bool,
}

fn cards_of(v: &Value) -> Vec<EepCard> {
    items(v, "apps")
        .filter_map(|a| {
            let id = string_of(a.get("id"));
            let name = string_of(a.get("name"));
            let source = string_of(a.get("source"));
            let present = a.get("present").and_then(Value::as_bool).unwrap_or(true);
            // a found app whose launcher entry is gone has left the
            // computer: eep takes its card away by itself
            if source == "system" && !present {
                return None;
            }
            let card = string_of(a.get("card"));
            let icon = Some(Path::new(&card))
                .filter(|p| p.is_absolute())
                .map(card_icon)
                .unwrap_or_default();
            Some(EepCard {
                name: if name.is_empty() { id.clone() } else { name },
                kind: string_of(a.get("kind")),
                version: string_of(a.get("version")),
                from: string_of(a.get("from")),
                package: string_of(a.get("package")),
                entry: string_of(a.get("entry")),
                bundle: bool_of(a.get("bundle")),
                present,
                icon,
                source,
                card,
                id,
                ..EepCard::default()
            })
        })
        .collect()
}

/// The largest card read at all: a 96 KB icon (eep's cap) is 128 KB of
/// base64, everything else in a card is small.
const CARD_MAX: u64 = 256 * 1024;
const ICON_B64_MAX: usize = (96 * 1024usize).div_ceil(3) * 4;

/// The two fields of a card that make its icon (eep/docs/CARD.md); every
/// other field is eep's and ignored.
#[derive(serde::Deserialize)]
struct CardIcon {
    icon_type: Option<String>,
    icon_data: Option<String>,
}

/// The icon a card embeds (`icon_type` + `icon_data`), the one ewe Files
/// shows, as a data: URL: a PNG or an SVG. A folder card (`<Name>.eep/`)
/// keeps its card in `card.toml`. "" for a card without one, too big, or
/// unreadable. Cached by path, size and mtime: the page reads every card
/// again each time it opens.
fn card_icon(card: &Path) -> String {
    type Stamp = (u64, SystemTime);
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Stamp, String)>>> = OnceLock::new();
    let file = if card.is_dir() {
        card.join("card.toml")
    } else {
        card.to_path_buf()
    };
    let Ok(meta) = std::fs::metadata(&file) else {
        return String::new();
    };
    if !meta.is_file() || meta.len() > CARD_MAX {
        return String::new();
    }
    let stamp = (
        meta.len(),
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Some(url) = cache.lock().ok().and_then(|c| {
        c.get(&file)
            .filter(|(s, _)| *s == stamp)
            .map(|(_, url)| url.clone())
    }) {
        return url;
    }
    let url = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| icon_url_of(&text))
        .unwrap_or_default();
    if let Ok(mut c) = cache.lock() {
        c.insert(file, (stamp, url.clone()));
    }
    url
}

/// A card's text → its icon as a data: URL, or None.
fn icon_url_of(card_text: &str) -> Option<String> {
    let c: CardIcon = toml::from_str(card_text).ok()?;
    let mime = match c.icon_type?.trim() {
        "image/png" => "image/png",
        "image/svg+xml" => "image/svg+xml",
        _ => return None,
    };
    let data: String = c.icon_data?.split_whitespace().collect();
    let base64 = !data.is_empty()
        && data.len() <= ICON_B64_MAX
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    base64.then(|| format!("data:{mime};base64,{data}"))
}

/// The cards, through `eep list --all` (`eep` is the program and its
/// leading arguments, a test's stand-in `["sh", script]`); None = no eep on
/// this machine, so no cards.
async fn read_cards(eep: Option<&[&str]>) -> Result<Vec<EepCard>, String> {
    let Some(eep) = eep else {
        return Ok(Vec::new());
    };
    Ok(cards_of(&run_as(eep, &["list", "--all"]).await?))
}

/// Mark what came with ewe and what came from the AUR, by pacman's word
/// ([`crate::pacman::origins`]) — asked only when a card is pacman's.
async fn with_origins(mut cards: Vec<EepCard>) -> Vec<EepCard> {
    let pacmans = |c: &EepCard| c.from == "pacman" && !c.package.is_empty();
    if cards.iter().any(pacmans) {
        let (ewe, foreign) = crate::pacman::origins().await;
        for c in cards.iter_mut().filter(|c| pacmans(c)) {
            c.with_ewe = ewe.contains(&c.package);
            c.aur = foreign.contains(&c.package);
        }
    }
    cards
}

/// `eep run <id>` started through a small `sh`: eep execs the app, which
/// keeps eep's stdout, so that is never Komble's pipe alone. The `sh` hands
/// over the first line (eep's `{"ok":false,…}` when it could not start the
/// app) and then drains the rest into /dev/null for as long as the app
/// runs: the app never writes into a closed pipe once Komble stops reading
/// or quits (SIGPIPE ignored in the drain only, not in the app). The same
/// as ewe Files' `eep open`.
const START_SH: &str = r#""$@" | { trap '' PIPE; IFS= read -r line; printf '%s\n' "$line"; exec >/dev/null; exec cat; }"#;

/// Start an app and wait at most `wait` for eep's word. A line that is not
/// eep's failure (the app's own output), or silence, means it started.
async fn start_as(eep: &[&str], id: &str, wait: Duration) -> Result<(), String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(START_SH)
        .arg("eep-start")
        .args(eep)
        .args(["run", id])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // its own process group: a signal to Komble's never takes the app along
        .process_group(0)
        .spawn()
        .map_err(|e| format!("couldn’t start eep: {e}"))?;
    let out = child.stdout.take();
    let first = async move {
        let mut line = String::new();
        if let Some(out) = out {
            use tokio::io::AsyncReadExt;
            let _ = BufReader::new(out.take(64 * 1024))
                .read_line(&mut line)
                .await;
        }
        line
    };
    let line = tokio::time::timeout(wait, first).await.unwrap_or_default();
    // the sh ends with the app; reaped then, whether or not Komble still runs
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    match start_failure(&line) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// eep's reply on the first line → its error in short words; None when it
/// is no failure (the app's own output, nothing, or `"ok": true`).
fn start_failure(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if v.get("ok") != Some(&Value::Bool(false)) {
        return None;
    }
    let text = v
        .get("error")
        .and_then(Value::as_str)
        .and_then(|e| e.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("The app didn’t start");
    const MAX: usize = 160;
    Some(match text.char_indices().nth(MAX) {
        Some((cut, _)) => format!("{}…", text[..cut].trim_end()),
        None => text.to_string(),
    })
}

/// One pending update of `eep updates`.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EepUpdate {
    pub id: String,
    pub name: String,
    pub from: String,
    pub to: String,
    /// same version, rebuilt against newer libraries
    pub rebuild_only: bool,
    /// bytes with patches, and without them
    pub download: u64,
    pub download_full: u64,
}

fn updates_of(v: &Value) -> Value {
    let updates: Vec<EepUpdate> = items(v, "updates")
        .map(|u| {
            let id = string_of(u.get("id"));
            let name = string_of(u.get("name"));
            EepUpdate {
                name: if name.is_empty() { id.clone() } else { name },
                from: string_of(u.get("from")),
                to: string_of(u.get("to")),
                rebuild_only: bool_of(u.get("rebuild_only")),
                download: u64_of(u.get("download")),
                download_full: u64_of(u.get("download_full")),
                id,
            }
        })
        .collect();
    // `--count` sends only the number; the full reply has both
    let count = v
        .get("count")
        .and_then(Value::as_u64)
        .unwrap_or(updates.len() as u64);
    json!({
        "available": true,
        "count": count,
        "download": u64_of(v.get("download")),
        "downloadFull": u64_of(v.get("download_full")),
        "updates": updates,
    })
}

/// `eep doctor`: its own `ready` verdict, and when it is not ready, what
/// stops an install — Nix not reachable, no app list yet, no graphics driver.
fn doctor_of(v: &Value) -> Value {
    let mut problems = Vec::new();
    let nix = string_of(v.pointer("/nix/error"));
    if !nix.is_empty() {
        problems.push(format!("Nix isn’t reachable: {nix}"));
    }
    if v.get("index").is_none_or(Value::is_null) {
        problems.push("No app list yet. It comes with the next check for updates.".into());
    }
    if v.pointer("/driver/ok") == Some(&Value::Bool(false)) {
        problems.push("No graphics driver for eep apps yet (eep driver install).".into());
    }
    // an eep from before `ready` existed: the verdict is the problems
    let ready = v
        .get("ready")
        .and_then(Value::as_bool)
        .unwrap_or(problems.is_empty());
    if ready {
        problems.clear();
    } else if problems.is_empty() {
        problems.push("eep isn’t set up yet: eep doctor says what is missing.".into());
    }
    // where an app found elsewhere goes through eep (Knows::install_way)
    let from = |source| routes(v) && ready_for(v, source);
    json!({
        "available": true, "ready": ready, "problems": problems,
        "sources": { "arch": from("arch"), "appimage": from("appimage"), "nix": from("nix") },
    })
}

// ── commands ────────────────────────────────────────────────────────────────

/// What eep can install, with each app's state here. `refresh` asks eep's
/// server for a newer list first (`eep index update`: a conditional GET).
/// Never an Err while eep is here — a failure travels as `error`, so the
/// UI can tell "no eep" (`available: false`) from "eep could not answer".
pub async fn eep_available(refresh: bool) -> Value {
    if !present() {
        return json!({ "available": false });
    }
    let warning = if refresh {
        run(&["index", "update"]).await.err()
    } else {
        None
    };
    match run(&["available"]).await {
        Ok(v) => json!({
            "available": true,
            "release": string_of(v.get("release")),
            "apps": apps_of(&v),
            "warning": warning,
        }),
        Err(e) => json!({ "available": true, "apps": [], "error": e }),
    }
}

/// The installed eep apps — their cards, read locally (no index, no network).
pub async fn eep_list() -> Result<Vec<EepInstalled>, String> {
    if !present() {
        return Ok(Vec::new());
    }
    Ok(installed_of(&run(&["list"]).await?))
}

/// The ids of the AppImages eep keeps (`eep add`: how Komble installs a
/// catalogue AppImage since 0.27). Komble's own registry has none of them,
/// so without these a catalogue card still said Install after its install.
pub async fn appimage_ids() -> Vec<String> {
    if !present() {
        return Vec::new();
    }
    run(&["list"])
        .await
        .map(|v| appimage_ids_of(&v))
        .unwrap_or_default()
}

fn appimage_ids_of(v: &Value) -> Vec<String> {
    items(v, "apps")
        .filter(|a| bool_of(a.get("bundle")) && string_of(a.get("source")) == "appimage")
        .map(|a| string_of(a.get("id")))
        .filter(|id| !id.is_empty())
        .collect()
}

/// Every app in Applications, eep's own and every one found on the
/// computer, each with its card's icon: the Installed page. Read locally
/// (one `eep list --all`, the cards, two pacman queries). Empty without eep
/// (the page shows its lists instead); an Err when eep could not answer.
pub async fn eep_apps() -> Result<Vec<EepCard>, String> {
    let cards = read_cards(present().then_some(&[BIN][..])).await?;
    Ok(with_origins(cards).await)
}

/// Start an installed app: `eep run <id>`, what its launcher entry runs —
/// eep's own, or one it found (`sys-…`). Ok once it started (or after a
/// moment's silence); eep's own words when it could not.
pub async fn eep_start(id: String) -> Result<(), String> {
    if !present() {
        return Err(NOT_HERE.into());
    }
    check_id(&id)?;
    start_as(&[BIN], &id, Duration::from_millis(1500)).await
}

pub async fn eep_install(app: Ctx, ids: Vec<String>) -> Result<Value, String> {
    change(&app, "install", ids).await
}

pub async fn eep_remove(app: Ctx, ids: Vec<String>) -> Result<Value, String> {
    change(&app, "remove", ids).await
}

/// Update these apps; none named = every app with an update.
pub async fn eep_update(app: Ctx, ids: Vec<String>) -> Result<Value, String> {
    change(&app, "update", ids).await
}

/// Pending updates. `count`: only the number (`--count`, no Nix call — the
/// sidebar badge). `refresh`: a newer app list first; a failure there is a
/// `warning`, and the updates of the list eep already has still come back.
pub async fn eep_updates(count: bool, refresh: bool) -> Result<Value, String> {
    if !present() {
        return Ok(json!({ "available": false, "count": 0, "updates": [] }));
    }
    let warning = if refresh {
        run(&["index", "update"]).await.err()
    } else {
        None
    };
    let args: &[&str] = if count {
        &["updates", "--count"]
    } else {
        &["updates"]
    };
    let mut v = updates_of(&run(args).await?);
    v["warning"] = json!(warning);
    Ok(v)
}

/// Is eep set up here (Settings › System)?
pub async fn eep_doctor() -> Result<Value, String> {
    if !present() {
        return Ok(json!({ "available": false }));
    }
    Ok(doctor_of(&run(&["doctor"]).await?))
}

/// For the 6-hourly notification: `eep updates --count`, 0 without eep.
pub async fn update_count() -> usize {
    if !present() {
        return 0;
    }
    run(&["updates", "--count"])
        .await
        .ok()
        .and_then(|v| v.get("count").and_then(Value::as_u64))
        .unwrap_or(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_eep_keeps_counts_as_installed() {
        // `eep list` in the VM after Komble installed qView from the catalogue
        let v = json!({"apps": [
            {"bundle": true, "card": "/Applications/qView.eep", "id": "qview", "kind": "gui",
             "name": "qView", "present": true, "source": "appimage", "version": ""},
            {"bundle": false, "id": "bottles", "kind": "gui", "source": "nix"},
            {"bundle": true, "id": "chipass", "kind": "gui", "source": "arch", "package": "chipass"},
            {"bundle": true, "id": "", "source": "appimage"}
        ], "bad_cards": [], "ok": true});
        assert_eq!(appimage_ids_of(&v), ["qview"]);
        assert!(appimage_ids_of(&json!({"ok": false})).is_empty());
    }

    #[test]
    fn ids_never_become_flags() {
        assert!(check_id("firefox").is_ok());
        assert!(check_id("telegram-desktop").is_ok());
        assert!(check_id("vscodium_1.2").is_ok());
        assert!(check_id("").is_err());
        assert!(check_id("--no-patches").is_err());
        assert!(check_id("-x").is_err());
        assert!(check_id("fire fox").is_err());
        assert!(check_id("a;rm").is_err());
        assert!(check_id("../x").is_err());
    }

    #[test]
    fn ok_false_is_a_failure_whatever_the_exit_status() {
        assert_eq!(
            reply("{\"ok\":false,\"error\":\"no app \\\"x\\\" in the index\"}").unwrap_err(),
            "no app \"x\" in the index"
        );
        assert_eq!(
            reply("{\"ok\":false}").unwrap_err(),
            "eep failed without saying why"
        );
        assert!(reply("{\"ok\":true,\"count\":2}").is_ok());
        // the object is the last line; anything before it is not the reply
        assert_eq!(
            reply("warming up\n{\"ok\":true,\"count\":3}\n\n").unwrap()["count"],
            3
        );
        // pretty-printed still reads
        assert!(reply("{\n  \"ok\": true\n}\n").is_ok());
        assert!(reply("").is_err());
        assert!(reply("Segmentation fault").is_err());
        assert!(reply("[1,2]").is_err());
        // what eep said on stderr when it printed nothing
        assert_eq!(
            with_stderr(reply(""), "thread 'main' panicked\n").unwrap_err(),
            "eep gave no answer Komble could read: thread 'main' panicked"
        );
        // …but never instead of its own error
        assert_eq!(
            with_stderr(reply("{\"ok\":false,\"error\":\"x\"}"), "noise").unwrap_err(),
            "x"
        );
    }

    #[tokio::test]
    async fn the_reply_decides_not_the_exit_status() {
        let dir = std::env::temp_dir().join(format!("komble-eep-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a stand-in eep, run through sh (never exec'd: no ETXTBSY race
        // with other tests forking while it is written)
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            p.to_string_lossy().into_owned()
        };
        let failed_ok = script("a", "echo '{\"ok\":false,\"error\":\"offline\"}'; exit 0");
        let ok_nonzero = script("b", "echo '{\"ok\":true,\"count\":1}'; exit 3");
        let silent = script("c", "echo boom >&2; exit 1");
        assert_eq!(run_bin("sh", &[&failed_ok]).await.unwrap_err(), "offline");
        assert_eq!(run_bin("sh", &[&ok_nonzero]).await.unwrap()["count"], 1);
        assert_eq!(
            run_bin("sh", &[&silent]).await.unwrap_err(),
            "eep gave no answer Komble could read: boom"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn fetch_progress_streams_while_eep_runs() {
        let dir = std::env::temp_dir().join(format!("komble-eep-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("install");
        std::fs::write(
            &p,
            "echo 'these 2 paths will be fetched (8.40 MiB download, 26.20 MiB unpacked):' >&2\n\
             echo \"copying path '/nix/store/a' from 'https://cache.nixos.org'...\" >&2\n\
             echo \"copying path '/nix/store/b' from 'file:///var/cache/eep/local'...\" >&2\n\
             echo '{\"ok\":true,\"id\":\"gimp\",\"download\":8808038}'\n",
        )
        .unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let r = run_streamed("sh", &[&p.to_string_lossy()], move |f| {
            log.lock().unwrap().push((f.done, f.total))
        })
        .await
        .unwrap();
        assert_eq!(r["download"], 8808038);
        assert_eq!(*seen.lock().unwrap(), vec![(0, 2), (1, 2), (2, 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn available_apps_are_normalised() {
        let v = json!({
            "ok": true, "release": "nixos-26.11pre1125864.2786a2a72088",
            "apps": [
                { "id": "firefox", "name": "Firefox", "kind": "gui", "version": "160.0.1",
                  "description": "Web browser built from Firefox source tree",
                  "icon": "icons/firefox.png", "icon_file": null,
                  "icon_url": "https://eep.example/nixos-26.11pre1125864.2786a2a72088/icons/firefox.png",
                  "homepage": "http://www.mozilla.com/en-US/firefox/",
                  "download": 470707561u64, "disk": 1599532304u64, "unavailable": null,
                  "installed": "159.0", "update": true },
                // hard line breaks, no icon, no name, not installed
                { "id": "vscodium", "kind": "gui", "version": "1.106.3",
                  "description": "Open source source code editor developed by Microsoft for Windows,\nLinux and macOS\n",
                  "icon": null, "icon_url": null, "homepage": "javascript:alert(1)",
                  "download": 565890662u64, "disk": 1746089728u64,
                  "unavailable": "build failed on hydra", "installed": null, "update": false },
                // nothing to act on
                { "name": "no id" },
                { "id": "--flag" }
            ]
        });
        let apps = apps_of(&v);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].id, "firefox");
        assert_eq!(apps[0].installed.as_deref(), Some("159.0"));
        assert!(apps[0].update);
        assert_eq!(apps[0].unavailable, "");
        assert_eq!(apps[0].download, 470707561);
        assert_eq!(apps[1].name, "vscodium");
        assert_eq!(
            apps[1].description,
            "Open source source code editor developed by Microsoft for Windows, Linux and macOS"
        );
        assert_eq!(apps[1].icon, "");
        assert_eq!(apps[1].homepage, "");
        assert_eq!(apps[0].homepage, "http://www.mozilla.com/en-US/firefox/");
        assert_eq!(apps[1].installed, None);
        assert_eq!(apps[1].unavailable, "build failed on hydra");
        // no local copy: the https icon_url
        assert_eq!(
            apps[0].icon,
            "https://eep.example/nixos-26.11pre1125864.2786a2a72088/icons/firefox.png"
        );
        assert!(apps_of(&json!({ "ok": true })).is_empty());
    }

    #[test]
    fn icons_come_from_eeps_local_copy() {
        let dir = std::env::temp_dir().join(format!("komble-eep-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("firefox.png");
        let svg = dir.join("gimp.SVG");
        std::fs::write(&png, b"\x89PNG").unwrap();
        std::fs::write(&svg, b"<svg/>").unwrap();
        let app = |file: &Path, url: &str| json!({ "id": "x", "icon_file": file.to_string_lossy(), "icon_url": url });
        assert_eq!(
            icon_of(&app(&png, "https://eep.example/x.png")),
            "data:image/png;base64,iVBORw=="
        );
        assert_eq!(
            icon_of(&app(&svg, "")),
            "data:image/svg+xml;base64,PHN2Zy8+"
        );
        // cached by mtime: a rewritten file is read again
        std::fs::write(&svg, b"<svg></svg>").unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&svg)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(
            icon_of(&app(&svg, "")),
            "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4="
        );
        // a missing file falls back to an https icon_url, never to http
        let gone = dir.join("gone.png");
        assert_eq!(icon_of(&app(&gone, "https://e/x.png")), "https://e/x.png");
        assert_eq!(
            icon_of(&app(&gone, "http://10.0.2.2:8000/r/icons/x.png")),
            ""
        );
        // relative paths and other types are not read
        assert_eq!(
            icon_of(&json!({ "id": "x", "icon_file": "firefox.png" })),
            ""
        );
        std::fs::write(dir.join("x.xpm"), b"/* XPM */").unwrap();
        assert_eq!(icon_of(&app(&dir.join("x.xpm"), "")), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_vectors() {
        for (plain, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), enc);
        }
    }

    #[test]
    fn change_replies_in_every_shape() {
        // one app: its fields at the top level, next to the totals
        let one = changed_of(&json!({
            "ok": true, "release": "r", "id": "firefox", "version": "160.0.1", "from": null,
            "out": "/nix/store/x-firefox-160.0.1", "card": "/home/me/Applications/Firefox.eep",
            "download_full": 121841800u64, "pieces_new": 38, "integrated": {},
            "download": 34150959u64, "patches": {}, "fell_back": false, "seconds": 14.9
        }));
        assert_eq!(one["download"], 34150959);
        assert_eq!(one["downloadFull"], 121841800);
        assert_eq!(one["seconds"], 14.9);
        assert_eq!(
            one["apps"],
            json!([{ "id": "firefox", "version": "160.0.1" }])
        );
        // several: under `apps`
        let many = changed_of(&json!({
            "ok": true, "release": "r", "download": 900, "download_full": 1000, "seconds": 3.0,
            "apps": [ { "id": "gimp", "version": "3.2.8" }, { "id": "vlc", "version": "3.0.24" } ]
        }));
        assert_eq!(many["apps"].as_array().unwrap().len(), 2);
        // update: under `updated`
        let up = changed_of(&json!({
            "ok": true, "download": 3215872, "download_full": 34150959,
            "updated": [ { "id": "firefox", "version": "160.0.1", "from": "159.0.2" } ]
        }));
        assert_eq!(up["apps"][0]["id"], "firefox");
        assert_eq!(up["download"], 3215872);
        // remove of one and of several
        let gone = changed_of(
            &json!({ "ok": true, "id": "gimp", "card": "/home/me/Applications/GIMP.eep" }),
        );
        assert_eq!(gone["apps"], json!([{ "id": "gimp", "version": "" }]));
        assert_eq!(gone["download"], 0);
        let gone2 =
            changed_of(&json!({ "ok": true, "apps": [ { "id": "gimp" }, { "id": "vlc" } ] }));
        assert_eq!(gone2["apps"].as_array().unwrap().len(), 2);
        // nothing pending for `eep update`
        assert_eq!(
            changed_of(&json!({ "ok": true, "updated": [] }))["apps"],
            json!([])
        );
    }

    #[test]
    fn installed_cards() {
        let v = json!({ "ok": true, "bad_cards": [], "apps": [
            { "id": "ripgrep", "name": "ripgrep", "kind": "cli", "version": "15.2.0",
              "release": "r", "out": "/nix/store/x-ripgrep-15.2.0", "present": true,
              "card": "/home/me/Applications/ripgrep.eep", "previous_version": null },
            { "id": "gimp", "kind": "gui", "version": "3.2.8" }
        ]});
        let l = installed_of(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].kind, "cli");
        assert_eq!(l[1].name, "gimp");
    }

    #[test]
    fn updates_full_and_count_only() {
        let full = updates_of(&json!({
            "ok": true, "release": "r", "count": 1, "download": 3210000, "download_full": 34150959,
            "updates": [ { "id": "firefox", "name": "Firefox", "from": "159.0", "to": "160.0.1",
                           "rebuild_only": false, "download": 3210000, "download_full": 34150959,
                           "pieces": 38, "patched": 30 } ]
        }));
        assert_eq!(full["count"], 1);
        assert_eq!(full["downloadFull"], 34150959);
        assert_eq!(full["updates"][0]["from"], "159.0");
        assert_eq!(full["updates"][0]["rebuildOnly"], false);
        assert_eq!(full["updates"][0]["downloadFull"], 34150959);
        let count = updates_of(&json!({ "ok": true, "count": 4 }));
        assert_eq!(count["count"], 4);
        assert_eq!(count["updates"], json!([]));
    }

    #[test]
    fn doctor_names_what_stops_an_install() {
        let ready = doctor_of(&json!({
            "ok": true, "ready": true, "index": { "release": "r" },
            "nix": { "store": "daemon", "error": null }, "driver": { "ok": true }
        }));
        assert_eq!(ready["ready"], true);
        assert_eq!(ready["problems"], json!([]));
        // eep's own verdict counts, with a hint when nothing below explains it
        let says_no = doctor_of(&json!({
            "ok": true, "ready": false, "index": { "release": "r" },
            "nix": { "store": "daemon", "error": null }, "driver": { "ok": true }
        }));
        assert_eq!(says_no["ready"], false);
        assert_eq!(says_no["problems"].as_array().unwrap().len(), 1);
        // an eep from before `ready`: the problems decide
        let not = doctor_of(&json!({
            "ok": true, "index": null, "nix": { "store": null, "error": "cannot connect to socket" },
            "driver": { "ok": false }
        }));
        assert_eq!(not["ready"], false);
        assert_eq!(not["problems"].as_array().unwrap().len(), 3);
        assert!(not["problems"][0]
            .as_str()
            .unwrap()
            .contains("cannot connect to socket"));
    }

    #[test]
    fn fetch_progress_from_nix_lines() {
        let mut f = Fetching::default();
        assert!(!f.feed("copying path '/nix/store/a' from 'https://cache.nixos.org'..."));
        assert!(f.feed("these 3 paths will be fetched (34.15 MiB download, 121.84 MiB unpacked):"));
        assert!(!f.feed("  /nix/store/aaa-glibc-2.42"));
        assert!(!f.feed("these 2 derivations will be built:"));
        assert!(f.feed("copying path '/nix/store/a' from 'file:///var/cache/eep/local'..."));
        assert!(f.feed("copying path '/nix/store/b' from 'https://cache.nixos.org'..."));
        assert_eq!(f, Fetching { total: 3, done: 2 });
        // a retry without patches fetches again: never past the total
        assert!(f.feed("this path will be fetched (0.01 MiB download, 0.03 MiB unpacked):"));
        for _ in 0..5 {
            f.feed("copying path '/nix/store/c' from 'https://cache.nixos.org'...");
        }
        assert_eq!(f, Fetching { total: 4, done: 4 });
    }

    // ── which way an install takes ──

    /// `eep available` as the eep of /Applications answers it.
    fn catalog() -> Value {
        json!({ "ok": true, "release": "2026.11.30", "apps": [
            { "id": "firefox", "name": "Firefox", "kind": "gui", "version": "146.0-1",
              "source": "arch", "package": "firefox", "download": 80000000u64, "disk": 250000000u64,
              "unavailable": null, "installed": null, "update": false },
            { "id": "telegram", "name": "Telegram", "kind": "gui", "version": "6.3.1-1",
              "source": "arch", "package": "telegram-desktop", "unavailable": null,
              "installed": "6.3.0-1", "update": false },
            { "id": "gimp", "name": "GIMP", "kind": "gui", "version": "3.2.8-1",
              "source": "arch", "package": "gimp", "installed": "3.2.8-1", "by": "pacman" },
            { "id": "inkscape", "name": "Inkscape", "kind": "gui", "version": "1.4-1",
              "source": "arch", "package": "inkscape", "unavailable": "not in the repositories" },
            { "id": "obsidian", "name": "Obsidian", "kind": "gui", "version": "1.9.2",
              "source": "appimage", "package": null, "installed": null },
            { "id": "zed", "name": "Zed", "kind": "gui", "version": "0.190",
              "source": "nix", "package": null, "installed": "0.189" },
            { "id": "ripgrep", "name": "ripgrep", "kind": "cli", "version": "15.2.0-1",
              "source": "arch", "package": "ripgrep", "installed": null }
        ]})
    }

    fn doctor(behind: u64) -> Value {
        json!({ "ok": true, "ready": true,
                "pacman": { "ready": true, "behind": behind },
                "nix": { "store": "daemon", "error": null } })
    }

    fn knows(available: Option<Value>, doctor: Option<Value>, list: Option<Value>) -> Knows {
        Knows {
            available,
            doctor,
            list,
        }
    }

    #[test]
    fn a_package_eeps_catalog_offers_goes_through_eep() {
        let k = knows(Some(catalog()), Some(doctor(0)), None);
        let way = |p| k.install_way(&Wanted::Package(p));
        assert_eq!(way("firefox"), Way::Install("firefox".into()));
        // matched by its pacman package, installed under eep's id
        assert_eq!(way("telegram-desktop"), Way::Install("telegram".into()));
        // a command-line app of the catalog is eep's too
        assert_eq!(way("ripgrep"), Way::Install("ripgrep".into()));
        // a library, an id that is not a package name, an AppImage or Nix app
        assert_eq!(way("zlib"), Way::Komble);
        assert_eq!(way("telegram"), Way::Komble);
        assert_eq!(way("obsidian"), Way::Komble);
        assert_eq!(way("zed"), Way::Komble);
        // what eep cannot install from this release stays pacman's
        assert_eq!(way("inkscape"), Way::Komble);
    }

    #[test]
    fn a_system_with_updates_waiting_is_told_not_bypassed() {
        let k = knows(Some(catalog()), Some(doctor(12)), None);
        assert_eq!(k.install_way(&Wanted::Package("firefox")), Way::Behind(12));
        // only an `arch` app waits for the system
        assert_eq!(k.install_way(&Wanted::Package("zlib")), Way::Komble);
        assert_eq!(
            k.install_way(&Wanted::AppImage("obsidian")),
            Way::Install("obsidian".into())
        );
        assert_eq!(k.install_way(&Wanted::File), Way::Add);
        assert!(behind(1).starts_with("1 system update waiting."));
        assert!(behind(12).starts_with("12 system updates waiting."));
    }

    #[test]
    fn an_appimage_goes_to_applications_by_install_or_add() {
        let k = knows(Some(catalog()), Some(doctor(0)), None);
        let way = |id| k.install_way(&Wanted::AppImage(id));
        assert_eq!(way("obsidian"), Way::Install("obsidian".into()));
        // the same app by its id, the fastest way eep's catalog names
        assert_eq!(way("firefox"), Way::Install("firefox".into()));
        assert_eq!(way("zed"), Way::Install("zed".into()));
        // not in the catalog, or not installable from it: Komble's download, `eep add`
        assert_eq!(way("zettlr"), Way::Add);
        assert_eq!(way("inkscape"), Way::Add);
        assert_eq!(k.install_way(&Wanted::File), Way::Add);
    }

    #[test]
    fn without_a_ready_eep_komble_does_what_it_did() {
        let all = [
            Wanted::Package("firefox"),
            Wanted::AppImage("obsidian"),
            Wanted::AppImage("zettlr"),
            Wanted::File,
        ];
        let komble = |k: &Knows| all.iter().all(|w| k.install_way(w) == Way::Komble);
        // no eep, or one that could not answer
        assert!(komble(&Knows::default()));
        assert!(komble(&knows(Some(catalog()), None, None)));
        // an eep from before /Applications: no `pacman` in its doctor
        let nix_only = json!({ "ok": true, "ready": true, "nix": { "error": null } });
        assert!(komble(&knows(Some(catalog()), Some(nix_only), None)));
        // not ready at all
        let not = json!({ "ok": true, "ready": false, "pacman": { "ready": false, "behind": 0 } });
        assert!(komble(&knows(Some(catalog()), Some(not), None)));
        // ready for one source, not another: per app
        let some = json!({ "ok": true, "ready": false,
                           "pacman": { "ready": true, "behind": 0 },
                           "appimage": { "ready": false }, "nix": { "ready": false } });
        let k = knows(Some(catalog()), Some(some), None);
        assert_eq!(
            k.install_way(&Wanted::Package("firefox")),
            Way::Install("firefox".into())
        );
        assert_eq!(k.install_way(&Wanted::AppImage("zed")), Way::Komble);
        assert_eq!(k.install_way(&Wanted::AppImage("obsidian")), Way::Komble);
        assert_eq!(k.install_way(&Wanted::File), Way::Komble);
        // the catalog unreadable: packages stay pacman's, files still go to eep
        let k = knows(None, Some(doctor(0)), None);
        assert_eq!(k.install_way(&Wanted::Package("firefox")), Way::Komble);
        assert_eq!(k.install_way(&Wanted::AppImage("obsidian")), Way::Add);
    }

    #[test]
    fn only_what_eep_installed_is_removed_through_eep() {
        let list = json!({ "ok": true, "apps": [
            { "id": "telegram", "name": "Telegram", "source": "arch", "version": "6.3.0-1",
              "card": "/Applications/Telegram.eep", "bundle": true, "package": "telegram-desktop" },
            { "id": "notes", "name": "Notes", "source": "appimage", "version": "local",
              "card": "/Applications/Notes.eep", "bundle": true },
            { "id": "vlc", "name": "VLC", "source": "system", "version": "3.0.21",
              "card": "/usr/share/eep/vlc.eep", "bundle": false, "package": "vlc" }
        ]});
        let k = knows(Some(catalog()), None, Some(list));
        let gone = |w| k.removal(&w);
        assert_eq!(
            gone(Wanted::Package("telegram-desktop")),
            Some("telegram".into())
        );
        assert_eq!(gone(Wanted::AppImage("zed")), Some("zed".into()));
        // added from a file: only `eep list` knows it
        assert_eq!(gone(Wanted::AppImage("notes")), Some("notes".into()));
        // pacman's own package, eep's card of it, or not installed: not eep's
        assert_eq!(gone(Wanted::Package("gimp")), None);
        assert_eq!(gone(Wanted::Package("vlc")), None);
        assert_eq!(gone(Wanted::Package("firefox")), None);
        assert_eq!(gone(Wanted::AppImage("obsidian")), None);
        // here, whoever installed it
        assert!(k.has(&Wanted::Package("telegram-desktop")));
        assert!(k.has(&Wanted::Package("gimp")));
        assert!(k.has(&Wanted::AppImage("notes")));
        assert!(!k.has(&Wanted::Package("firefox")));
        assert!(!Knows::default().has(&Wanted::Package("telegram-desktop")));
    }

    /// A stand-in eep that answers per command and logs what it was asked,
    /// run through sh (never exec'd: no ETXTBSY race with other tests).
    fn stand_in(dir: &Path, available: &Value, doctor: &Value, list: &Value) -> String {
        std::fs::create_dir_all(dir).unwrap();
        for (name, v) in [("available", available), ("doctor", doctor), ("list", list)] {
            std::fs::write(dir.join(name), v.to_string()).unwrap();
        }
        let script = dir.join("eep");
        std::fs::write(
            &script,
            format!(
                "d='{}'\necho \"$*\" >> \"$d/asked\"\ncat \"$d/$1\"\n",
                dir.display()
            ),
        )
        .unwrap();
        script.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn knows_reads_eep_and_asks_the_doctor_only_when_it_decides() {
        let dir = std::env::temp_dir().join(format!("komble-eep-knows-{}", std::process::id()));
        let list = json!({ "ok": true, "apps": [] });
        let eep = stand_in(&dir, &catalog(), &doctor(0), &list);
        let asked = || std::fs::read_to_string(dir.join("asked")).unwrap_or_default();

        // a library: the catalog says it is not eep's, the doctor is not asked
        let w = Wanted::Package("zlib");
        let k = Knows::read_for_install(&["sh", &eep], &[w]).await;
        assert_eq!(k.install_way(&w), Way::Komble);
        assert_eq!(asked(), "available\n");

        let w = Wanted::Package("firefox");
        let k = Knows::read_for_install(&["sh", &eep], &[w]).await;
        assert_eq!(k.install_way(&w), Way::Install("firefox".into()));
        assert_eq!(asked(), "available\navailable\ndoctor\n");

        // a file needs no catalog
        let k = Knows::read_for_install(&["sh", &eep], &[Wanted::File]).await;
        assert_eq!(k.install_way(&Wanted::File), Way::Add);
        assert!(asked().ends_with("doctor\ndoctor\n"));

        let k = Knows::read_installed(&["sh", &eep]).await;
        assert!(k.has(&Wanted::Package("gimp")));
        assert!(asked().contains("list --all\n"));

        // eep says no: as if it were not here
        let no = json!({ "ok": false, "error": "no catalog yet: eep index update" });
        let eep = stand_in(&dir, &no, &doctor(0), &no);
        let w = Wanted::AppImage("obsidian");
        let k = Knows::read_for_install(&["sh", &eep], &[w]).await;
        assert_eq!(k.install_way(&w), Way::Add);
        assert_eq!(
            Knows::read_installed(&["sh", &eep])
                .await
                .removal(&Wanted::Package("telegram-desktop")),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_from_eeps_activity_file() {
        let v = json!({ "eep_activity": 0, "apps": [
            { "id": "firefox", "name": "Firefox", "what": "install", "state": "downloading",
              "done": 20000000u64, "total": 80000000u64, "download": 80000000u64, "error": null, "pid": 4242 },
            { "id": "zed", "name": "Zed", "what": "install", "state": "finishing", "pid": 4242 },
            { "id": "gimp", "name": "GIMP", "what": "install", "state": "waiting", "pid": 4242 },
            { "id": "vlc", "name": "VLC", "what": "install", "state": "failed", "error": "x", "pid": 4242 },
            { "id": "obsidian", "name": "Obsidian", "what": "update", "state": "downloading",
              "done": 5, "total": 10, "pid": 99 }
        ]});
        let alive = |pid| pid == 4242;
        assert_eq!(
            activity_of(&v, "firefox", alive),
            Some(("downloading", 20000000, 80000000))
        );
        assert_eq!(activity_of(&v, "zed", alive), Some(("integrating", 0, 0)));
        assert_eq!(activity_of(&v, "gimp", alive), Some(("downloading", 0, 0)));
        // a failure is the reply's to tell; a dead eep's entry is a leftover
        assert_eq!(activity_of(&v, "vlc", alive), None);
        assert_eq!(activity_of(&v, "obsidian", alive), None);
        assert_eq!(activity_of(&v, "ripgrep", alive), None);
        // no pid: taken as running
        let v =
            json!({ "apps": [ { "id": "zed", "state": "downloading", "done": 1, "total": 2 } ] });
        assert_eq!(
            activity_of(&v, "zed", |_| false),
            Some(("downloading", 1, 2))
        );
    }

    #[tokio::test]
    async fn the_activity_file_is_watched_as_it_changes() {
        let dir = std::env::temp_dir().join(format!("komble-eep-activity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("activity.json");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let w = tokio::spawn(watch_activity(file.clone(), move |v| {
            log.lock()
                .unwrap()
                .push(activity_of(v, "firefox", |_| true));
        }));
        let entry = |done: u64| json!({ "apps": [ { "id": "firefox", "state": "downloading", "done": done, "total": 100 } ] });
        let wait_for = |n: usize| {
            let seen = seen.clone();
            async move {
                for _ in 0..40 {
                    if seen.lock().unwrap().len() >= n {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        };
        std::fs::write(&file, entry(10).to_string()).unwrap();
        wait_for(1).await;
        // half-written: skipped, the next whole one read
        std::fs::write(&file, "{\"apps\": [").unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        std::fs::write(&file, entry(60).to_string()).unwrap();
        wait_for(2).await;
        w.abort();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                Some(("downloading", 10, 100)),
                Some(("downloading", 60, 100))
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_doctor_says_where_apps_found_elsewhere_go() {
        let d = doctor_of(
            &json!({ "ok": true, "ready": true, "index": { "release": "r" },
                                   "pacman": { "ready": true, "behind": 3 },
                                   "appimage": { "ready": false } }),
        );
        assert_eq!(
            d["sources"],
            json!({ "arch": true, "appimage": false, "nix": true })
        );
        // an eep from before /Applications installs nothing found elsewhere
        let d = doctor_of(&json!({ "ok": true, "ready": true, "index": { "release": "r" } }));
        assert_eq!(
            d["sources"],
            json!({ "arch": false, "appimage": false, "nix": false })
        );
    }

    // ── every app in Applications ──

    const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    const SVG_B64: &str = "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";

    #[test]
    fn a_cards_icon_is_its_embedded_one() {
        let card = |extra: &str| {
            format!("eep = 0\nid = \"firefox\"\nname = \"Firefox\"\ninstalled = 2026-11-27T11:56:27Z\n{extra}")
        };
        assert_eq!(
            icon_url_of(&card(&format!(
                "icon_type = \"image/png\"\nicon_data = \"{PNG_B64}\"\n"
            )))
            .unwrap(),
            format!("data:image/png;base64,{PNG_B64}")
        );
        assert_eq!(
            icon_url_of(&card(&format!(
                "icon_type = \"image/svg+xml\"\nicon_data = \"{SVG_B64}\"\n"
            )))
            .unwrap(),
            format!("data:image/svg+xml;base64,{SVG_B64}")
        );
        // none, another type, not base64, too big, not a card at all
        assert_eq!(icon_url_of(&card("")), None);
        assert_eq!(
            icon_url_of(&card(&format!(
                "icon_type = \"image/x-xpm\"\nicon_data = \"{PNG_B64}\"\n"
            ))),
            None
        );
        assert_eq!(
            icon_url_of(&card(
                "icon_type = \"image/png\"\nicon_data = \"\\\" onerror=alert(1)\"\n"
            )),
            None
        );
        let huge = "A".repeat(ICON_B64_MAX + 4);
        assert_eq!(
            icon_url_of(&card(&format!(
                "icon_type = \"image/png\"\nicon_data = \"{huge}\"\n"
            ))),
            None
        );
        assert_eq!(icon_url_of("not [ toml"), None);
    }

    /// A stand-in eep for `eep list --all` over these cards, in `dir`.
    fn list_stand_in(dir: &Path, apps: &Value) -> String {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("list"),
            json!({ "ok": true, "bad_cards": [], "apps": apps }).to_string(),
        )
        .unwrap();
        let script = dir.join("eep");
        std::fs::write(
            &script,
            format!(
                "[ \"$*\" = 'list --all' ] && cat '{}/list'\n",
                dir.display()
            ),
        )
        .unwrap();
        script.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn every_card_with_the_icon_files_shows() {
        let dir = std::env::temp_dir().join(format!("komble-eep-cards-{}", std::process::id()));
        let apps = dir.join("Applications");
        std::fs::create_dir_all(apps.join("Godot.eep")).unwrap();
        // a card file
        let firefox = apps.join("Firefox.eep");
        std::fs::write(
            &firefox,
            format!("eep = 0\nid = \"firefox\"\nname = \"Firefox\"\nicon_type = \"image/png\"\nicon_data = \"{PNG_B64}\"\n"),
        )
        .unwrap();
        // a folder card: its card.toml
        let godot = apps.join("Godot.eep");
        std::fs::write(
            godot.join("card.toml"),
            format!("eep = 0\nid = \"godot\"\nname = \"Godot\"\nsource = \"arch\"\nicon_type = \"image/svg+xml\"\nicon_data = \"{SVG_B64}\"\n"),
        )
        .unwrap();
        // a found app without an icon, a card that is gone, one too big
        let lstopo = apps.join("lstopo.eep");
        std::fs::write(&lstopo, "eep = 0\nid = \"sys-lstopo\"\nname = \"lstopo\"\n").unwrap();
        let big = apps.join("Big.eep");
        std::fs::write(&big, "x".repeat(CARD_MAX as usize + 1)).unwrap();
        let path = |p: &Path| p.to_string_lossy().into_owned();
        let eep = list_stand_in(
            &dir,
            &json!([
                { "id": "firefox", "name": "Firefox", "kind": "gui", "source": "nix",
                  "version": "160.0.1", "card": path(&firefox), "present": true, "bundle": false },
                { "id": "godot", "name": "Godot", "kind": "gui", "source": "arch", "package": "godot",
                  "entry": "org.godotengine.Godot.desktop", "version": "4.7.2-2",
                  "card": path(&godot), "present": true, "bundle": true },
                { "id": "sys-lstopo", "name": "Hardware Locality lstopo", "kind": "gui",
                  "source": "system", "from": "pacman", "package": "hwloc", "entry": "lstopo.desktop",
                  "version": "2.16.0-1", "card": path(&lstopo), "present": true },
                { "id": "sys-steam", "name": "Steam", "source": "system", "from": "pacman",
                  "package": "steam", "card": path(&apps.join("Steam.eep")), "present": true },
                { "id": "big", "name": "Big", "source": "nix", "card": path(&big) },
                // a found app that has left the computer: its card is on its way out
                { "id": "sys-gone", "name": "Gone", "source": "system", "from": "pacman",
                  "card": path(&apps.join("Gone.eep")), "present": false },
                // an eep app still coming in stays (it is one, just not ready)
                { "id": "zed", "name": "Zed", "source": "nix", "card": "relative/Zed.eep", "present": false },
                // no id, a flag for an id: not apps
                { "name": "nameless" }, { "id": "--all" }
            ]),
        );
        let cards = read_cards(Some(&["sh", &eep])).await.unwrap();
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            ["firefox", "godot", "sys-lstopo", "sys-steam", "big", "zed"]
        );
        assert_eq!(cards[0].icon, format!("data:image/png;base64,{PNG_B64}"));
        assert_eq!(cards[0].card, path(&firefox));
        assert_eq!(
            cards[1].icon,
            format!("data:image/svg+xml;base64,{SVG_B64}")
        );
        assert!(cards[1].bundle);
        assert_eq!(cards[1].entry, "org.godotengine.Godot.desktop");
        assert_eq!(cards[2].icon, "");
        assert_eq!(cards[2].from, "pacman");
        assert_eq!(cards[2].package, "hwloc");
        // a card that cannot be read, or is too big: no icon, still the app
        assert_eq!(cards[3].icon, "");
        assert_eq!(cards[3].name, "Steam");
        assert_eq!(cards[4].icon, "");
        assert!(!cards[5].present);
        assert_eq!(cards[5].icon, "");
        // pacman's word is the command's to add, never eep's
        assert!(cards.iter().all(|c| !c.with_ewe && !c.aur));

        // cached by size and mtime: a card rewritten with a new icon is read again
        std::fs::write(
            &firefox,
            format!("eep = 0\nid = \"firefox\"\nname = \"Firefox\"\nicon_type = \"image/svg+xml\"\nicon_data = \"{SVG_B64}\"\n"),
        )
        .unwrap();
        let cards = read_cards(Some(&["sh", &eep])).await.unwrap();
        assert!(cards[0].icon.starts_with("data:image/svg+xml;base64,"));

        // eep says no: an error, not an empty Applications
        std::fs::write(
            dir.join("list"),
            r#"{"ok":false,"error":"reading /Applications: Permission denied"}"#,
        )
        .unwrap();
        assert_eq!(
            read_cards(Some(&["sh", &eep])).await.unwrap_err(),
            "reading /Applications: Permission denied"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn no_eep_no_cards() {
        assert_eq!(read_cards(None).await.unwrap(), Vec::new());
    }

    #[tokio::test]
    async fn starting_an_app_reads_eeps_first_word_only() {
        let dir = std::env::temp_dir().join(format!("komble-eep-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            p.to_string_lossy().into_owned()
        };
        // what it was asked, and eep's refusal
        let refuses = script(
            "refuses",
            &format!(
                "echo \"$*\" > '{}/asked'\necho '{{\"error\":\"sys-x is not installed (no card in /Applications)\",\"ok\":false}}'\n",
                dir.display()
            ),
        );
        let wait = Duration::from_secs(5);
        assert_eq!(
            start_as(&["sh", &refuses], "sys-x", wait)
                .await
                .unwrap_err(),
            "sys-x is not installed (no card in /Applications)"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("asked")).unwrap(),
            "run sys-x\n"
        );
        // the app talks first, then keeps running and talking: started, at once
        let chatty = script(
            "chatty",
            "echo 'Gtk-Message: Failed to load module'\nfor i in 1 2 3 4 5; do echo more; sleep 1; done\n",
        );
        let t = std::time::Instant::now();
        assert!(start_as(&["sh", &chatty], "firefox", wait).await.is_ok());
        assert!(t.elapsed() < Duration::from_secs(2));
        // a quiet app: started, after the wait
        let quiet = script("quiet", "sleep 3\n");
        let t = std::time::Instant::now();
        assert!(start_as(&["sh", &quiet], "zed", Duration::from_millis(300))
            .await
            .is_ok());
        assert!(t.elapsed() < Duration::from_secs(2));
        // an `ok: true` first line is no failure either
        assert_eq!(start_failure("{\"ok\":true}"), None);
        assert_eq!(start_failure(""), None);
        assert_eq!(
            start_failure("{\"ok\":false}").as_deref(),
            Some("The app didn’t start")
        );
        let long = format!("{{\"ok\":false,\"error\":\"{}\"}}", "x".repeat(400));
        assert_eq!(start_failure(&long).unwrap().chars().count(), 161);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_catalog_says_how_each_app_comes() {
        let apps = apps_of(&catalog());
        assert_eq!(apps[1].source, "arch");
        assert_eq!(apps[1].package, "telegram-desktop");
        assert_eq!(apps[2].by, "pacman");
        assert_eq!(apps[4].package, "");
    }
}
