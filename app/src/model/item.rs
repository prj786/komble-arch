//! An app as Discover, For you and the app page know it — the one shape the
//! Svelte page passed around as `item` (`kind` "appimage" | "pkg" | "eep"),
//! built from each back end's reply: an AM catalog entry, a repository or AUR
//! search hit, an eep app, a curated app.

use komble_core::catalog::CatalogItem;
use serde_json::Value;

use super::format::strip_html;
use super::names::display_name;

/// Where an item comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The AM AppImage catalog (`source: "am"`) or a GitHub release.
    AppImage,
    /// A pacman package: a repository, the AUR (`section == "aur"`) or ewe's
    /// own (`section == "ewe"`).
    Pkg,
    /// An eep app (`id` "eep:<id>").
    Eep,
}

/// One app.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: Kind,
    /// "zed" (AppImage), "pkg:gimp", "eep:firefox".
    pub id: String,
    pub name: String,
    /// The description as the catalog has it, when it carries HTML (an AM
    /// entry's plain words live only in `plain_desc`: 99 % of 10 700).
    pub description: String,
    /// `description` as one line of plain text (what cards and search read).
    pub plain_desc: String,
    pub categories: Vec<String>,
    /// The first author's name ("by …").
    pub author: String,
    pub license: String,
    pub github: Option<String>,
    /// A download page (AM: the app's page on portable-linux-apps).
    pub download: Option<String>,
    /// The icon's address: https, a `data:` URL, or empty (the initial, or the
    /// package glyph for a package).
    pub icon: String,
    pub screenshots: Vec<String>,
    /// "am" for AM catalog items.
    pub source: String,
    // ---- packages ----
    pub pkg: String,
    /// The repository ("extra"), "aur", "ewe" or "repo" (a curated repo app).
    pub section: String,
    pub version: String,
    pub installed: bool,
    // ---- eep ----
    /// The id eep knows.
    pub eep: String,
    /// gui | cli | tool.
    pub app_kind: String,
    /// How eep delivers it: arch | appimage | nix.
    pub eep_source: String,
    /// An `arch` eep app's pacman package.
    pub eep_package: String,
    pub download_size: u64,
    pub disk: u64,
    /// Why this release cannot install it ("" = it can).
    pub unavailable: String,
    /// The installed version (eep).
    pub installed_version: Option<String>,
    pub update: bool,
    pub homepage: String,
}

impl Item {
    fn blank(kind: Kind, id: String, name: String) -> Item {
        Item {
            kind,
            id,
            name,
            description: String::new(),
            plain_desc: String::new(),
            categories: Vec::new(),
            author: String::new(),
            license: String::new(),
            github: None,
            download: None,
            icon: String::new(),
            screenshots: Vec::new(),
            source: String::new(),
            pkg: String::new(),
            section: String::new(),
            version: String::new(),
            installed: false,
            eep: String::new(),
            app_kind: String::new(),
            eep_source: String::new(),
            eep_package: String::new(),
            download_size: 0,
            disk: 0,
            unavailable: String::new(),
            installed_version: None,
            update: false,
            homepage: String::new(),
        }
    }

    /// An AM catalog entry (`actions.js` `loadCatalog`: `plainDesc` stripped),
    /// its strings moved, not copied: 10 700 of them are read at once.
    pub fn from_catalog(c: CatalogItem) -> Item {
        let CatalogItem {
            id,
            name,
            description,
            categories,
            authors,
            license,
            github,
            download,
            icon,
            screenshots,
            source,
        } = c;
        let description = description.unwrap_or_default();
        let mut i = Item::blank(Kind::AppImage, id, name);
        let plain = strip_html(&description);
        // one copy when stripping changed nothing (no markup, one line)
        if plain == description {
            i.plain_desc = description;
        } else {
            i.plain_desc = plain;
            i.description = description;
        }
        i.categories = categories;
        i.author = authors
            .into_iter()
            .next()
            .and_then(|a| a.name)
            .unwrap_or_default();
        i.license = license.unwrap_or_default();
        i.github = github;
        i.download = download;
        i.icon = icon.unwrap_or_default();
        i.screenshots = screenshots;
        i.source = source;
        i
    }

    /// A repository or AUR search hit (`Discover.svelte` `toItem`): ewe's own
    /// packages by the name a person knows.
    pub fn from_package(
        name: &str,
        summary: &str,
        section: &str,
        version: &str,
        installed: bool,
    ) -> Item {
        let shown = if section == "ewe" {
            display_name(name).to_string()
        } else {
            name.to_string()
        };
        let mut i = Item::blank(Kind::Pkg, format!("pkg:{name}"), shown);
        i.pkg = name.to_string();
        i.description = summary.to_string();
        i.plain_desc = summary.to_string();
        i.section = section.to_string();
        i.version = version.to_string();
        i.installed = installed;
        i
    }

