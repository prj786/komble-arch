//! What a launch asks for: `komble <file>` (an .AppImage or a built pacman
//! package — the desktop entry's `%F`, ewe Files' "Install with Komble") and
//! the pages other programs open Komble on. Every flag here is public API:
//! installed callers use them (house rule 4).
//!
//! | flag | route | who calls it |
//! |---|---|---|
//! | `--updates` | `updates` | the bar's updates indicator, Shaun |
//! | `--settings` | `settings` | Shaun |
//! | `--addons`, `--plugins` | `plugins` | the shell's `openStore("addons")`, ewe Settings, Shaun |
//! | `--options=<id>`, `--options <id>` | `options:<id>` | ewe Settings' "Dock options", Shaun |
//! | `--search=<words>`, `--search <words>` | `search:<words>` | the shell's app chooser, the gnome-software stand-in, ewe Settings, ewe Mobile |
//!
//! Any other `--<word>` is ignored (the shell forwards `--<page>` blindly).

fn route_arg(arg: &str) -> Option<String> {
    match arg {
        "--updates" => Some("updates".into()),
        "--settings" => Some("settings".into()),
        // `komble --addons` from the shell (Shell.openStore("addons"), the
        // Welcome screen) and ewe-settings; the catalog is the top of Plugins
        // (`--addons` stays: installed binaries call it — Rule 4)
        "--addons" | "--plugins" => Some("plugins".into()),
        // `komble --search=pdf` — the desktop's gnome-software stand-in sends
        // GTK's "Find New Applications" here with the file/link type as words
        _ => arg
            .strip_prefix("--search=")
            .map(|q| format!("search:{}", q.trim()))
            .or_else(|| arg.strip_prefix("--options=").and_then(options_route)),
    }
}

/// `komble --options=ewe.dock` — Plugins with that plugin's sheet
/// open (ewe-settings' "Dock options", the shell). The id is checked here:
/// it travels into the webview as a route.
pub fn options_route(id: &str) -> Option<String> {
    let id = id.trim();
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    ok.then(|| format!("options:{id}"))
}

/// `--search=q` or `--search q`, `--options=id` or `--options id` from an
/// argv (the first route wins).
pub fn route_from_args<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    let v: Vec<String> = args.into_iter().collect();
    let mut i = 0;
    while i < v.len() {
        if v[i] == "--search" && i + 1 < v.len() {
            return Some(format!("search:{}", v[i + 1].trim()));
        }
        if v[i] == "--options" && i + 1 < v.len() {
            if let Some(r) = options_route(&v[i + 1]) {
                return Some(r);
            }
        }
        if let Some(r) = route_arg(&v[i]) {
            return Some(r);
        }
        i += 1;
    }
    None
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Some launchers hand over `file:///path/with%20spaces` rather than a path.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An argv entry we know how to install: an .AppImage or a pacman package file.
pub fn openable_path(arg: &str) -> Option<String> {
    let p = match arg.strip_prefix("file://") {
        Some(rest) => percent_decode(rest),
        None => arg.to_string(),
    };
    let low = p.to_lowercase();
    if low.ends_with(".appimage") || low.contains(".pkg.tar") {
        Some(p)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(args: &[&str]) -> Option<String> {
        route_from_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn deep_links_route_to_their_pages() {
        assert_eq!(route(&["--updates"]).as_deref(), Some("updates"));
        assert_eq!(route(&["--settings"]).as_deref(), Some("settings"));
        assert_eq!(route(&["--addons"]).as_deref(), Some("plugins"));
        assert_eq!(route(&["--plugins"]).as_deref(), Some("plugins"));
        assert_eq!(
            route(&["--options=ewe.dock"]).as_deref(),
            Some("options:ewe.dock")
        );
        assert_eq!(
            route(&["--options", "acme.clock"]).as_deref(),
            Some("options:acme.clock")
        );
        assert_eq!(route(&["--options=Bad Id;rm"]), None);
    }

    #[test]
    fn search_takes_both_spellings() {
        assert_eq!(
            route(&["--search=pdf viewer"]).as_deref(),
            Some("search:pdf viewer")
        );
        assert_eq!(route(&["--search", " pdf "]).as_deref(), Some("search:pdf"));
    }

    #[test]
    fn unknown_args_route_nowhere() {
        assert_eq!(route(&[]), None);
        assert_eq!(route(&["/home/me/x.AppImage", "--verbose"]), None);
    }
}

#[cfg(test)]
mod files {
    use super::*;

    #[test]
    fn appimages_and_packages_open_and_file_urls_are_decoded() {
        assert_eq!(
            openable_path("file:///home/a/My%20Apps/Zed.AppImage").as_deref(),
            Some("/home/a/My Apps/Zed.AppImage")
        );
        assert_eq!(
            openable_path("/tmp/paru-bin-2.1.1-1-x86_64.pkg.tar.zst").as_deref(),
            Some("/tmp/paru-bin-2.1.1-1-x86_64.pkg.tar.zst")
        );
        assert_eq!(openable_path("/tmp/notes.txt"), None);
        assert_eq!(openable_path("--updates"), None);
    }
}
