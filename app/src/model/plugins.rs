//! Plugins (Plugins.svelte, PluginRow.svelte, PluginSheet.svelte): what
//! extends the shell, managed through `ewe-plugin` — the CLI is the
//! implementation; this page runs it (komble-core's `plugins.rs`, the same
//! calls 0.28 made) and shows its words.
//!
//! Three groups, one entry shape ([`Entry`]): the plugins ewe ships in its
//! payload (From ewe), the ones from a git address or a folder (Other
//! plugins), and the ones another machine had (From your other machine). A
//! row opens the plugin's sheet: on/off, where it comes from, what it adds and
//! needs, its options, Update / Remove — or Install.
//!
//! Every command goes through [`Plugins::run`]'s one busy flag (one at a time,
//! a toast, the list read again 1.2 s later: the shell restart is honest by
//! then); option changes go through their own queue — one write after another,
//! each 350 ms after its last change — and never wait for `busy` (the 0.28 fix
//! of 2026-09-20). With the demo back end the calls land in a copy of the dev
//! mock's plugins ([`super::plugins_demo`]), which flips its flags as the
//! mock did, so a click shows its result.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use ewe::iced::{Subscription, Task};
use ewe::theme::Tone;
use serde_json::{Map, Value};

use crate::app::{Komble, Message};
use crate::model::Page;
use crate::services::backend::Backend;

/// The plugin guide (⋯ → Open the guide).
pub const GUIDE: &str = "https://prj786.github.io/docs/plugins/";
/// The reference plugin (the Add sheet's warning).
pub const EXAMPLE: &str = "https://github.com/prj786/ewe-plugin-example";

/// How long Remove stays armed after its first press.
const ARMED: Duration = Duration::from_secs(4);
/// A command's re-read: the shell restart takes a second.
const REREAD: Duration = Duration::from_millis(1200); // ewe-lint: allow — Plugins.svelte's re-read timer: a behaviour, not motion
/// An option is written this long after its last change.
const SETTLE: Duration = Duration::from_millis(350); // ewe-lint: allow — Plugins.svelte's setSetting pause: a behaviour, not motion

// ── the entries ─────────────────────────────────────────────────────────────

/// The filter above the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Filter {
    #[default]
    All,
    On,
    /// Not installed.
    Off,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::All, Filter::On, Filter::Off];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::On => "On",
            Filter::Off => "Not installed",
        }
    }

    fn keeps(self, e: &Entry) -> bool {
        match self {
            Filter::All => true,
            Filter::On => e.state == State::Installed && e.enabled,
            Filter::Off => e.state != State::Installed,
        }
    }
}

/// Where a plugin stands here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Installed,
    /// From ewe, not installed.
    Available,
    /// From your other machine.
    Missing,
}

/// Where a plugin comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Ewe,
    Linked,
    Git,
    Hand,
    /// Another machine had it.
    Gone,
}

/// Packages and commands (what a plugin requires, or what is missing of it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    pub packages: Vec<String>,
    pub commands: Vec<String>,
}

impl Needs {
    fn of(v: Option<&Value>) -> Option<Needs> {
        let v = v.filter(|v| v.is_object())?;
        Some(Needs {
            packages: strings(v.get("packages")),
            commands: strings(v.get("commands")),
        })
    }
}

/// The type of a declared setting (the manifest's `settings[]`).
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Bool,
    Int,
    Choice(Vec<String>),
    Color,
    Text,
}

/// A declared setting.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub key: String,
    /// `label || key`.
    pub label: String,
    pub description: String,
    pub kind: Kind,
}

/// A desktop widget's place (`widget` of `list --json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskWidget {
    pub visible: bool,
    pub x: String,
    pub y: String,
    pub output: String,
    pub pinned: bool,
    pub pin_level: String,
    pub locked: bool,
}

/// What only an installed plugin has: its options and placement.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub name: String,
    pub schema: Vec<Setting>,
    pub values: Map<String, Value>,
    /// Show in the bar: the plugin's bar part, when the person may hide it
    /// (`bar.toggle !== false`): `Some(shown)`.
    pub bar: Option<bool>,
    pub widget: Option<DeskWidget>,
}

/// One plugin, whatever group it is in: the row and the sheet read only this
/// (Plugins.svelte `fromCatalog` / `fromInstalled` / `fromElsewhere`).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    /// A Lucide name (the manifest's Theme icon, mapped).
    pub icon: &'static str,
    pub category: String,
    pub version: String,
    pub kinds: Vec<String>,
    pub requires: Option<Needs>,
    pub missing: Option<Needs>,
    pub place: Where,
    pub source: String,
    pub homepage: String,
    pub state: State,
    pub enabled: bool,
    pub valid: bool,
    pub problems: Vec<String>,
    pub live: Option<Live>,
    pub fetchable: bool,
}

impl Entry {
    /// The tile in the accent wash: installed, on, loading.
    pub fn lit(&self) -> bool {
        self.state == State::Installed && self.enabled && self.valid
    }

    /// Installed and its manifest does not load.
    pub fn broken(&self) -> bool {
        self.state == State::Installed && !self.valid
    }

    pub fn can_install(&self) -> bool {
        self.state == State::Available || self.fetchable
    }

    /// The row's line (`descOf`).
    pub fn desc(&self) -> String {
        if self.broken() {
            return self
                .problems
                .first()
                .cloned()
                .unwrap_or_else(|| "This plugin doesn’t load.".into());
        }
        if !self.description.is_empty() {
            return self.description.clone();
        }
        if self.place == Where::Gone {
            self.source.clone()
        } else {
            self.id.clone()
        }
    }

    /// The row's Tag: the category, or what it was on the other machine.
    pub fn tag(&self) -> String {
        match self.state {
            State::Missing if self.enabled => "Was on".into(),
            State::Missing => "Was off".into(),
            _ => self.category.clone(),
        }
    }

    /// What it still needs here, before it is installed (`needsLabel`): the
    /// packages Install puts in first, or the commands still missing.
    pub fn needs_label(&self) -> String {
        if self.state != State::Available {
            return String::new();
        }
        let n = match &self.missing {
            Some(m) if !m.packages.is_empty() => &m.packages,
            Some(m) => &m.commands,
            None => return String::new(),
        };
        if n.is_empty() {
            String::new()
        } else {
            format!("Needs {}", n.join(", "))
        }
    }

