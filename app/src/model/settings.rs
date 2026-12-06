//! Settings (Settings.svelte, persist.js): what Komble keeps in its own
//! `settings.json` (tauri-plugin-store's file, read and written through
//! `komble_core::store` — both builds share it), the system checks, eep's
//! readiness, and the manifest copy for a bug report.
//!
//! The page edits a copy ([`Prefs`] `draft`); Save settings writes every key
//! of it, as persist.js `saveSettings` did. Show advanced options is saved at
//! once, on top of what was saved (the draft's other edits wait for Save — in
//! 0.28 the store's re-sync threw them away; here they stay).

use ewe::iced::Task;
use komble_core::store as kstore;
use serde_json::{Map, Value, json};

use crate::app::{Komble, Message};
use crate::model::plugins::{Say, say};
use crate::services::backend::Backend;

/// The store file.
pub const FILE: &str = "settings.json";

/// The settings (stores.js `DEFAULT_SETTINGS`): one key each in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub theme: String,
    pub github_token: String,
    pub appimage_dir: String,
    pub notify_updates: bool,
    pub advanced_mode: bool,
    pub hint_shown: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            theme: "system".into(),
            github_token: String::new(),
            appimage_dir: String::new(),
            notify_updates: true,
            advanced_mode: false,
            hint_shown: false,
        }
    }
}

impl Prefs {
    /// The defaults with every key the file has (`initSettings`: a null or
    /// missing key keeps its default).
    pub fn from_map(m: &Map<String, Value>) -> Prefs {
        let d = Prefs::default();
        let text = |k: &str, d: String| match m.get(k) {
            Some(Value::String(s)) => s.clone(),
            _ => d,
        };
        let flag = |k: &str, d: bool| m.get(k).and_then(Value::as_bool).unwrap_or(d);
        Prefs {
            theme: text("theme", d.theme),
            github_token: text("githubToken", d.github_token),
            appimage_dir: text("appimageDir", d.appimage_dir),
            notify_updates: flag("notifyUpdates", d.notify_updates),
            advanced_mode: flag("advancedMode", d.advanced_mode),
            hint_shown: flag("hintShown", d.hint_shown),
        }
    }

    /// Every key, as `saveSettings` writes them.
    pub fn pairs(&self) -> [(&'static str, Value); 6] {
        [
            ("theme", json!(self.theme)),
            ("githubToken", json!(self.github_token)),
            ("appimageDir", json!(self.appimage_dir)),
            ("notifyUpdates", json!(self.notify_updates)),
            ("advancedMode", json!(self.advanced_mode)),
            ("hintShown", json!(self.hint_shown)),
        ]
    }

    /// The token GitHub calls use (None when blank).
    pub fn token(&self) -> Option<String> {
        Some(self.github_token.clone()).filter(|t| !t.trim().is_empty())
    }
}

/// `system_check` (system.rs), the fields the page reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct System {
    pub fuse2: bool,
    pub pkexec: bool,
    pub pacman: bool,
    pub helper_installed: bool,
    pub gnome: bool,
    pub appindicator_ok: bool,
}

impl System {
    /// The page's checks, in order: (label, ok). Tray support is a question
    /// on GNOME only.
    pub fn checks(&self) -> Vec<(&'static str, bool)> {
        let mut c = vec![
            ("FUSE for AppImages (fuse2)", self.fuse2),
            ("PolicyKit (pkexec)", self.pkexec),
            ("pacman", self.pacman),
            ("Privileged helper", self.helper_installed),
        ];
        if self.gnome {
            c.push(("Tray support (GNOME extension)", self.appindicator_ok));
        }
        c
    }
}

/// `eep doctor` boiled down to what would stop an install (eep.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eep {
    pub ready: bool,
    pub problems: Vec<String>,
}

/// The page's state.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// What the file holds.
    pub saved: Prefs,
    /// The page's copy.
    pub draft: Prefs,
    pub system: Option<System>,
    /// eep, where it is on PATH.
    pub eep: Option<Eep>,
    pub rechecking: bool,
}

/// What Settings does.
#[derive(Debug, Clone)]
pub enum Msg {
    /// settings.json read at start.
    Read(Prefs),
    /// `system_check` answered; `start`: the start's check (its toasts).
    System(Option<System>, bool),
    Eep(Option<Eep>),
    NotifyUpdates(bool),
    Token(String),
    Dir(String),
    Save,
    Saved(Result<Prefs, String>),
    Advanced(bool),
    /// A partial save went through (no toast: `hintShown`, advanced).
    Stored(Result<Prefs, String>),
    Recheck,
    FixFuse,
    FuseDone(Result<String, String>),
    CopyManifest,
    Manifest(Result<String, String>),
}

fn settings_msg(m: Msg) -> Message {
    Message::Prefs(m)
}

fn is_scene(app: &Komble, word: &str) -> bool {
    app.launch.shot.as_deref().is_some_and(|s| s.contains(word))
}

