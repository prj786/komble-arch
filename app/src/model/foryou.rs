//! For you (ForYou.svelte): the apps picked while installing ewe, then the
//! one file's app list read back through `ewe-conf` — what is missing here and
//! what is already installed. Komble never syncs, fetches or restores the file
//! (RFC-005); a restore done in ewe Sync shows up on the next read.

use super::curated::{self, CuratedApp};
use super::item::Item;
use crate::services::backend::{Manifest, ManifestApp, Pick};

/// A pick as the page shows it: the curated entry gives the name, the line
/// and the icon; a name the list no longer has shows as itself.
#[derive(Debug, Clone, PartialEq)]
pub struct PickRow {
    pub pkg: String,
    pub source: String,
    pub name: String,
    pub desc: String,
    pub item: Option<Item>,
}

#[derive(Debug, Clone, Default)]
pub struct ForYou {
    /// `[apps.installed]`, once read (`None`: not read, or none to read).
    pub manifest: Option<Vec<ManifestApp>>,
    /// Why there is none: "no-manifest" | "no-ewe-conf" | …
    pub reason: String,
    /// The first read is done (the empty states can tell "loading" apart).
    pub loaded: bool,
    /// Entries that are part of ewe (never "missing").
    pub skipped: usize,
    /// What an install is doing ("Installing GIMP…"); "" = nothing.
    pub install_note: String,
    /// The last install failure, kept on screen (toasts vanish).
    pub install_error: String,
    /// The app being installed ("*": every missing repository app).
    pub busy: String,
}

impl ForYou {
    pub fn manifest_read(&mut self, m: Manifest) {
        match m {
            Manifest::Apps { apps, skipped } => {
                self.reason.clear();
                self.skipped = skipped;
                self.manifest = Some(apps);
            }
            Manifest::Missing(reason) => {
                self.manifest = None;
                self.reason = reason;
            }
        }
        self.loaded = true;
    }

    pub fn missing(&self) -> Vec<&ManifestApp> {
        self.manifest
            .iter()
            .flatten()
            .filter(|a| !a.installed)
            .collect()
    }
    pub fn present(&self) -> Vec<&ManifestApp> {
        self.manifest
            .iter()
            .flatten()
            .filter(|a| a.installed)
            .collect()
    }
    pub fn has_apps(&self) -> bool {
        self.manifest.as_ref().is_some_and(|m| !m.is_empty())
    }
}

/// The picks with their curated names.
pub fn pick_rows(picks: &[Pick]) -> Vec<PickRow> {
    picks
        .iter()
        .map(|p| {
            let app: Option<&CuratedApp> = curated::apps().find(|a| a.pkg == p.pkg);
            PickRow {
                pkg: p.pkg.clone(),
                source: p.source.clone(),
                name: app.map(|a| a.name.clone()).unwrap_or_else(|| p.pkg.clone()),
                desc: app.map(|a| a.desc.clone()).unwrap_or_default(),
                item: app.map(Item::from_curated),
            }
        })
        .collect()
}

/// The banner's line: "2 from the repositories install in one go; 1 from the
/// AUR waits for your review."
pub fn hero_desc(repo: usize, aur: usize) -> String {
    let mut s = String::new();
    if repo > 0 {
        s.push_str(&format!(
            "{repo} from the repositories install{} in one go",
            if repo == 1 { "s" } else { "" }
        ));
    }
    if repo > 0 && aur > 0 {
        s.push_str("; ");
    }
    if aur > 0 {
        s.push_str(&format!(
            "{aur} from the AUR wait{} for your review",
            if aur == 1 { "s" } else { "" }
        ));
    }
    if repo == 0 && aur == 0 {
        s.push_str("Each one installs from its own page.");
    } else {
        s.push('.');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::demo;
    use crate::services::backend::manifest_of;

    #[test]
    fn the_banner_counts_what_installs_and_what_waits() {
        assert_eq!(
            hero_desc(2, 1),
            "2 from the repositories install in one go; 1 from the AUR waits for your review."
        );
        assert_eq!(
            hero_desc(1, 0),
            "1 from the repositories installs in one go."
        );
        assert_eq!(hero_desc(0, 0), "Each one installs from its own page.");
    }

    #[test]
    fn missing_and_present_split_the_manifest() {
        let mut f = ForYou::default();
        f.manifest_read(manifest_of(&demo::manifest(&demo::Demo::default())));
        assert_eq!(f.missing().len(), 4);
        assert_eq!(f.present().len(), 3);
        assert!(f.loaded);
    }

    #[test]
    fn picks_take_the_curated_names() {
        let rows = pick_rows(&[
            Pick {
                pkg: "spotify".into(),
                source: "aur".into(),
            },
            Pick {
                pkg: "not-curated".into(),
                source: "repo".into(),
            },
        ]);
        assert_eq!(rows[0].name, "Spotify");
        assert!(rows[0].item.is_some());
        assert_eq!(rows[1].name, "not-curated");
    }
}