    /// The sheet's subtitle: version · where it comes from.
    pub fn subtitle(&self) -> String {
        let from = match self.place {
            Where::Ewe => "From ewe".to_string(),
            Where::Git => {
                let s = short_url(&self.source);
                if s.is_empty() {
                    "From a git address".into()
                } else {
                    s
                }
            }
            Where::Linked => "Linked for development".into(),
            Where::Gone => "Not on this machine".into(),
            Where::Hand => "Hand-made".into(),
        };
        [self.version.clone(), from]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// "Open the source": the source, else the homepage, if it is https.
    pub fn link(&self) -> Option<String> {
        [&self.source, &self.homepage]
            .into_iter()
            .find(|u| u.starts_with("https://"))
            .cloned()
    }

    /// What the sheet's Needs line shows, in order: the packages, then the
    /// commands no package names.
    pub fn needs_list(&self) -> Vec<String> {
        let Some(r) = &self.requires else {
            return Vec::new();
        };
        let mut out = r.packages.clone();
        out.extend(
            r.commands
                .iter()
                .filter(|c| !r.packages.contains(c))
                .cloned(),
        );
        out
    }

    /// Not on this machine yet: installed first, with the password.
    pub fn is_missing(&self, need: &str) -> bool {
        self.missing
            .as_ref()
            .is_some_and(|m| m.packages.iter().chain(&m.commands).any(|n| n == need))
    }

    /// Anything of `needs_list` missing.
    pub fn misses_any(&self) -> bool {
        self.missing
            .as_ref()
            .is_some_and(|m| !m.packages.is_empty() || !m.commands.is_empty())
    }
}

/// A plugin's kinds in plain words (docs/PLUGINS.md "Kinds").
pub fn kind_words(kind: &str) -> String {
    match kind {
        "bar-widget" => "Readout in the bar",
        "bar-status" => "Status icon in the bar",
        "desktop-widget" => "Desktop widget",
        "quick-tile" => "Quick settings tile",
        "quick-page" => "Page in Quick settings",
        "dock-item" => "Button in the dock",
        "panel" => "Panel",
        "overlay" => "Screen overlay",
        "menu" => "Menu",
        "service" => "Works in the background",
        other => other,
    }
    .to_string()
}

/// The New plugin form's kinds, by their API names, in its order.
pub const NEW_KINDS: [(&str, &str); 8] = [
    ("bar-widget", "Bar widget"),
    ("desktop-widget", "Desktop widget"),
    ("panel", "Panel"),
    ("service", "Service"),
    ("quick-tile", "Quick settings tile"),
    ("quick-page", "Quick settings page"),
    ("bar-status", "Bar status"),
    ("dock-item", "Dock item"),
];

/// "small" → "Small", "1password" → "1password", "MB/s" stays.
pub fn choice_label(c: &str) -> String {
    let mut ch = c.chars();
    match ch.next() {
        Some(f) if f.is_ascii_lowercase() => f.to_ascii_uppercase().to_string() + ch.as_str(),
        _ => c.to_string(),
    }
}

/// https://github.com/acme/ewe-clock.git → github.com/acme/ewe-clock
pub fn short_url(u: &str) -> String {
    let s = ["https://", "http://", "ssh://", "git@"]
        .iter()
        .find_map(|p| u.strip_prefix(p))
        .unwrap_or(u);
    let s = s.strip_suffix(".git").unwrap_or(s);
    // git@host:owner/repo → host/owner/repo
    match s.split_once(':') {
        Some((host, rest)) if !host.contains('/') => format!("{host}/{rest}"),
        _ => s.to_string(),
    }
}

fn is_url(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("ssh://") || s.starts_with("git@")
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| match x {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn s(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn b(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// A setting's value as text: what a field shows and what `ewe-plugin set`
/// gets (the page's `String(value)`).
pub fn value_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// JS truthiness of a setting's value (`!!values[key]`).
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

impl Live {
    fn of(p: &Value) -> Live {
        let schema = p
            .get("settingsSchema")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|st| {
                        let key = s(st, "key");
                        if key.is_empty() {
                            return None;
                        }
                        let label = s(st, "label");
                        let kind = match st.get("type").and_then(Value::as_str) {
                            Some("bool") => Kind::Bool,
                            Some("int") => Kind::Int,
                            Some("choice") => Kind::Choice(strings(st.get("choices"))),
                            Some("color") => Kind::Color,
                            _ => Kind::Text,
                        };
                        Some(Setting {
                            label: if label.is_empty() { key.clone() } else { label },
                            description: s(st, "description"),
                            key,
                            kind,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let bar = p
            .get("bar")
            .filter(|b| b.is_object() && b.get("toggle") != Some(&Value::Bool(false)))
            .map(|b| b.get("shown") != Some(&Value::Bool(false)));
        let widget = p
            .get("widget")
            .filter(|w| w.is_object())
            .map(|w| DeskWidget {
                visible: w.get("visible") != Some(&Value::Bool(false)),
                x: s(w, "x"),
                y: s(w, "y"),
                output: s(w, "output"),
                pinned: b(w, "pinned"),
                pin_level: s(w, "pin_level"),
                locked: b(w, "locked"),
            });
        let name = s(p, "name");
        Live {
            name: if name.is_empty() { s(p, "id") } else { name },
            schema,
            values: p
                .get("settings")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            bar,
            widget,
        }
    }
}

/// What `list --json` said, as the page reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    pub ewe: Vec<Entry>,
    pub others: Vec<Entry>,
    pub elsewhere: Vec<Entry>,
    /// The catalog is there (ewe 0.25+) and not empty: "Other plugins", not
    /// "Installed".
    pub has_catalog: bool,
    pub safe_mode: bool,
    pub suspects: Vec<String>,
}

impl Listing {
    /// `list --json`, normalised by komble-core (`plugin_list`).
    pub fn of(data: &Value) -> Listing {
        let plugins: Vec<Value> = data
            .get("plugins")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let addons: Vec<Value> = data
            .get("available")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let addon_ids: HashSet<String> = addons.iter().map(|a| s(a, "id")).collect();
        let by_id: HashMap<String, &Value> = plugins
            .iter()
            .filter(|p| b(p, "installed"))
            .map(|p| (s(p, "id"), p))
            .collect();
        let fetchable: HashSet<String> = strings(data.get("missing")).into_iter().collect();

        let ewe = addons
            .iter()
            .map(|a| from_catalog(a, by_id.get(&s(a, "id")).copied()))
            .collect();
        let others = plugins
            .iter()
            .filter(|p| b(p, "installed") && !addon_ids.contains(&s(p, "id")))
            .map(from_installed)
            .collect();
        let elsewhere = plugins
            .iter()
            .filter(|p| !b(p, "installed") && !addon_ids.contains(&s(p, "id")))
            .map(|p| from_elsewhere(p, &fetchable))
            .collect();
        Listing {
            ewe,
            others,
            elsewhere,
            has_catalog: !addons.is_empty(),
            safe_mode: b(data, "safeMode"),
            suspects: strings(data.get("suspects")),
        }
    }

    /// Every entry, in the page's order.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.ewe.iter().chain(&self.others).chain(&self.elsewhere)
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries().find(|e| e.id == id)
    }

    /// The plugins from another machine that Restore all would clone.
    pub fn fetchable(&self) -> usize {
        self.elsewhere.iter().filter(|e| e.fetchable).count()
    }
}

/// A theme icon name (Theme.qml's `icMusic`) or one of the page's own, as a
/// Lucide name; the puzzle piece otherwise (icons.js `themeIcon`).
pub fn theme_icon(name: &str) -> &'static str {
    // the shell's Theme.qml names with their codepoints in the shared Lucide
    // font (icons.js THEME_ICONS): the same numbers, so the bar's glyph
    const THEME: &[(&str, u32)] = &[
        ("icSearch", 0xE151),
        ("icSearchOff", 0xE4AD),
        ("icClose", 0xE1B2),
        ("icChevronDown", 0xE06D),
        ("icChevronUp", 0xE070),
        ("icChevronRight", 0xE06F),
        ("icWifi", 0xE1AE),
        ("icWifiMed", 0xE5F7),
        ("icWifiLow", 0xE5F8),
        ("icWifiOff", 0xE1AF),
        ("icEthernet", 0xE620),
        ("icBluetooth", 0xE05C),
        ("icBluetoothOn", 0xE1B8),
        ("icVpn", 0xE1FF),
        ("icSsh", 0xE20A),
        ("icWeb", 0xE0E8),
        ("icCamera", 0xE064),
        ("icClipboard", 0xE14E),
        ("icTrash", 0xE18E),
        ("icPencil", 0xE1F9),
        ("icEye", 0xE0BA),
        ("icEyeOff", 0xE0BB),
        ("icDnd", 0xE11E),
        ("icCast", 0xE066),
        ("icSun", 0xE178),
        ("icBolt", 0xE1B4),
        ("icBattFull", 0xE055),
        ("icBattEmpty", 0xE053),
        ("icLeaf", 0xE2DE),
        ("icBalance", 0xE212),
        ("icSpeed", 0xE1BF),
        ("icVolHigh", 0xE1AB),
        ("icVolLow", 0xE1AA),
        ("icVolOff", 0xE1A9),
        ("icVolMute", 0xE1AC),
        ("icMic", 0xE118),
        ("icPlay", 0xE13C),
        ("icPause", 0xE12E),
        ("icPrev", 0xE15F),
        ("icNext", 0xE160),
        ("icMusic", 0xE122),
        ("icMonitorOff", 0xE11D),
        ("icLock", 0xE10B),
        ("icPower", 0xE140),
        ("icCog", 0xE154),
        ("icTiling", 0xE0FF),
        ("icFloating", 0xE426),
        ("icCheck", 0xE06C),
        ("icPhone", 0xE163),
        ("icMessage", 0xE116),
        ("icSend", 0xE152),
        ("icBellRing", 0xE224),
        ("icBell", 0xE059),
        ("icCalendar", 0xE063),
        ("icRefresh", 0xE145),
        ("icBack", 0xE048),
        ("icMail", 0xE10F),
        ("icFile", 0xE0C0),
        ("icFolder", 0xE0D7),
        ("icHome", 0xE0F5),
        ("icPin", 0xE259),
        ("icUser", 0xE19F),
        ("icStar", 0xE176),
        ("icPinOff", 0xE2B6),
        ("icGrip", 0xE0EB),
        ("icLockOpen", 0xE10C),
        ("icCpu", 0xE0A9),
        ("icMemory", 0xE445),
        ("icImage", 0xE0F6),
        ("icWarning", 0xE193),
        ("icApps", 0xE0E9),
        ("icStack", 0xE529),
        ("icPen", 0xE129),
        ("icDownload", 0xE0B2),
        ("icStore", 0xE3E4),
        ("icKeyboard", 0xE284),
        ("icHeadphones", 0xE0F1),
        ("icHeadset", 0xE5BD),
        ("icSpeaker", 0xE166),
        ("icMouse", 0xE28E),
        ("icGamepad", 0xE0DF),
        ("icTablet", 0xE17E),
        ("icLaptop", 0xE1CD),
        ("icPrinter", 0xE141),
        ("icCloudOk", 0xE66E),
        ("icCloudOff", 0xE08D),
        ("icCloudAlert", 0xE633),
        ("icPlus", 0xE13D),
        // names a plugin may use that Theme.qml spells differently
        ("icKey", 0xE4A3),
        ("icDock", 0xE529),
        ("icPlug", 0xE29C),
    ];
    static BY_CODE: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
    let by_code = BY_CODE.get_or_init(|| {
        let mut m = HashMap::new();
        for n in ewe::icon::names() {
            if let Some(c) = ewe::icon::codepoint(n) {
                // the first (shortest-sorted) name of a glyph wins
                m.entry(c).or_insert(n);
            }
        }
        m
    });
    let theme = THEME
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, cp)| char::from_u32(*cp))
        .and_then(|c| by_code.get(&c).copied());
    theme.unwrap_or_else(|| match crate::view::glyph(name) {
        crate::view::UNKNOWN_GLYPH => "puzzle",
        g => g,
    })
}

fn from_catalog(a: &Value, live: Option<&Value>) -> Entry {
    let installed = b(a, "installed");
    let l = |k: &str| live.map(|p| s(p, k)).unwrap_or_default();
    let first = |x: String, y: String| if x.is_empty() { y } else { x };
    let live_kinds = live.map(|p| strings(p.get("kinds"))).unwrap_or_default();
    Entry {
        id: s(a, "id"),
        name: first(s(a, "name"), s(a, "id")),
        description: first(l("description"), s(a, "description")),
        icon: theme_icon(&first(s(a, "icon"), l("icon"))),
        category: first(s(a, "category"), l("category")),
        version: first(l("version"), s(a, "version")),
        kinds: if live_kinds.is_empty() {
            strings(a.get("kinds"))
        } else {
            live_kinds
        },
        requires: Needs::of(a.get("requires")).or_else(|| Needs::of(live?.get("requires"))),
        missing: if installed {
            None
        } else {
            Needs::of(a.get("missing"))
        },
        place: Where::Ewe,
        source: "bundled".into(),
        homepage: first(s(a, "repo"), l("homepage")),
        state: if installed {
            State::Installed
        } else {
            State::Available
        },
        enabled: match live {
            Some(p) if installed => b(p, "enabled"),
            _ => b(a, "enabled"),
        },
        valid: match live {
            Some(p) if installed => p.get("valid") != Some(&Value::Bool(false)),
            _ => true,
        },
        problems: live.map(|p| strings(p.get("problems"))).unwrap_or_default(),
        live: live.filter(|_| installed).map(Live::of),
        fetchable: false,
    }
}

fn from_installed(p: &Value) -> Entry {
    let bundled = b(p, "bundled");
    let git = b(p, "git");
    let name = s(p, "name");
    let category = s(p, "category");
    let icon = s(p, "icon");
    Entry {
        id: s(p, "id"),
        name: if name.is_empty() { s(p, "id") } else { name },
        description: s(p, "description"),
        icon: if icon.is_empty() {
            "puzzle"
        } else {
            theme_icon(&icon)
        },
        category: if !category.is_empty() || bundled || git {
            category
        } else {
            "Hand-made".into()
        },
        version: s(p, "version"),
        kinds: strings(p.get("kinds")),
        requires: Needs::of(p.get("requires")),
        missing: None,
        place: if bundled {
            Where::Ewe
        } else if b(p, "linked") {
            Where::Linked
        } else if git {
            Where::Git
        } else {
            Where::Hand
        },
        source: s(p, "source"),
        homepage: s(p, "homepage"),
        state: State::Installed,
        enabled: b(p, "enabled"),
        valid: p.get("valid") != Some(&Value::Bool(false)),
        problems: strings(p.get("problems")),
        live: Some(Live::of(p)),
        fetchable: false,
    }
}

fn from_elsewhere(p: &Value, fetchable: &HashSet<String>) -> Entry {
    let source = s(p, "source");
    let name = s(p, "name");
    Entry {
        id: s(p, "id"),
        name: if name.is_empty() { s(p, "id") } else { name },
        description: match source.as_str() {
            "local" => "A local folder on that machine: there is nothing to fetch.".into(),
            "bundled" => "Comes with ewe and installs with the ewe package.".into(),
            _ => String::new(),
        },
        icon: "puzzle",
        category: String::new(),
        version: String::new(),
        kinds: Vec::new(),
        requires: None,
        missing: None,
        place: Where::Gone,
        fetchable: fetchable.contains(&s(p, "id")) && is_url(&source),
        source,
        homepage: String::new(),
        state: State::Missing,
        enabled: b(p, "enabled"),
        valid: true,
        problems: Vec::new(),
        live: None,
    }
}

// ── the calls ───────────────────────────────────────────────────────────────

/// A desktop widget's placement change (`ewe-plugin place`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub visible: Option<bool>,
    pub pinned: Option<bool>,
    pub pin_level: Option<String>,
    pub locked: Option<bool>,
    pub reset: bool,
}

/// What the page asks of `ewe-plugin` (komble-core `plugins.rs`), one variant
/// per call 0.28 made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    List,
    /// A plugin from ewe's payload: its missing packages first (pacman,
    /// one prompt), then `ewe-plugin install`.
    Install(String),
    /// `add <url> --yes [--enable]`.
    Add(String, bool),
    SetEnabled(String, bool),
    Update(String),
    Remove(String),
    Restore,
    Create {
        id: String,
        name: String,
        kinds: Vec<String>,
        dir: String,
    },
    Set {
        id: String,
        key: String,
        value: String,
    },
    Place(String, Place),
    Bar(String, bool),
    Arrange,
}

/// The ops slice's entry point for installing a plugin (`app/src/ops.rs`,
/// written in parallel): a plugin from ewe may need packages first, a pacman
/// transaction under pkexec. Until ops lands, this shim has its shape and
/// calls komble-core as 0.28 did (`plugin_install` holds the Working guard
/// across the pacman run itself).
mod ops_shim {
    use serde_json::Value;