/// The start (App.svelte `onMount`): the settings read, the system checked.
pub fn start(app: &Komble) -> Task<Message> {
    let read = match &app.backend {
        Backend::Real(ctx) => {
            let ctx = ctx.clone();
            ewe::desktop::blocking(move || read(&ctx)).map(|p| settings_msg(Msg::Read(p)))
        }
        // the mock's store had nothing: the defaults
        Backend::Demo(_) => Task::done(settings_msg(Msg::Read(Prefs::default()))),
    };
    Task::batch([read, system(app, true)])
}

fn system(app: &Komble, start: bool) -> Task<Message> {
    match &app.backend {
        Backend::Real(ctx) => {
            Task::future(komble_core::system::system_check(ctx.clone())).map(move |r| {
                let s = r.ok().map(|i| System {
                    fuse2: i.fuse2,
                    pkexec: i.pkexec,
                    pacman: i.pacman,
                    helper_installed: i.helper_installed,
                    gnome: i.gnome,
                    appindicator_ok: i.appindicator_ok,
                });
                settings_msg(Msg::System(s, start))
            })
        }
        Backend::Demo(_) => Task::done(settings_msg(Msg::System(
            Some(System {
                fuse2: true,
                pkexec: true,
                pacman: true,
                helper_installed: false,
                gnome: false,
                appindicator_ok: true,
            }),
            start,
        ))),
    }
}

