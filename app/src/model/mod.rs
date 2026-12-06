//! The window's state without the window: apps, the shared lists the Svelte
//! stores held, each page's own state, formatting, the curated list, search,
//! the demo answers.

pub mod aur;
pub mod curated;
pub mod demo;
pub mod discover;
pub mod format;
pub mod foryou;
pub mod installed;
pub mod item;
pub mod names;
pub mod plugins;
pub mod plugins_demo;
pub mod search;
pub mod settings;
pub mod store;
pub mod updates;
pub mod wizard;

pub use item::{Item, Kind};
pub use store::Store;

/// The rail's sections (Sidebar.svelte), in their order on screen: Ctrl+1 …
/// Ctrl+7 jump to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    Discover,
    ForYou,
    Aur,
    Installed,
    Updates,
    Plugins,
    Settings,
}

impl Page {
    pub const ALL: [Page; 7] = [
        Page::Discover,
        Page::ForYou,
        Page::Aur,
        Page::Installed,
        Page::Updates,
        Page::Plugins,
        Page::Settings,
    ];

    /// `--shot` and tests name pages this way.
    pub fn slug(self) -> &'static str {
        match self {
            Page::Discover => "discover",
            Page::ForYou => "foryou",
            Page::Aur => "aur",
            Page::Installed => "installed",
            Page::Updates => "updates",
            Page::Plugins => "plugins",
            Page::Settings => "settings",
        }
    }
}