    pub async fn install_plugin(id: String) -> Result<Value, String> {
        komble_core::plugins::plugin_install(id).await
    }
}

/// Run `call` through komble-core (`ewe-plugin`): the tool's output (its last
/// line is a toast's words), or its own error line. Never on the UI thread:
/// [`call()`] runs it as a `Task`; a test runs it against a stub `ewe-plugin`.
pub async fn execute(call: Call) -> Result<String, String> {
    use komble_core::plugins as p;
    let text = |r: Result<Value, String>| r.map(|v| v.to_string());
    match call {
        Call::List => text(p::plugin_list().await),
        Call::Install(id) => text(ops_shim::install_plugin(id).await),
        Call::Add(url, enable) => p::plugin_add(url, enable).await,
        Call::SetEnabled(id, on) => p::plugin_set_enabled(id, on).await,
        Call::Update(id) => p::plugin_update(Some(id)).await,
        Call::Remove(id) => p::plugin_remove(id).await,
        Call::Restore => p::plugin_restore().await,
        Call::Create {
            id,
            name,
            kinds,
            dir,
        } => p::plugin_create(id, name, kinds, dir).await,
        Call::Set { id, key, value } => p::plugin_set(id, key, value).await,
        Call::Place(id, pl) => {
            p::plugin_place(
                id,
                None,
                pl.visible,
                pl.pinned,
                pl.pin_level,
                pl.locked,
                pl.reset.then_some(true),
            )
            .await
        }
        Call::Bar(id, on) => p::plugin_bar(id, on).await,
        Call::Arrange => p::plugin_arrange().await.map(|()| String::new()),
    }
}

/// `call` on `backend`, as a `Task`; the demo back end answers from its copy
/// of the dev mock's plugins.
pub fn call(
    backend: &Backend,
    demo: Option<&mut Value>,
    call: Call,
) -> Task<Result<String, String>> {
    if let (Backend::Demo(_), Some(state)) = (backend, demo) {
        if call == Call::List {
            // the scenes' states: a list that never comes, or no ewe-plugin
            if state.get("__wait").is_some() {
                return Task::future(async {
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                    Err(String::new())
                });
            }
            if let Some(e) = state.get("__error").and_then(Value::as_str) {
                return Task::done(Err(e.to_string()));
            }
        }
        return Task::done(super::plugins_demo::answer(state, &call));
    }
    Task::future(execute(call))
}

// ── the page ────────────────────────────────────────────────────────────────

/// Which sheet is open beside the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sheet {
    /// A plugin's sheet.
    Plugin(String),
    Add,
    New,
}