fn read_eep(app: &Komble) -> Task<Message> {
    let of = |v: Value| {
        v.get("available")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            .then(|| Eep {
                ready: v.get("ready").and_then(Value::as_bool).unwrap_or(false),
                problems: v
                    .get("problems")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| p.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
    };
    match &app.backend {
        Backend::Real(_) => Task::future(komble_core::eep::eep_doctor())
            .map(move |r| settings_msg(Msg::Eep(r.ok().and_then(of)))),
        Backend::Demo(d) => {
            let v = if d.no_eep {
                json!({ "available": false })
            } else if is_scene(app, "eepnotready") {
                json!({ "available": true, "ready": false,
                        "problems": ["No graphics driver for eep apps yet (eep driver install)."] })
            } else {
                json!({ "available": true, "ready": true, "problems": [] })
            };
            Task::done(settings_msg(Msg::Eep(of(v))))
        }
    }
}

/// The page was opened (`onMount(readEep)`).
pub fn shown(app: &mut Komble) -> Task<Message> {
    read_eep(app)
}

/// What settings.json holds, over the defaults (`initSettings`).
pub fn read(ctx: &komble_core::Ctx) -> Prefs {
    Prefs::from_map(&kstore::read_all(ctx, FILE))
}

/// Write every key of `prefs` (`saveSettings`): tauri-plugin-store's file,
/// one key each, so the Tauri build reads the same settings.
pub fn write(ctx: &komble_core::Ctx, prefs: &Prefs) -> Result<(), String> {
    for (k, v) in prefs.pairs() {
        kstore::set(ctx, FILE, k, v)?;
    }
    Ok(())
}

/// Write `prefs` whole, off the UI thread.
fn store(app: &Komble, prefs: Prefs) -> Task<Result<Prefs, String>> {
    match &app.backend {
        Backend::Real(ctx) => {
            let ctx = ctx.clone();
            ewe::desktop::blocking(move || write(&ctx, &prefs).map(|()| prefs))
        }
        Backend::Demo(_) => Task::done(Ok(prefs)),
    }
}

/// The settings' messages.
pub fn update(app: &mut Komble, msg: Msg) -> Task<Message> {
    let s = &mut app.prefs;
    match msg {
        Msg::Read(p) => {
            s.saved = p.clone();
            s.draft = p;
            Task::none()
        }
        Msg::System(info, start) => {
            s.rechecking = false;
            match info {
                Some(i) => s.system = Some(i),
                None if !start => say(app, Say::Error, "Couldn’t check the system", None),
                None => {}
            }
            let Some(i) = info.filter(|_| start) else {
                return Task::none();
            };
            let mut t = Task::none();
            if i.gnome && !i.appindicator_ok && !app.prefs.saved.hint_shown {
                say(
                    app,
                    Say::Info,
                    "Tray icons on GNOME need the “AppIndicator and KStatusNotifier Support” extension. Settings › System shows how to add it.",
                    Some(15000),
                );
                let mut p = app.prefs.saved.clone();
                p.hint_shown = true;
                t = store(app, p).map(|r| settings_msg(Msg::Stored(r)));
            }
            if !i.fuse2 {
                say(
                    app,
                    Say::Warning,
                    "AppImages may not start: fuse2 is missing. Fix it in Settings › System.",
                    Some(10000),
                );
            }
            t
        }
        Msg::Eep(e) => {
            s.eep = e;
            Task::none()
        }
        Msg::NotifyUpdates(on) => {
            s.draft.notify_updates = on;
            Task::none()
        }
        Msg::Token(t) => {
            s.draft.github_token = t;
            Task::none()
        }
        Msg::Dir(d) => {
            s.draft.appimage_dir = d;
            Task::none()
        }
        Msg::Save => {
            let p = s.draft.clone();
            store(app, p).map(|r| settings_msg(Msg::Saved(r)))
        }
        Msg::Saved(r) => {
            match r {
                Ok(p) => {
                    app.github_token = p.token();
                    app.prefs.saved = p;
                    say(app, Say::Success, "Saved the settings", None);
                }
                Err(e) => say(app, Say::Error, e, None),
            }
            Task::none()
        }
        Msg::Advanced(on) => {
            s.draft.advanced_mode = on;
            let mut p = s.saved.clone();
            p.advanced_mode = on;
            store(app, p).map(|r| settings_msg(Msg::Stored(r)))
        }
        Msg::Stored(r) => {
            match r {
                Ok(p) => app.prefs.saved = p,
                Err(e) => say(app, Say::Error, e, None),
            }
            Task::none()
        }
        Msg::Recheck => {
            s.rechecking = true;
            Task::batch([read_eep(app), system(app, false)])
        }
        Msg::FixFuse => {
            say(
                app,
                Say::Info,
                "Installing **fuse2**. You may be asked for your password…",
                None,
            );
            match &app.backend {
                Backend::Real(_) => ops_shim::install_fuse2(),
                Backend::Demo(_) => Task::done(Ok(String::new())),
            }
            .map(|r| settings_msg(Msg::FuseDone(r)))
        }
        Msg::FuseDone(r) => match r {
            Ok(_) => {
                say(app, Say::Success, "Installed **fuse2**", None);
                update(app, Msg::Recheck)
            }
            Err(e) => {
                say(app, Say::Error, e, None);
                Task::none()
            }
        },
        Msg::CopyManifest => {
            let dump = match &app.backend {
                Backend::Real(ctx) => {
                    let ctx = ctx.clone();
                    ewe::desktop::blocking(move || komble_core::de::manifest_dump(ctx))
                }
                Backend::Demo(_) => Task::done(Ok(demo_manifest())),
            };
            dump.map(|r| {
                settings_msg(Msg::Manifest(r.and_then(|v| {
                    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
                })))
            })
        }
        Msg::Manifest(r) => match r {
            Ok(text) => {
                say(app, Say::Success, "Copied the manifest", None);
                ewe::iced::clipboard::write(text)
            }
            Err(e) => {
                say(
                    app,
                    Say::Error,
                    format!("Couldn’t copy the manifest: {e}"),
                    None,
                );
                Task::none()
            }
        },
    }
}

/// The ops slice's entry point for a one-click system fix (`app/src/ops.rs`,
/// written in parallel): until it lands, a shim of its shape calling
/// komble-core as 0.28 did (a pacman run under pkexec, the Working guard held
/// by the core).
mod ops_shim {
    use ewe::iced::Task;

    pub fn install_fuse2() -> Task<Result<String, String>> {
        Task::future(komble_core::system::install_fuse2())
    }
}

/// What the demo's Copy puts on the clipboard.
fn demo_manifest() -> Value {
    json!({
        "packages": [{ "package": "gimp" }, { "package": "inkscape" }],
        "appimages": [{ "id": "obsidian", "name": "Obsidian", "version": "1.9.12" }]
    })
}

/// `--shot=settings…`: the page (eep read as on mount), `-eepnotready`,
/// `-advanced` (Show advanced options on, scrolled down as the reference
/// is), `-end` (scrolled to the bottom).
pub fn scene(app: &mut Komble, base: &str) -> Option<Task<Message>> {
    let rest = base.strip_prefix("settings")?;
    if rest.contains("advanced") {
        app.prefs.draft.advanced_mode = true;
        app.prefs.saved.advanced_mode = true;
    }
    let mut t = vec![shown(app)];
    if rest.ends_with("-end") || rest.contains("advanced") {
        t.push(crate::model::plugins::to_end(crate::view::settings::SCROLL));
    }
    Some(Task::batch(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_overrides_the_defaults_key_by_key() {
        let m = json!({ "githubToken": "ghp_x", "notifyUpdates": false, "appimageDir": null,
                        "minimizeToTray": true })
        .as_object()
        .cloned()
        .unwrap();
        let p = Prefs::from_map(&m);
        assert_eq!(p.github_token, "ghp_x");
        assert!(!p.notify_updates);
        assert_eq!(p.appimage_dir, "", "null keeps the default");
        assert_eq!(p.theme, "system");
        assert_eq!(p.token().as_deref(), Some("ghp_x"));
        let keys: Vec<&str> = p.pairs().iter().map(|(k, _)| *k).collect();
        assert_eq!(
            keys,
            [
                "theme",
                "githubToken",
                "appimageDir",
                "notifyUpdates",
                "advancedMode",
                "hintShown"
            ],
            "never minimizeToTray or autostart again"
        );
    }

    #[test]
    fn tray_support_is_a_gnome_question() {
        let mut s = System {
            fuse2: true,
            pkexec: true,
            pacman: true,
            helper_installed: false,
            gnome: false,
            appindicator_ok: true,
        };
        assert_eq!(s.checks().len(), 4);
        s.gnome = true;
        assert_eq!(
            s.checks().last().unwrap().0,
            "Tray support (GNOME extension)"
        );
    }
}