    /// One app of `eep available` (`actions.js` `eepItem`).
    pub fn from_eep(a: &Value) -> Option<Item> {
        let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = s("id");
        if id.is_empty() {
            return None;
        }
        let name = Some(s("name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| id.clone());
        let mut i = Item::blank(Kind::Eep, format!("eep:{id}"), name);
        i.eep = id;
        i.app_kind = s("kind");
        i.version = s("version");
        i.eep_source = s("source");
        i.eep_package = s("package");
        i.description = s("description");
        i.plain_desc = i.description.clone();
        i.icon = s("icon");
        i.homepage = s("homepage");
        i.download_size = a.get("download").and_then(Value::as_u64).unwrap_or(0);
        i.disk = a.get("disk").and_then(Value::as_u64).unwrap_or(0);
        i.unavailable = s("unavailable");
        i.installed_version = a.get("installed").and_then(Value::as_str).map(String::from);
        i.update = a.get("update").and_then(Value::as_bool).unwrap_or(false);
        Some(i)
    }

    /// A curated app (`curated.js` `toItem`).
    pub fn from_curated(app: &super::curated::CuratedApp) -> Item {
        use super::curated::{AM_ICON, Source};
        match app.source {
            Source::AppImage => {
                let mut i = Item::blank(Kind::AppImage, app.pkg.clone(), app.name.clone());
                i.description = app.desc.clone();
                i.plain_desc = app.desc.clone();
                i.source = "am".into();
                i.icon = format!("{AM_ICON}{}.png", app.pkg);
                i
            }
            Source::Repo | Source::Aur => {
                let mut i = Item::blank(Kind::Pkg, format!("pkg:{}", app.pkg), app.name.clone());
                i.pkg = app.pkg.clone();
                i.description = app.desc.clone();
                i.plain_desc = app.desc.clone();
                i.section = if app.source == Source::Aur {
                    "aur"
                } else {
                    "repo"
                }
                .into();
                i.icon = app
                    .icon
                    .as_ref()
                    .map(|s| format!("{AM_ICON}{s}.png"))
                    .unwrap_or_default();
                i
            }
        }
    }

    pub fn is_pkg(&self) -> bool {
        self.kind == Kind::Pkg
    }
    pub fn is_aur(&self) -> bool {
        self.kind == Kind::Pkg && self.section == "aur"
    }
    /// ewe's own (a GitHub release behind the `[ewe]` repo).
    pub fn is_ewe(&self) -> bool {
        self.kind == Kind::Pkg && self.section == "ewe"
    }
    pub fn is_eep(&self) -> bool {
        self.kind == Kind::Eep
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn am(description: &str) -> Item {
        Item::from_catalog(CatalogItem {
            id: "zed".into(),
            name: "Zed".into(),
            description: Some(description.into()),
            categories: Vec::new(),
            authors: Vec::new(),
            license: None,
            github: None,
            download: None,
            icon: None,
            screenshots: Vec::new(),
            source: "am".into(),
        })
    }

    #[test]
    fn an_am_description_is_kept_once_unless_it_carries_markup() {
        let plain = am("A fast editor written in Rust.");
        assert_eq!(plain.plain_desc, "A fast editor written in Rust.");
        assert!(plain.description.is_empty(), "one copy: the plain words");
        let html = am("<p>Free &amp; <b>open</b></p>\n  editor");
        assert_eq!(html.plain_desc, "Free & open editor");
        assert!(
            html.description.starts_with("<p>"),
            "the markup stays for the app page's paragraphs"
        );
    }

    #[test]
    fn an_eep_app_keeps_its_own_id_beside_the_card_id() {
        let a = json!({"id": "gimp", "name": "GIMP", "kind": "gui", "version": "3.2.8",
            "download": 619118833u64, "installed": null, "update": false, "unavailable": ""});
        let i = Item::from_eep(&a).unwrap();
        assert_eq!(i.id, "eep:gimp");
        assert_eq!(i.eep, "gimp");
        assert_eq!(i.download_size, 619_118_833);
        assert!(i.installed_version.is_none());
    }

    #[test]
    fn ewe_packages_read_by_the_name_a_person_knows() {
        let i = Item::from_package("ewe-settings", "Settings", "ewe", "0.20.0-beta", true);
        assert_eq!(i.name, "ewe Settings");
        assert_eq!(i.pkg, "ewe-settings");
        assert!(i.is_ewe());
        let i = Item::from_package(
            "gimp",
            "GNU Image Manipulation Program",
            "extra",
            "3.0.4-2",
            false,
        );
        assert_eq!(i.name, "gimp");
    }
}