/// What the page does.
#[derive(Debug, Clone)]
pub enum Msg {
    /// Read the list again (the page shown, the window focused, a minute
    /// gone, a command done): never while a command runs.
    Load,
    Listed(Result<Value, String>),
    Show(Filter),
    /// Open a plugin's sheet (its row, ⋯ → Options…).
    Open(String),
    CloseSheet,
    SetEnabled(String, bool),
    Install(String),
    Update(String),
    /// Remove: the first press arms it, the second removes.
    Remove(String),
    /// ⋯ → Remove…: the sheet, with Remove armed.
    RemoveFromMenu(String),
    Disarm(String),
    RestoreAll,
    /// A command ended: the toast's words when it went well.
    Ran {
        ok: Option<String>,
        result: Result<String, String>,
    },
    /// An option changed (written once it settles).
    Set {
        id: String,
        key: String,
        value: String,
    },
    /// An option's pause is over: write it if `seq` is still its newest.
    Settled {
        id: String,
        key: String,
        seq: u64,
    },
    /// An option was written.
    Written {
        id: String,
        key: String,
        result: Result<String, String>,
    },
    /// A text or number option typed (written on Enter, or when its sheet goes).
    Draft {
        id: String,
        key: String,
        text: String,
    },
    Commit {
        id: String,
        key: String,
    },
    /// A colour option's popover.
    PickColor(Option<String>),
    ShowInBar(String),
    Place {
        id: String,
        place: Place,
        ok: String,
    },
    Arrange(String),
    /// The re-read after a command or a write, if `seq` is the newest.
    Reread(u64),
    // the Add plugin sheet
    OpenAdd,
    Url(String),
    EnableNew(bool),
    Add,
    // the New plugin sheet
    OpenNew,
    NewId(String),
    NewName(String),
    NewKind(usize, bool),
    PickDir,
    DirPicked(Option<PathBuf>),
    Create,
    Created(Result<String, String>),
}

