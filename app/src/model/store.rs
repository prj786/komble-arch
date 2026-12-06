//! What every page reads (the Svelte stores of `lib/stores.js`): the catalogs,
//! what is installed, what is busy. One place decides "is it installed", so a
//! card and the app page never disagree.

use std::collections::{HashMap, HashSet};

use super::item::{Item, Kind};
use crate::services::backend::Pick;

/// An install or update the back end reports (`install-progress`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: u64,
    /// "integrating": adding to the app menu.
    pub integrating: bool,
    /// What an AUR build or a first-party install is at (`stage`: clone,
    /// keys, build, install, resolve …); "" for a download.
    pub stage: String,
}

impl Progress {
    /// 0–100, or `None` while the size is not known.
    pub fn percent(&self) -> Option<u32> {
        (self.total > 0).then(|| {
            ((self.downloaded as f64 / self.total as f64) * 100.0)
                .round()
                .min(100.0) as u32
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Store {
    /// The AM catalog.
    pub catalog: Vec<Item>,
    pub catalog_loading: bool,
    pub catalog_error: String,
    /// eep answered from PATH (the source shows only then).
    pub eep_on: bool,
    pub eep_apps: Vec<Item>,
    pub eep_error: String,
    /// Where eep is ready to install from: arch, appimage, nix.
    pub eep_ready: HashMap<String, bool>,
    /// Every installed package (`pacman -Qq`).
    pub installed_names: HashSet<String>,
    /// Packages Komble installed.
    pub tracked: HashSet<String>,
    /// AppImages Komble installed (ids).
    pub appimages: HashSet<String>,
    /// Apps picked while installing ewe that still wait.
    pub picks: Vec<Pick>,
    /// Package names with an install or removal in flight.
    pub busy_pkgs: HashSet<String>,
    /// eep apps eep is working on: "eep:<id>" → install | update | remove.
    pub eep_busy: HashMap<String, String>,
    /// Installs in flight by item id.
    pub progress: HashMap<String, Progress>,
    /// The rail's Updates count (phase 2 fills it).
    pub updates_count: usize,
    // ---- ops (app/src/ops.rs): what a transaction in flight or just done
    // left for every page to read ----
    /// AppImage ids with a removal in flight (Installed's "Removing…").
    pub removing: HashSet<String>,
    /// The need being fixed ("Getting it…"); every fix button waits on it.
    pub fixing: Option<String>,
    /// A system upgrade (`Op::UpgradeSystem`) is running: Updates' buttons wait.
    pub upgrading: bool,
    /// What still has to restart after an upgrade (`RestartNeed`): Updates
    /// keeps its alert until it is acted on; the dialog shows it once.
    pub restart_need: Option<Restart>,
    /// An AUR package whose PKGBUILD review the AUR page opens (the page
    /// takes it), and the rest of a restore's AUR list behind it.
    pub aur_review: Option<String>,
    pub aur_queue: Vec<String>,
    /// The last `install-log` of a build, by package (the AUR page's log).
    pub build_log: HashMap<String, String>,
    /// The streamed lines of an in-app ewe update (`ewe-update`), the last 400.
    pub ewe_log: Vec<String>,
}

/// What an upgrade left that is not running yet (komble-core's
/// `RestartNeed`): `level` reboot | logout | shell | komble.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restart {
    pub level: String,
    pub reasons: Vec<String>,
    pub packages: Vec<String>,
}

impl Restart {
    pub fn of(r: &komble_core::pacman::RestartNeed) -> Option<Restart> {
        (!r.level.is_empty() && r.level != "none").then(|| Restart {
            level: r.level.clone(),
            reasons: r.reasons.clone(),
            packages: r.packages.clone(),
        })
    }
}

impl Store {
    pub fn new() -> Store {
        Store {
            catalog_loading: true,
            ..Store::default()
        }
    }

    /// The eep app a card found elsewhere has (`eepTwins`): an AppImage's
    /// id, or `pkg:<package>` for an `arch` eep app.
    pub fn twin(&self, item: &Item) -> Option<&Item> {
        if item.is_eep() {
            return None;
        }
        self.eep_apps.iter().find(|a| {
            a.eep == item.id
                || (a.eep_source == "arch"
                    && !a.eep_package.is_empty()
                    && item.id == format!("pkg:{}", a.eep_package))
        })
    }

    /// AppCard's `isInstalled`.
    pub fn installed(&self, item: &Item) -> bool {
        let own = match item.kind {
            Kind::Pkg => item.installed || self.tracked.contains(&item.pkg),
            Kind::Eep => self.live(item).installed_version.is_some(),
            Kind::AppImage => self.appimages.contains(&item.id),
        };
        own || self
            .twin(item)
            .is_some_and(|t| t.installed_version.is_some())
    }

    /// CuratedCard's `isInstalled`: pacman has it however it got there.
    pub fn curated_installed(&self, item: &Item) -> bool {
        let own = match item.kind {
            Kind::Pkg => {
                self.installed_names.contains(&item.pkg) || self.tracked.contains(&item.pkg)
            }
            _ => self.appimages.contains(&item.id),
        };
        own || self
            .twin(item)
            .is_some_and(|t| t.installed_version.is_some())
    }

    /// An eep app as the latest list has it (its state moves under a page).
    pub fn live<'a>(&'a self, item: &'a Item) -> &'a Item {
        if item.is_eep() {
            self.eep_apps
                .iter()
                .find(|a| a.id == item.id)
                .unwrap_or(item)
        } else {
            item
        }
    }

    /// Busy: a package install or removal, or eep at work on it.
    pub fn busy(&self, item: &Item) -> Option<&str> {
        if item.is_pkg() {
            return self.busy_pkgs.contains(&item.pkg).then_some("install");
        }
        self.eep_busy.get(&item.id).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_eep_installed_counts_as_installed_on_every_card() {
        let mut s = Store::new();
        let mut gimp = Item::from_eep(
            &serde_json::json!({"id": "gimp", "name": "GIMP", "installed": "3.2.8"}),
        )
        .unwrap();
        gimp.eep_source = "arch".into();
        gimp.eep_package = "gimp".into();
        s.eep_apps.push(gimp);
        let pkg = Item::from_package("gimp", "", "extra", "", false);
        assert!(s.installed(&pkg), "an arch eep app is its package's twin");
        let ai = Item::from_package("zed", "", "", "", false);
        assert!(!s.installed(&ai));
        s.tracked.insert("zed".into());
        assert!(s.installed(&ai), "Komble's own packages");
    }
}
