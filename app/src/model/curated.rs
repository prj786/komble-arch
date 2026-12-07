//! Discover's curated "Popular" lists. The data is `src/lib/curated.js` itself
//! — the file the ewe installer copies verbatim (ewe-os
//! `installer/scripts/sync-curated.sh`) and `scripts/check-curated.mjs`
//! validates — read here as JSON5 (bare keys, trailing commas). Never retype
//! it: change curated.js and both builds follow.

use std::sync::OnceLock;

use serde::Deserialize;

/// The AM catalog's icon set (`AM_ICON` in curated.js, `AM_ICON_URL` in
/// catalog.rs): a curated app's `icon` is a slug there.
pub const AM_ICON: &str = "https://raw.githubusercontent.com/Portable-Linux-Apps/Portable-Linux-Apps.github.io/main/icons/";

const CURATED_JS: &str = include_str!("../../../src/lib/curated.js");

/// Where a curated app installs from, in the order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Repo,
    Aur,
    AppImage,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CuratedApp {
    pub name: String,
    pub pkg: String,
    pub source: Source,
    /// The slug of its artwork in the AM icon set.
    #[serde(default)]
    pub icon: Option<String>,
    pub desc: String,
    /// A second, shorter line for the card.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Category {
    pub id: String,
    pub title: String,
    pub blurb: String,
    /// A glyph name of the old page's icon table (`icons.js`).
    pub icon: String,
    pub apps: Vec<CuratedApp>,
}

impl Category {
    /// The Lucide name of the category's glyph.
    pub fn lucide(&self) -> &'static str {
        crate::view::glyph(&self.icon)
    }
}

/// The categories, in curated.js' order. Parsed once, on first use.
pub fn categories() -> &'static [Category] {
    static ALL: OnceLock<Vec<Category>> = OnceLock::new();
    ALL.get_or_init(|| parse(CURATED_JS).unwrap_or_default())
}

/// Every curated app, the categories one after the other.
pub fn apps() -> impl Iterator<Item = &'static CuratedApp> {
    categories().iter().flat_map(|c| c.apps.iter())
}

/// The array after `export const curatedCategories =`, up to its closing
/// `];`, as JSON5.
fn parse(js: &str) -> Result<Vec<Category>, String> {
    let start = js
        .find("export const curatedCategories")
        .and_then(|i| js[i..].find('[').map(|j| i + j))
        .ok_or("curated.js: no curatedCategories")?;
    let end = js[start..]
        .find("\n];")
        .map(|j| start + j + 2)
        .ok_or("curated.js: the array does not end")?;
    json5::from_str(&js[start..end]).map_err(|e| format!("curated.js: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_of_curated_js_reads() {
        let cats = categories();
        assert!(cats.len() >= 10, "only {} categories", cats.len());
        assert_eq!(cats[0].id, "browsers");
        assert_eq!(cats[0].apps[0].name, "Firefox");
        assert_eq!(cats[0].apps[0].source, Source::Repo);
        // the ids are unique: the chips key on them
        let mut ids: Vec<&str> = cats.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), cats.len());
        // as many apps as curated.js names (a parse that dropped any would differ)
        let named = CURATED_JS.matches("pkg: \"").count();
        assert_eq!(apps().count(), named);
    }

    #[test]
    fn every_category_glyph_is_known() {
        for c in categories() {
            assert_ne!(
                c.lucide(),
                crate::view::UNKNOWN_GLYPH,
                "{} has {}",
                c.id,
                c.icon
            );
        }
    }
}