/// The page's state (Plugins.svelte's variables).
#[derive(Debug, Clone, Default)]
pub struct Plugins {
    /// The last `list --json`, read into groups.
    pub listing: Option<Listing>,
    pub loaded: bool,
    /// Why there is no list (an old desktop, mostly).
    pub error: String,
    pub show: Filter,
    pub sheet: Option<Sheet>,
    /// The id (or `add` / `restore` / `create`) with a command in flight.
    pub busy: String,
    /// The id whose Remove is armed.
    pub confirming: Option<String>,
    /// `komble --options=<id>`: open that sheet once the list is read.
    pub pending_options: Option<String>,
    // Add plugin
    pub url: String,
    pub enable_new: bool,
    // New plugin
    pub new_id: String,
    pub new_name: String,
    pub new_kinds: [bool; 8],
    pub new_dir: String,
    /// Options typed but not written yet: (id, key) → text. A pick (switch,
    /// segment, select) shows here at once and goes when the list is read.
    pub drafts: HashMap<(String, String), String>,
    /// The colour option whose popover is open: `id\nkey`.
    pub color_open: Option<String>,
    /// Each option's newest change (its pause is running).
    settle: HashMap<(String, String), u64>,
    /// Options waiting to be written, one after another.
    queue: VecDeque<(String, String, String)>,
    writing: bool,
    seq: u64,
    reread: u64,
    /// The demo back end's plugins (the dev mock's, changed by the calls).
    pub demo: Option<Value>,
    /// What was asked of `ewe-plugin`, newest last (the last 64): tests and
    /// the shot log read it.
    pub calls: Vec<Call>,
    /// The last toast this slice put up, as worded (`**bold**` and all):
    /// tests read it (a toast's bold parts are spans the simulator cannot
    /// find as one text).
    pub said: String,
}

impl Plugins {
    pub fn new() -> Plugins {
        Plugins {
            enable_new: true,
            new_kinds: [true, false, false, false, false, false, false, false],
            ..Plugins::default()
        }
    }

