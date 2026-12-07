//! A launch, as the window acts on it: the page to open (komble-core's
//! [`route_from_args`]) and a file to install. The same flags as the Tauri
//! build — every one of them public API (komble_core::launch has the table).

use ewe::app::Args;
use komble_core::launch::{openable_path, route_from_args};

use crate::model::Page;

/// Where a launch sends the window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Route {
    /// No page asked for: Discover (For you while picks wait).
    #[default]
    None,
    Page(Page),
    /// Discover with the search box filled.
    Search(String),
    /// Plugins with this plugin's sheet open.
    Options(String),
}

/// What a launch asks for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Launch {
    pub route: Route,
    /// An .AppImage (the install wizard) or a pacman package file (the AUR
    /// page's installer): `view::wizard::open` takes it.
    pub open: Option<String>,
    /// `--shot=<scene>` (scripts/shot.sh).
    pub shot: Option<String>,
    /// `--shot-width=` / `--shot-height=`: the root laid out at that size.
    pub shot_width: Option<f32>,
    pub shot_height: Option<f32>,
}

impl Launch {
    pub fn parse(args: &Args) -> Launch {
        let route = match route_from_args(args.raw.iter().cloned()) {
            Some(r) => route_of(&r),
            None => Route::None,
        };
        let open = args.raw.iter().find_map(|a| openable_path(a));
        let num = |k: &str| {
            args.value(k)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
        };
        Launch {
            route,
            open,
            shot: args.value("--shot").map(String::from),
            shot_width: num("--shot-width"),
            shot_height: num("--shot-height"),
        }
    }
}

/// komble-core's route string → where the window goes.
fn route_of(r: &str) -> Route {
    if let Some(q) = r.strip_prefix("search:") {
        return Route::Search(q.to_string());
    }
    if let Some(id) = r.strip_prefix("options:") {
        return Route::Options(id.to_string());
    }
    match r {
        "updates" => Route::Page(Page::Updates),
        "settings" => Route::Page(Page::Settings),
        "plugins" => Route::Page(Page::Plugins),
        _ => Route::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn launch(raw: &[&str]) -> Launch {
        Launch::parse(&Args::parse(
            raw.iter().map(|s| s.to_string()).collect(),
            PathBuf::from("/home/a"),
        ))
    }

    #[test]
    fn every_flag_other_programs_use_lands_on_its_page() {
        assert_eq!(launch(&["--updates"]).route, Route::Page(Page::Updates));
        assert_eq!(launch(&["--settings"]).route, Route::Page(Page::Settings));
        assert_eq!(launch(&["--addons"]).route, Route::Page(Page::Plugins));
        assert_eq!(launch(&["--plugins"]).route, Route::Page(Page::Plugins));
        assert_eq!(
            launch(&["--options=ewe.dock"]).route,
            Route::Options("ewe.dock".into())
        );
        assert_eq!(
            launch(&["--search=pdf viewer"]).route,
            Route::Search("pdf viewer".into())
        );
        assert_eq!(
            launch(&["--search", "video"]).route,
            Route::Search("video".into())
        );
        assert_eq!(launch(&[]).route, Route::None);
        assert_eq!(launch(&["--discover"]).route, Route::None);
    }

    #[test]
    fn a_file_to_install_and_the_shot_flags() {
        let l = launch(&["file:///home/a/Zed%20Beta.AppImage"]);
        assert_eq!(l.open.as_deref(), Some("/home/a/Zed Beta.AppImage"));
        let l = launch(&["--shot=discover", "--shot-width=700"]);
        assert_eq!(l.shot.as_deref(), Some("discover"));
        assert_eq!(l.shot_width, Some(700.0));
    }
}
