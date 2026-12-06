//! The demo back end: the answers `dev-mock.html` gives the Tauri page,
//! so `--shot=<scene>` and the tests draw the same states the reference
//! screenshots of the old app show — nothing is read from the system and
//! nothing is installed. eep's apps are those of `.dev-mock/eep/available.json`
//! (an eep release's catalog); their icons are drawn from the folder named by
//! `KOMBLE_DEMO_ICONS` when it is set (`.dev-mock/eep/icons`), else the
//! initial.

use serde_json::{Value, json};

use super::item::Item;

/// Which states the demo answers with (dev-mock.html's query parameters).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Demo {
    /// `?loading`: the catalog never answers.
    pub loading: bool,
    /// `?picks`: apps picked while installing ewe wait.
    pub picks: bool,
    /// `?nomanifest`: ewe.conf has no app list.
    pub no_manifest: bool,
    /// `?noeep`: eep is not on PATH.
    pub no_eep: bool,
    /// `?eepdown`: eep cannot read its app list.
    pub eep_down: bool,
    /// `?empty`: nothing installed.
    pub empty: bool,
    /// `?needs`: Stremio Enhanced installed without its streaming server.
    pub needs: bool,
    // ---- the ops' stand-in (app/src/ops.rs `fake`) ----
    /// A transaction stops halfway and waits there (a `--shot` of its progress).
    pub hold: bool,
    /// `?eepfail=<verb>` and the like: that transaction fails (install,
    /// update, remove, package, appimage).
    pub fail: String,
    /// `?dialog=conflict`: the system upgrade meets pacman's question.
    pub conflict: bool,
    /// `?dialog=restart`: what `restart_state` answers (reboot, komble; "" = none).
    pub restart: String,
    // ---- Installed and Updates ----
    /// `?nocards`: eep cannot list Applications (Installed keeps its lists).
    pub no_cards: bool,
    /// `?uptodate`: no updates anywhere (Updates' empty states).
    pub up_to_date: bool,
    /// `?eepfail=start`: starting an app from Installed fails with eep's words.
    pub fail_start: bool,
}

/// The AM catalog of the mock (`app(...)` in dev-mock.html): no icons.
pub fn catalog() -> Vec<Item> {
    let app = |id: &str, name: &str, desc: &str, cats: &[&str], author: &str| {
        let c = komble_core::catalog::CatalogItem {
            id: id.into(),
            name: name.into(),
            description: Some(desc.into()),
            categories: cats.iter().map(|s| s.to_string()).collect(),
            authors: vec![komble_core::catalog::Author {
                name: Some(author.into()),
                url: None,
            }],
            license: None,
            github: None,
            download: None,
            icon: Some(String::new()),
            screenshots: Vec::new(),
            source: "am".into(),
        };
        let mut i = Item::from_catalog(&c);
        i.version = "1.0".into();
        i
    };
    vec![
        app(
            "zed",
            "Zed",
            "A high-performance, multiplayer code editor from the creators of Atom.",
            &["Development"],
            "Zed Industries",
        ),
        app(
            "obsidian",
            "Obsidian",
            "A private and flexible note-taking app that adapts to the way you think.",
            &["Office"],
            "Obsidian",
        ),
        app(
            "kdenlive",
            "Kdenlive",
            "Free and open source video editor.",
            &["Video", "AudioVideo"],
            "KDE",
        ),
        app(
            "krita",
            "Krita",
            "Digital painting, creative freedom.",
            &["Graphics"],
            "KDE",
        ),
        app(
            "inkscape",
            "Inkscape",
            "Draw freely with a professional vector graphics editor.",
            &["Graphics"],
            "Inkscape project",
        ),
        app(
            "joplin",
            "Joplin",
            "A note-taking and to-do app with synchronisation.",
            &["Office"],
            "Laurent Cozic",
        ),
        app(
            "freetube",
            "FreeTube",
            "A private YouTube client for the desktop.",
            &["Video"],
            "FreeTube team",
        ),
        app(
            "bitwarden",
            "Bitwarden",
            "A secure and free password manager for all of your devices.",
            &["Utility"],
            "Bitwarden Inc.",
        ),
        app(
            "losslesscut",
            "LosslessCut",
            "The swiss army knife of lossless video and audio editing.",
            &["Video"],
            "mifi",
        ),
    ]
}