    /// The plugin whose sheet is open.
    pub fn current(&self) -> Option<&Entry> {
        match &self.sheet {
            Some(Sheet::Plugin(id)) => self.listing.as_ref()?.entry(id),
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<&str> {
        match &self.sheet {
            Some(Sheet::Plugin(id)) => Some(id),
            _ => None,
        }
    }

    /// The groups as the filter leaves them.
    pub fn shown(&self) -> (Vec<&Entry>, Vec<&Entry>, Vec<&Entry>) {
        let Some(l) = &self.listing else {
            return Default::default();
        };
        let f = self.show;
        (
            l.ewe.iter().filter(|e| f.keeps(e)).collect(),
            l.others.iter().filter(|e| f.keeps(e)).collect(),
            l.elsewhere.iter().filter(|e| f.keeps(e)).collect(),
        )
    }

    /// The value an option shows: what was just picked or typed, else the
    /// plugin's.
    pub fn value(&self, id: &str, live: &Live, key: &str) -> Option<Value> {
        match self.drafts.get(&(id.to_string(), key.to_string())) {
            Some(d) => Some(Value::String(d.clone())),
            None => live.values.get(key).cloned(),
        }
    }

    /// A bool option's switch.
    pub fn on(&self, id: &str, live: &Live, key: &str) -> bool {
        match self.drafts.get(&(id.to_string(), key.to_string())) {
            Some(d) => d == "true",
            None => truthy(live.values.get(key)),
        }
    }

    /// The newest change of an option whose pause is running (its
    /// `Settled` carries this).
    pub fn settling(&self, id: &str, key: &str) -> Option<u64> {
        self.settle.get(&(id.to_string(), key.to_string())).copied()
    }

    /// Options waiting for the write in flight.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// The New plugin form is complete.
    pub fn can_create(&self) -> bool {
        self.busy != "create" && !self.new_id.trim().is_empty() && !self.new_dir.is_empty()
    }

    fn log(&mut self, c: &Call) {
        if self.calls.len() >= 64 {
            self.calls.remove(0);
        }
        self.calls.push(c.clone());
    }
}

fn plugins_msg(m: Msg) -> Message {
    Message::Plugins(m)
}

/// The toast tones 0.28 used (stores.js `toast(message, type, ms)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    Success,
    Info,
    Warning,
    Error,
}

/// A toast as the page worded it: `**name**` set in weight 600; an info
/// toast that ends in "…" is ongoing (a spinner).
pub fn say(app: &mut Komble, tone: Say, message: impl Into<String>, ms: Option<u64>) {
    let message: String = message.into();
    app.plugins.said = message.clone();
    let ongoing = tone == Say::Info && message.trim_end().ends_with('…');
    let ms = ms.unwrap_or(if tone == Say::Error { 8000 } else { 5000 });
    let mut t = ewe::widget::toast(message);
    t = match tone {
        Say::Success => t.success(),
        Say::Error => t.danger(),
        Say::Warning => t.icon("alert-triangle").tone(Tone::Warning),
        Say::Info if ongoing => t.busy(),
        Say::Info => t.icon("info"),
    };
    app.toasts.push(t.timeout(Duration::from_millis(ms)));
}

fn later(d: Duration, m: Msg) -> Task<Message> {
    Task::future(async move {
        tokio::time::sleep(d).await;
        plugins_msg(m)
    })
}

/// The list, read (the page mounts it: `onMount(load)`).
pub fn load(app: &mut Komble) -> Task<Message> {
    if app.plugins.demo.is_none()
        && let Backend::Demo(_) = app.backend
    {
        app.plugins.demo = Some(super::plugins_demo::state(app.launch.shot.as_deref()));
    }
    app.plugins.log(&Call::List);
    call(&app.backend, app.plugins.demo.as_mut(), Call::List).map(|r| {
        plugins_msg(Msg::Listed(r.and_then(|s| {
            serde_json::from_str(&s).map_err(|_| "ewe-plugin: unreadable reply".to_string())
        })))
    })
}

/// The page was opened: a fresh look at it (the Svelte page mounted anew:
/// the filter, sheets and the armed Remove start over; a command in flight
/// keeps its busy flag), and the list read.
pub fn shown(app: &mut Komble) -> Task<Message> {
    let p = &mut app.plugins;
    p.show = Filter::All;
    p.sheet = None;
    p.confirming = None;
    p.color_open = None;
    load(app)
}

/// The window came back: the list again (a terminal, a restore in ewe Sync),
/// never while a command runs.
pub fn focused(app: &mut Komble) -> Task<Message> {
    if app.page == Page::Plugins && app.plugins.busy.is_empty() {
        load(app)
    } else {
        Task::none()
    }
}

/// Once a minute while the page is open.
pub fn subscription(app: &Komble) -> Subscription<Message> {
    if app.page == Page::Plugins {
        ewe::iced::time::every(Duration::from_secs(60)).map(|_| plugins_msg(Msg::Load))
    } else {
        Subscription::none()
    }
}

/// Esc: the open sheet closes (and the colour popover first).
pub fn escape(app: &mut Komble) -> Task<Message> {
    if app.plugins.color_open.take().is_some() {
        return Task::none();
    }
    close_sheet(app)
}

/// The sheet goes: what was typed in its fields is written first (the
/// fields' `change` fired on blur in 0.28).
fn close_sheet(app: &mut Komble) -> Task<Message> {
    let id = app.plugins.selected().map(String::from);
    app.plugins.sheet = None;
    app.plugins.color_open = None;
    match id {
        Some(id) => commit_drafts(app, &id),
        None => Task::none(),
    }
}

fn commit_drafts(app: &mut Komble, id: &str) -> Task<Message> {
    let typed: Vec<(String, String)> = app
        .plugins
        .drafts
        .keys()
        .filter(|(i, k)| i == id && !app.plugins.settle.contains_key(&(i.clone(), k.clone())))
        .filter(|(i, k)| is_typed(app, i, k))
        .cloned()
        .collect();
    Task::batch(
        typed
            .into_iter()
            .map(|(id, key)| update(app, Msg::Commit { id, key })),
    )
}

/// A text, number or colour option (a draft of one waits for Enter).
fn is_typed(app: &Komble, id: &str, key: &str) -> bool {
    app.plugins
        .listing
        .as_ref()
        .and_then(|l| l.entry(id))
        .and_then(|e| e.live.as_ref())
        .and_then(|l| l.schema.iter().find(|s| s.key == key))
        .is_some_and(|s| matches!(s.kind, Kind::Int | Kind::Text | Kind::Color))
}

/// `run(id, fn, okMsg)`: one command at a time, its toast, the list again.
fn run(app: &mut Komble, id: &str, c: Call, ok: Option<String>) -> Task<Message> {
    if !app.plugins.busy.is_empty() {
        return Task::none();
    }
    app.plugins.busy = id.to_string();
    app.plugins.log(&c);
    call(&app.backend, app.plugins.demo.as_mut(), c).map(move |result| {
        plugins_msg(Msg::Ran {
            ok: ok.clone(),
            result,
        })
    })
}

fn reread(app: &mut Komble) -> Task<Message> {
    app.plugins.reread += 1;
    later(REREAD, Msg::Reread(app.plugins.reread))
}

fn name_of(app: &Komble, id: &str) -> String {
    app.plugins
        .listing
        .as_ref()
        .and_then(|l| l.entry(id))
        .map(|e| e.name.clone())
        .unwrap_or_else(|| id.to_string())
}

/// The page's messages.
pub fn update(app: &mut Komble, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => {
            if app.plugins.busy.is_empty() {
                load(app)
            } else {
                Task::none()
            }
        }
        Msg::Listed(r) => {
            let p = &mut app.plugins;
            p.loaded = true;
            match r {
                Ok(v) => {
                    p.listing = Some(Listing::of(&v));
                    p.error.clear();
                    // a pick shows until the plugin's own value is back
                    p.drafts.retain(|k, _| p.settle.contains_key(k));
                    if let Some(id) = p.selected().map(String::from)
                        && p.listing.as_ref().and_then(|l| l.entry(&id)).is_none()
                    {
                        p.sheet = None;
                    }
                }
                Err(e) => {
                    p.listing = None;
                    p.error = e;
                }
            }
            take_options(app);
            Task::none()
        }
        Msg::Show(f) => {
            app.plugins.show = f;
            Task::none()
        }
        Msg::Open(id) => {
            let before = app.plugins.selected().map(String::from);
            let commit = match before {
                Some(b) if b != id => commit_drafts(app, &b),
                _ => Task::none(),
            };
            app.plugins.color_open = None;
            app.plugins.sheet = Some(Sheet::Plugin(id));
            commit
        }
        Msg::CloseSheet => close_sheet(app),
        Msg::SetEnabled(id, on) => {
            let name = name_of(app, &id);
            let ok = format!(
                "{} **{name}**. The shell is restarting.",
                if on { "Turned on" } else { "Turned off" }
            );
            run(app, &id.clone(), Call::SetEnabled(id, on), Some(ok))
        }
        Msg::Install(id) => {
            let Some(e) = app
                .plugins
                .listing
                .as_ref()
                .and_then(|l| l.entry(&id))
                .cloned()
            else {
                return Task::none();
            };
            if !app.plugins.busy.is_empty() {
                return Task::none();
            }
            if e.state == State::Missing {
                let ok = format!("Restored **{}**", e.name);
                return run(app, &id, Call::Add(e.source.clone(), e.enabled), Some(ok));
            }
            let pkgs = e
                .missing
                .as_ref()
                .map(|m| m.packages.clone())
                .unwrap_or_default();
            if !pkgs.is_empty() {
                say(
                    app,
                    Say::Info,
                    format!(
                        "Installing {} first. You may be asked for your password…",
                        pkgs.join(", ")
                    ),
                    Some(15000),
                );
            }
            let ok = format!("Installed **{}**. The shell is restarting.", e.name);
            run(app, &id, Call::Install(id.clone()), Some(ok))
        }
        Msg::Update(id) => run(app, &id.clone(), Call::Update(id), None),
        Msg::Remove(id) => {
            if app.plugins.confirming.as_deref() != Some(&id) {
                app.plugins.confirming = Some(id.clone());
                return later(ARMED, Msg::Disarm(id));
            }
            app.plugins.confirming = None;
            let Some(e) = app
                .plugins
                .listing
                .as_ref()
                .and_then(|l| l.entry(&id))
                .cloned()
            else {
                return Task::none();
            };
            let in_catalog = app
                .plugins
                .listing
                .as_ref()
                .is_some_and(|l| l.ewe.iter().any(|x| x.id == id));
            let after = if e.place == Where::Ewe && in_catalog {
                format!("Removed **{}**. Install brings it back any time.", e.name)
            } else if e.place == Where::Ewe {
                format!(
                    "Removed **{}**. ewe updates leave it out; ewe-plugin seed --restore {} brings it back.",
                    e.name, e.id
                )
            } else {
                format!("Removed **{}**", e.name)
            };
            run(app, &id, Call::Remove(id.clone()), Some(after))
        }
        Msg::RemoveFromMenu(id) => {
            let open = update(app, Msg::Open(id.clone()));
            app.plugins.confirming = Some(id.clone());
            Task::batch([open, later(ARMED, Msg::Disarm(id))])
        }
        Msg::Disarm(id) => {
            if app.plugins.confirming.as_deref() == Some(&id) {
                app.plugins.confirming = None;
            }
            Task::none()
        }
        Msg::RestoreAll => run(
            app,
            "restore",
            Call::Restore,
            Some("Restored the plugins".into()),
        ),
        Msg::Ran { ok, result } => {
            match result {
                Ok(out) => {
                    let words = ok
                        .or_else(|| {
                            out.lines()
                                .last()
                                .map(str::to_string)
                                .filter(|l| !l.is_empty())
                        })
                        .unwrap_or_else(|| "Done".into());
                    let adding = app.plugins.busy == "add";
                    say(app, Say::Success, words, None);
                    if adding {
                        app.plugins.url.clear();
                        if app.plugins.sheet == Some(Sheet::Add) {
                            app.plugins.sheet = None;
                        }
                    }
                }
                Err(e) => say(app, Say::Error, e, Some(8000)),
            }
            app.plugins.busy.clear();
            reread(app)
        }
        Msg::Reread(seq) => {
            if seq == app.plugins.reread {
                load(app)
            } else {
                Task::none()
            }
        }
        Msg::Set { id, key, value } => {
            app.plugins.seq += 1;
            let seq = app.plugins.seq;
            app.plugins.drafts.insert((id.clone(), key.clone()), value);
            app.plugins.settle.insert((id.clone(), key.clone()), seq);
            later(SETTLE, Msg::Settled { id, key, seq })
        }
        Msg::Settled { id, key, seq } => {
            let k = (id.clone(), key.clone());
            if app.plugins.settle.get(&k) != Some(&seq) {
                return Task::none();
            }
            app.plugins.settle.remove(&k);
            let value = app.plugins.drafts.get(&k).cloned().unwrap_or_default();
            app.plugins.queue.push_back((id, key, value));
            write_next(app)
        }
        Msg::Written { id, key, result } => {
            app.plugins.writing = false;
            match result {
                Ok(_) => {
                    let e = app.plugins.listing.as_ref().and_then(|l| l.entry(&id));
                    let label = e
                        .and_then(|e| e.live.as_ref())
                        .and_then(|l| l.schema.iter().find(|s| s.key == key))
                        .map(|s| s.label.clone())
                        .unwrap_or_else(|| key.clone());
                    let name = e
                        .and_then(|e| e.live.as_ref())
                        .map(|l| l.name.clone())
                        .unwrap_or_else(|| id.clone());
                    say(
                        app,
                        Say::Success,
                        format!("Saved **{label}** for {name}"),
                        None,
                    );
                }
                Err(e) => {
                    // the plugin's own value shows again
                    app.plugins.drafts.remove(&(id, key));
                    say(app, Say::Error, e, Some(8000));
                }
            }
            let next = write_next(app);
            if app.plugins.writing {
                next
            } else {
                reread(app)
            }
        }
        Msg::Draft { id, key, text } => {
            app.plugins.drafts.insert((id, key), text);
            Task::none()
        }
        Msg::Commit { id, key } => {
            let k = (id.clone(), key.clone());
            let Some(text) = app.plugins.drafts.get(&k).cloned() else {
                return Task::none();
            };
            let unchanged = app
                .plugins
                .listing
                .as_ref()
                .and_then(|l| l.entry(&id))
                .and_then(|e| e.live.as_ref())
                .is_some_and(|l| value_text(l.values.get(&key)) == text);
            if unchanged {
                app.plugins.drafts.remove(&k);
                return Task::none();
            }
            update(
                app,
                Msg::Set {
                    id,
                    key,
                    value: text,
                },
            )
        }
        Msg::PickColor(open) => {
            app.plugins.color_open = open;
            Task::none()
        }
        Msg::ShowInBar(id) => {
            let Some(e) = app
                .plugins
                .listing
                .as_ref()
                .and_then(|l| l.entry(&id))
                .cloned()
            else {
                return Task::none();
            };
            let Some(shown) = e.live.as_ref().and_then(|l| l.bar) else {
                return Task::none();
            };
            let ok = if shown {
                format!("**{}** is hidden from the bar", e.name)
            } else {
                format!("**{}** is back in the bar", e.name)
            };
            run(app, &id, Call::Bar(id.clone(), !shown), Some(ok))
        }
        Msg::Place { id, place, ok } => run(app, &id.clone(), Call::Place(id, place), Some(ok)),
        Msg::Arrange(id) => run(
            app,
            &id,
            Call::Arrange,
            Some("Arrange mode: drag widgets on the desktop, then press Esc".into()),
        ),
        Msg::OpenAdd => {
            let commit = close_sheet(app);
            app.plugins.sheet = Some(Sheet::Add);
            commit
        }
        Msg::Url(u) => {
            app.plugins.url = u;
            Task::none()
        }
        Msg::EnableNew(on) => {
            app.plugins.enable_new = on;
            Task::none()
        }
        Msg::Add => {
            let u = app.plugins.url.trim().to_string();
            if u.is_empty() || app.plugins.busy == "add" {
                return Task::none();
            }
            let enable = app.plugins.enable_new;
            run(app, "add", Call::Add(u, enable), None)
        }
        Msg::OpenNew => {
            let commit = close_sheet(app);
            app.plugins.sheet = Some(Sheet::New);
            commit
        }
        Msg::NewId(v) => {
            app.plugins.new_id = v;
            Task::none()
        }
        Msg::NewName(v) => {
            app.plugins.new_name = v;
            Task::none()
        }
        Msg::NewKind(i, on) => {
            if let Some(k) = app.plugins.new_kinds.get_mut(i) {
                *k = on;
            }
            Task::none()
        }
        Msg::PickDir => {
            let req = ewe::dialog::OpenRequest {
                title: "Create the plugin in…".into(),
                ..Default::default()
            };
            ewe::dialog::open_folder(req).map(|d| plugins_msg(Msg::DirPicked(d)))
        }
        Msg::DirPicked(d) => {
            if let Some(d) = d {
                app.plugins.new_dir = d.to_string_lossy().into_owned();
            }
            Task::none()
        }
        Msg::Create => {
            let p = &app.plugins;
            let kinds: Vec<String> = NEW_KINDS
                .iter()
                .zip(p.new_kinds)
                .filter(|(_, on)| *on)
                .map(|((k, _), _)| k.to_string())
                .collect();
            if p.new_id.trim().is_empty()
                || kinds.is_empty()
                || p.new_dir.is_empty()
                || !p.busy.is_empty()
            {
                return Task::none();
            }
            let c = Call::Create {
                id: p.new_id.trim().to_string(),
                name: p.new_name.clone(),
                kinds,
                dir: p.new_dir.clone(),
            };
            app.plugins.busy = "create".into();
            app.plugins.log(&c);
            call(&app.backend, app.plugins.demo.as_mut(), c).map(|r| plugins_msg(Msg::Created(r)))
        }
        Msg::Created(r) => {
            app.plugins.busy.clear();
            let open = match r {
                Ok(dest) => {
                    say(
                        app,
                        Say::Success,
                        format!(
                            "Created **{dest}**, a git repository. Edit the QML, then try it with ewe-plugin dev or push it."
                        ),
                        Some(9000),
                    );
                    if app.plugins.sheet == Some(Sheet::New) {
                        app.plugins.sheet = None;
                    }
                    app.plugins.new_id.clear();
                    app.plugins.new_name.clear();
                    match app.backend {
                        Backend::Real(_) => {
                            ewe::desktop::open(dest).map(|_| Message::Opened(Ok(())))
                        }
                        Backend::Demo(_) => Task::none(),
                    }
                }
                Err(e) => {
                    say(app, Say::Error, e, Some(8000));
                    Task::none()
                }
            };
            Task::batch([open, reread(app)])
        }
    }
}

/// The next option write, if none is in flight.
fn write_next(app: &mut Komble) -> Task<Message> {
    if app.plugins.writing {
        return Task::none();
    }
    let Some((id, key, value)) = app.plugins.queue.pop_front() else {
        return Task::none();
    };
    app.plugins.writing = true;
    let c = Call::Set {
        id: id.clone(),
        key: key.clone(),
        value,
    };
    app.plugins.log(&c);
    call(&app.backend, app.plugins.demo.as_mut(), c).map(move |result| {
        plugins_msg(Msg::Written {
            id: id.clone(),
            key: key.clone(),
            result,
        })
    })
}

/// `komble --options=<id>`: that plugin's sheet once the list is read.
fn take_options(app: &mut Komble) {
    let Some(id) = app.plugins.pending_options.clone() else {
        return;
    };
    let Some(listing) = &app.plugins.listing else {
        return;
    };
    app.plugins.pending_options = None;
    if listing.entry(&id).is_some() {
        app.plugins.sheet = Some(Sheet::Plugin(id));
    } else {
        say(
            app,
            Say::Info,
            format!("{id} isn’t a plugin this machine knows. Add it with Add plugin…"),
            None,
        );
    }
}

// ── scenes ──────────────────────────────────────────────────────────────────

/// Scroll a page to its end, once the frame with its content is laid out.
pub fn to_end(id: &'static str) -> Task<Message> {
    Task::future(async {
        tokio::time::sleep(Duration::from_millis(300)).await; // ewe-lint: allow
    })
    .then(move |()| ewe::iced::widget::operation::snap_to_end(id))
}