/// `eep available` for the mock's release (`.dev-mock/eep/available.json`),
/// as eep.rs hands it to the page.
pub fn eep_available(d: &Demo) -> Value {
    if d.no_eep {
        return json!({ "available": false });
    }
    if d.eep_down {
        return json!({ "available": true, "apps": [], "error": "http://10.0.2.2:8000/channels/nixos-unstable.json not found (is the eep server right? see `eep doctor`)" });
    }
    let icons = std::env::var_os("KOMBLE_DEMO_ICONS").map(std::path::PathBuf::from);
    let icon = |f: &str| match (&icons, f) {
        (Some(dir), f) if !f.is_empty() => dir.join(f).to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let installed = |v: &str| {
        if d.empty || v.is_empty() {
            Value::Null
        } else {
            json!(v)
        }
    };
    let update = |u: bool| !d.empty && !d.up_to_date && u;
    let apps = [
        (
            "calculator",
            "Calculator",
            "gui",
            "51.1",
            361_395_480u64,
            1_036_038_448u64,
            "",
            false,
            "https://apps.gnome.org/Calculator/",
            "Application that solves mathematical equations and is suitable as a default application in a Desktop environment",
            "calculator.svg",
        ),
        (
            "firefox",
            "Firefox",
            "gui",
            "160.0.1",
            470_707_561,
            1_599_532_304,
            "159.0.2",
            true,
            "http://www.mozilla.com/en-US/firefox/",
            "Web browser built from Firefox source tree",
            "firefox.png",
        ),
        (
            "gimp",
            "GIMP",
            "gui",
            "3.2.8",
            619_118_833,
            1_981_848_848,
            "",
            false,
            "https://www.gimp.org/",
            "GNU Image Manipulation Program",
            "gimp.svg",
        ),
        (
            "libreoffice",
            "LibreOffice",
            "gui",
            "26.8.3.1",
            727_184_529,
            2_838_497_864,
            "26.8.3.1",
            true,
            "https://libreoffice.org/",
            "Comprehensive, professional-quality productivity suite, a variant of openoffice.org",
            "libreoffice.svg",
        ),
        (
            "ripgrep",
            "ripgrep",
            "cli",
            "15.2.0",
            17_689_528,
            58_410_560,
            "15.2.0",
            false,
            "https://github.com/BurntSushi/ripgrep",
            "Utility that combines the usability of The Silver Searcher with the raw speed of grep",
            "",
        ),
        (
            "telegram",
            "Telegram",
            "gui",
            "7.4.4",
            580_395_574,
            2_074_552_408,
            "",
            false,
            "https://desktop.telegram.org/",
            "Telegram Desktop messaging app",
            "telegram.png",
        ),
        (
            "vlc",
            "VLC",
            "gui",
            "3.0.24",
            354_219_110,
            1_123_775_824,
            "",
            false,
            "https://www.videolan.org/vlc/",
            "Cross-platform media player and streaming server",
            "vlc.png",
        ),
        (
            "vscodium",
            "VSCodium",
            "gui",
            "1.143.17232",
            565_890_662,
            1_746_089_728,
            "",
            false,
            "https://github.com/VSCodium/vscodium",
            "Open source source code editor developed by Microsoft for Windows, Linux and macOS (VS Code without MS branding/telemetry/licensing)",
            "vscodium.png",
        ),
    ];
    let apps: Vec<Value> = apps
        .iter()
        .map(
            |(id, name, kind, version, download, disk, inst, up, home, desc, ic)| {
                json!({
                    "id": id, "name": name, "kind": kind, "version": version, "description": desc,
                    "icon": icon(ic), "homepage": home, "download": download, "disk": disk,
                    "unavailable": "", "installed": installed(inst), "update": update(*up),
                    "source": "nix", "package": "",
                })
            },
        )
        .collect();
    json!({ "available": true, "release": "nixos-26.11pre1125864.2786a2a72088", "apps": apps, "warning": null })
}

/// `package_repos`.
pub fn sections() -> Vec<(String, usize)> {
    vec![
        ("core".into(), 270),
        ("extra".into(), 14602),
        ("multilib".into(), 290),
        ("ewe".into(), 9),
    ]
}

/// `browse_packages` for `query`.
pub fn browse(query: &str) -> (usize, Vec<Item>) {
    let ewe = ["ewe", "settings", "sync", "browser", "cast", "komble"]
        .iter()
        .any(|w| query.contains(w));
    let items = if ewe {
        vec![
            Item::from_package(
                "ewe-settings",
                "Settings for the ewe desktop — displays, input, theme, animations",
                "ewe",
                "0.20.0-beta",
                true,
            ),
            Item::from_package(
                "ewe-sync",
                "Your ewe account — the one file, your machines, your folders",
                "ewe",
                "0.15.1-beta",
                true,
            ),
            Item::from_package(
                "ewe-browser",
                "The web, your files and your music in one window",
                "ewe",
                "",
                false,
            ),
        ]
    } else {
        vec![
            Item::from_package(
                "gimp",
                "GNU Image Manipulation Program",
                "extra",
                "3.0.4-2",
                true,
            ),
            Item::from_package(
                "gimp-help-en",
                "GIMP help files in English",
                "extra",
                "2.10.34-1",
                false,
            ),
            Item::from_package(
                "gimp-plugin-gmic",
                "G'MIC plug-in for GIMP",
                "extra",
                "3.5.5-1",
                false,
            ),
        ]
    };
    (3, items)
}

/// `aur_search`.
pub fn aur() -> Vec<Item> {
    vec![
        Item::from_package(
            "zen-browser-bin",
            "Performance-oriented Firefox-based browser",
            "aur",
            "1.15b-1",
            true,
        ),
        Item::from_package(
            "visual-studio-code-bin",
            "Visual Studio Code (vscode)",
            "aur",
            "1.104.0-1",
            false,
        ),
    ]
}

/// `install_picks`.
pub fn picks(d: &Demo) -> Value {
    if !d.picks {
        return json!({ "available": false });
    }
    json!({ "available": true, "at": "2026-11-21T12:00:00Z", "picked": [
        { "pkg": "spotify", "source": "aur" },
        { "pkg": "stremio-linux-shell", "source": "aur" },
        { "pkg": "lmstudio", "source": "appimage" },
        { "pkg": "vlc", "source": "repo" },
    ] })
}

/// `app_manifest`.
pub fn manifest(d: &Demo) -> Value {
    if d.no_manifest {
        return json!({ "available": false, "reason": "no-key" });
    }
    json!({ "available": true, "skipped": 3, "packages": [
        { "package": "gimp", "installed": true, "source": "repo" },
        { "package": "inkscape", "installed": false, "source": "repo" },
        { "package": "obs-studio", "installed": false, "source": "repo" },
        { "package": "zen-browser-bin", "installed": true, "source": "aur" },
        { "package": "spotify", "installed": false, "source": "aur" },
    ], "appimages": [
        { "id": "obsidian", "name": "Obsidian", "installed": true },
        { "id": "losslesscut", "name": "LosslessCut", "installed": false, "github": "https://github.com/mifi/lossless-cut" },
    ] })
}

/// `list_tracked_packages`: the packages Komble installed.
pub fn tracked(d: &Demo) -> Vec<String> {
    if d.empty {
        Vec::new()
    } else {
        vec!["gimp".into(), "zen-browser-bin".into(), "yt-dlp".into()]
    }
}

/// `list_appimages`: the AppImages Komble installed (ids).
pub fn appimages(d: &Demo) -> Vec<String> {
    if d.empty {
        return Vec::new();
    }
    let mut v: Vec<String> = Vec::new();
    if d.needs {
        v.push("stremio-enhanced".into());
    }
    v.extend(["obsidian".into(), "freetube".into()]);
    v
}

/// `package_info` (gimp's, whatever is asked).
pub fn package_info() -> Value {
    json!({ "version": "3.0.4-2", "installedVersion": "3.0.4-2", "section": "extra", "installedSizeKb": 112640,
            "description": "GNU Image Manipulation Program", "homepage": "https://www.gimp.org/" })
}

/// `resolve_am_app` (Zed's release, whatever is asked).
pub fn am_release() -> (Option<String>, komble_core::catalog::ReleaseInfo) {
    (
        Some("https://github.com/zed-industries/zed".into()),
        komble_core::catalog::ReleaseInfo {
            tag: "v0.203.4".into(),
            version: "0.203.4".into(),
            published_at: None,
            assets: vec![komble_core::catalog::AssetInfo {
                name: "zed.AppImage".into(),
                url: String::new(),
                size: 98_566_144,
            }],
        },
    )
}

/// `list_upgradable`: eight packages (none with `?uptodate`).
pub fn upgradable(d: &Demo) -> usize {
    if d.up_to_date { 0 } else { 8 }
}

/// `eep updates --count`: the installed eep apps with an update.
pub fn eep_update_count(d: &Demo) -> usize {
    if d.no_eep || d.empty {
        return 0;
    }
    // `eep updates --count` reads what is installed, not the server's list
    // (`?eepdown` empties only the list)
    let up = Demo {
        eep_down: false,
        ..d.clone()
    };
    eep_available(&up)["apps"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| !x["installed"].is_null() && x["update"] == true)
                .count()
        })
        .unwrap_or(0)
}