/// `--shot=plugins…`: the page as `scripts/mock-shots.sh` clicks it (the dev
/// mock's `pane=Plugins` with `options=`, `sheet=`, `noplugins`), and the
/// states that set has no reference for: `-sheet-<id's last part>` (any
/// plugin's sheet; `-armed`: Remove pressed once), `-on`, `-off`, `-oldewe`,
/// `-safemode`, `-error`, `-loading`.
pub fn scene(app: &mut Komble, base: &str) -> Option<Task<Message>> {
    let rest = base.strip_prefix("plugins")?;
    let mut demo = super::plugins_demo::state(Some(base));
    match rest {
        "-loading" => demo["__wait"] = Value::Bool(true),
        "-error" => {
            demo["__error"] = Value::String(
                "ewe-plugin is not installed — the desktop needs ewe 0.14 or newer".into(),
            )
        }
        "-safemode" => {
            demo["safeMode"] = Value::Bool(true);
            demo["suspects"] = serde_json::json!(["acme.clock", "ewe.sysmon"]);
        }
        _ => {}
    }
    app.plugins.demo = Some(demo);
    let listed = match rest {
        "-loading" => {
            app.plugins.loaded = false;
            return Some(Task::none());
        }
        _ => {
            let r = call(&app.backend, app.plugins.demo.as_mut(), Call::List);
            r.map(|r| {
                plugins_msg(Msg::Listed(r.and_then(|s| {
                    serde_json::from_str(&s).map_err(|_| "ewe-plugin: unreadable reply".to_string())
                })))
            })
        }
    };
    let then: Task<Message> = match rest {
        "-end" | "-none" => to_end(crate::view::plugins::SCROLL),
        "-add" => Task::done(plugins_msg(Msg::OpenAdd)),
        "-new" => Task::done(plugins_msg(Msg::OpenNew)),
        "-on" => Task::done(plugins_msg(Msg::Show(Filter::On))),
        "-off" => Task::done(plugins_msg(Msg::Show(Filter::Off))),
        r if r.starts_with("-sheet-") => {
            let which = r.trim_start_matches("-sheet-");
            let (which, armed) = match which.strip_suffix("-armed") {
                Some(w) => (w, true),
                None => (which, false),
            };
            let id = super::plugins_demo::id_of(which);
            let open = Task::done(plugins_msg(Msg::Open(id.clone())));
            if armed {
                open.chain(Task::done(plugins_msg(Msg::Remove(id))))
            } else {
                open
            }
        }
        _ => Task::none(),
    };
    Some(Task::batch([listed, then]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn listing() -> Listing {
        Listing::of(&super::super::plugins_demo::state(None))
    }

    #[test]
    fn the_groups_are_the_pages() {
        let l = listing();
        assert_eq!(l.ewe.len(), 14);
        assert_eq!(
            l.others.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["acme.clock", "me.weather"]
        );
        assert_eq!(l.elsewhere.len(), 1);
        assert!(l.elsewhere[0].fetchable);
        assert_eq!(l.fetchable(), 1);
        assert!(l.has_catalog);
    }

    #[test]
    fn entries_read_as_the_page_read_them() {
        let l = listing();
        let vpn = l.entry("ewe.vpn").unwrap();
        assert_eq!(vpn.state, State::Available);
        assert_eq!(vpn.needs_label(), "Needs networkmanager-l2tp");
        assert_eq!(vpn.icon, "shield-check");
        let phone = l.entry("ewe.phone").unwrap();
        assert_eq!(phone.needs_label(), "Needs kdeconnect");
        let dock = l.entry("ewe.dock").unwrap();
        assert!(dock.lit());
        assert_eq!(dock.subtitle(), "1.1.0 · From ewe");
        assert_eq!(dock.live.as_ref().unwrap().schema.len(), 3);
        assert_eq!(dock.live.as_ref().unwrap().bar, None, "bar: null");
        let sysmon = l.entry("ewe.sysmon").unwrap();
        assert_eq!(sysmon.live.as_ref().unwrap().bar, Some(true));
        assert!(
            !sysmon
                .live
                .as_ref()
                .unwrap()
                .widget
                .as_ref()
                .unwrap()
                .visible
        );
        assert_eq!(sysmon.needs_list(), ["sh"]);
        let music = l.entry("ewe.media").unwrap();
        assert_eq!(music.live.as_ref().unwrap().bar, None, "toggle: false");
        let weather = l.entry("me.weather").unwrap();
        assert!(weather.broken());
        assert_eq!(weather.desc(), "manifest.json: missing “entry”");
        assert_eq!(weather.tag(), "Hand-made");
        assert_eq!(weather.subtitle(), "Hand-made");
        let clock = l.entry("acme.clock").unwrap();
        assert_eq!(clock.place, Where::Git);
        assert_eq!(clock.subtitle(), "0.3.1 · github.com/acme/ewe-big-clock");
        assert_eq!(clock.icon, "puzzle");
        let notes = l.entry("acme.notes").unwrap();
        assert_eq!(notes.tag(), "Was on");
        assert_eq!(notes.desc(), "https://github.com/acme/ewe-notes.git");
        assert!(notes.can_install());
    }

    #[test]
    fn filters_keep_what_the_page_kept() {
        let mut p = Plugins::new();
        p.listing = Some(listing());
        p.show = Filter::On;
        let (a, b, c) = p.shown();
        assert!(a.iter().all(|e| e.state == State::Installed && e.enabled));
        assert_eq!(b.len(), 1, "Big clock is on, Weather off");
        assert!(c.is_empty());
        p.show = Filter::Off;
        let (a, b, c) = p.shown();
        assert!(a.iter().all(|e| e.state == State::Available));
        assert!(b.is_empty());
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn an_older_ewe_has_no_from_ewe_group() {
        let l = Listing::of(&json!({
            "plugins": [{"id": "acme.clock", "installed": true, "git": true, "enabled": true}],
            "missing": []
        }));
        assert!(l.ewe.is_empty());
        assert!(!l.has_catalog);
        assert_eq!(l.others.len(), 1);
    }

    #[test]
    fn words() {
        assert_eq!(choice_label("small"), "Small");
        assert_eq!(choice_label("1password"), "1password");
        assert_eq!(choice_label("MB/s"), "MB/s");
        assert_eq!(short_url("git@github.com:acme/x.git"), "github.com/acme/x");
        assert_eq!(short_url("ssh://host/x"), "host/x");
        assert_eq!(kind_words("quick-page"), "Page in Quick settings");
        assert_eq!(kind_words("weird"), "weird");
        assert_eq!(value_text(Some(&json!(100))), "100");
        assert_eq!(value_text(Some(&json!(true))), "true");
        assert!(truthy(Some(&json!(true))) && !truthy(Some(&json!(false))));
        assert_eq!(theme_icon("icApps"), "grid-3-x-3");
        assert_eq!(theme_icon("nonsense"), "puzzle");
    }
}
