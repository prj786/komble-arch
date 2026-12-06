//! The dev mock's plugins (dev-mock.html `plugins`) and its state verbs: a
//! call flips the flags the way the mock did, so a click in a demo window (and
//! in a test) shows its result. Scenes: `noplugins` (only what ewe ships),
//! `oldewe` (an ewe before 0.25: no catalog).

use serde_json::{Value, json};

use super::plugins::Call;

/// The mock's `list --json` for a scene.
pub fn state(scene: Option<&str>) -> Value {
    let mut v = json!({
        "safeMode": false, "suspects": [],
        "plugins": [
            { "id": "ewe.clipboard", "name": "Clipboard", "version": "1.2.0", "kinds": ["bar-widget", "service"], "bundled": true, "git": false, "valid": true, "enabled": true, "installed": true, "description": "Clipboard history in the bar", "problems": [], "bar": { "shown": true, "toggle": true }, "settingsSchema": [{ "key": "max", "label": "Items to keep", "type": "int", "min": 10, "max": 500 }, { "key": "images", "label": "Keep images", "type": "bool" }], "settings": { "max": 100, "images": true } },
            { "id": "ewe.dock", "name": "Dock", "version": "1.1.0", "icon": "icApps", "kinds": ["panel"], "bundled": true, "git": false, "valid": true, "enabled": true, "installed": true, "description": "Pinned apps and running windows at the bottom of every screen", "problems": [], "bar": null, "settingsSchema": [{ "key": "autohide", "label": "Intelligent auto-hide", "description": "Slides away when a window needs the space; comes back when you point at the bottom edge.", "type": "bool", "default": false }, { "key": "icon_size", "label": "Icon size", "description": "How big the dock buttons and workspace groups are: 40, 48 or 64 px.", "type": "choice", "choices": ["small", "normal", "large"], "default": "normal" }, { "key": "display", "label": "Show the dock on", "description": "The main screen, every screen, or none.", "type": "choice", "choices": ["primary", "all", "none"], "default": "primary" }], "settings": { "autohide": true, "icon_size": "small", "display": "primary" } },
            { "id": "ewe.sysmon", "name": "System monitor", "version": "2.0.0", "icon": "icCpu", "category": "System", "kinds": ["bar-widget", "desktop-widget"], "bundled": true, "git": false, "valid": true, "enabled": true, "installed": true, "source": "bundled", "homepage": "https://github.com/prj786/ewe-plugin-sysmon", "description": "CPU, memory and internet speed in the bar and on the desktop", "problems": [], "requires": { "packages": [], "commands": ["sh"] }, "bar": { "shown": true, "toggle": true }, "widget": { "layer": "desktop", "visible": false, "x": 48, "y": 64, "output": "", "pinned": false, "pin_level": "top", "locked": false }, "settingsSchema": [{ "key": "bar_shows", "label": "In the bar", "type": "choice", "choices": ["All three", "CPU + memory", "Speed"], "default": "All three" }, { "key": "speed_unit", "label": "Speed in", "description": "MB/s like downloads, or Mbit/s like speed tests", "type": "choice", "choices": ["MB/s", "Mbit/s"], "default": "MB/s" }], "settings": { "bar_shows": "All three", "speed_unit": "MB/s" } },
            { "id": "ewe.media", "name": "Music", "version": "1.0.0", "icon": "icMusic", "category": "Media", "kinds": ["panel", "dock-item", "bar-widget"], "bundled": true, "git": false, "valid": true, "enabled": true, "installed": true, "source": "bundled", "homepage": "https://github.com/prj786/ewe-plugin-media", "description": "What is playing, with controls in the bar and the dock", "problems": [], "requires": { "packages": ["playerctl"], "commands": ["playerctl"] }, "bar": { "shown": true, "toggle": false }, "settingsSchema": [], "settings": {} },
            { "id": "acme.clock", "name": "Big clock", "version": "0.3.1", "kinds": ["desktop-widget"], "bundled": false, "git": true, "source": "https://github.com/acme/ewe-big-clock.git", "homepage": "https://github.com/acme/ewe-big-clock", "valid": true, "enabled": true, "installed": true, "description": "A large clock on the desktop", "problems": [], "widget": { "layer": "desktop", "visible": true, "x": 64, "y": 96, "output": "DP-1", "pinned": false, "pin_level": "top", "locked": false }, "settingsSchema": [{ "key": "face", "label": "Face", "type": "choice", "choices": ["digital", "analog"] }, { "key": "tint", "label": "Tint", "type": "color" }, { "key": "label", "label": "Label", "type": "string" }], "settings": { "face": "digital", "tint": "#eeb407", "label": "Tbilisi" } }, // ewe-lint: allow — the dev mock's plugin value: data
            { "id": "me.weather", "name": "Weather", "version": "", "kinds": ["bar-widget"], "bundled": false, "git": false, "valid": false, "enabled": false, "installed": true, "description": "", "problems": ["manifest.json: missing “entry”"], "settingsSchema": [], "settings": {} },
            { "id": "ewe.passwords", "name": "Passwords", "version": "1.1.0", "kinds": ["panel", "service"], "bundled": true, "git": false, "valid": true, "enabled": false, "installed": true, "description": "Fill a password from your manager with Super+P", "problems": [], "settingsSchema": [{ "key": "provider", "label": "Provider", "type": "choice", "choices": ["1password", "bitwarden", "pass"] }, { "key": "enter", "label": "Press Enter after filling", "type": "bool" }], "settings": { "provider": "1password", "enter": false } },
            { "id": "acme.notes", "installed": false, "enabled": true, "source": "https://github.com/acme/ewe-notes.git" }
        ],
        "missing": ["acme.notes"],
        "available": [
            { "id": "ewe.insomnia", "name": "Insomnia", "description": "Keep the screen awake for a while", "icon": "icEye", "category": "System", "version": "1.0.0", "kinds": ["service", "quick-tile", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": [], "commands": [] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.sysmon", "name": "System monitor", "description": "CPU, memory and internet speed in the bar and on the desktop", "icon": "icCpu", "category": "System", "version": "2.0.0", "kinds": ["bar-widget", "desktop-widget"], "installed": true, "enabled": true, "requires": { "packages": [], "commands": ["sh"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.ssh", "name": "SSH", "description": "Your SSH hosts and tunnels, one tap away", "icon": "icSsh", "category": "Network", "version": "1.0.0", "kinds": ["quick-tile", "quick-page", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": ["openssh"], "commands": ["ssh"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.vpn", "name": "VPN", "description": "Connect and disconnect your VPNs from Quick settings", "icon": "icVpn", "category": "Network", "version": "1.0.0", "kinds": ["quick-tile", "quick-page", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": ["networkmanager-l2tp", "strongswan"], "commands": ["nmcli"] }, "missing": { "packages": ["networkmanager-l2tp"], "commands": [] } },
            { "id": "ewe.media", "name": "Music", "description": "What is playing, with controls in the bar and the dock", "icon": "icMusic", "category": "Media", "version": "1.0.0", "kinds": ["panel", "dock-item", "bar-widget"], "installed": true, "enabled": true, "requires": { "packages": ["playerctl"], "commands": ["playerctl"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.places", "name": "Places", "description": "Your folders, drives and recent files in a panel", "icon": "icFolder", "category": "Files", "version": "1.0.0", "kinds": ["panel", "dock-item", "bar-widget"], "installed": false, "enabled": false, "requires": { "packages": [], "commands": [] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.phone", "name": "Phone", "description": "Notifications, texts and files from your phone", "icon": "icPhone", "category": "Devices", "version": "1.0.0", "kinds": ["service", "quick-page", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": ["kdeconnect"], "commands": ["kdeconnect-cli"] }, "missing": { "packages": ["kdeconnect"], "commands": ["kdeconnect-cli"] } },
            { "id": "ewe.mail", "name": "Mail", "description": "Unread mail from Gmail and IMAP accounts in Quick settings", "icon": "icMail", "category": "Accounts", "version": "1.0.0", "kinds": ["service", "quick-page", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": [], "commands": [] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.cast", "name": "Cast to TV", "description": "Send a window or the screen to a Miracast or Chromecast TV", "icon": "icCast", "category": "Devices", "version": "1.0.0", "kinds": ["service", "quick-tile", "quick-page", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": ["ewe-cast"], "commands": ["ewe-cast"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.dock", "name": "Dock", "description": "Pinned apps and running windows at the bottom of every screen", "icon": "icApps", "category": "Desktop", "version": "1.1.0", "kinds": ["panel"], "installed": true, "enabled": true, "requires": { "packages": [], "commands": [] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.clipboard", "name": "Clipboard", "description": "Clipboard history in the bar", "icon": "icClipboard", "category": "Productivity", "version": "1.2.0", "kinds": ["bar-widget", "service"], "installed": true, "enabled": true, "requires": { "packages": ["cliphist", "wl-clipboard"], "commands": ["cliphist", "wl-paste"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.screenshot", "name": "Screenshots", "description": "Print to capture a region, a window or the screen, with a preview", "icon": "icCamera", "category": "Productivity", "version": "1.1.0", "kinds": ["bar-widget", "overlay"], "installed": false, "enabled": false, "requires": { "packages": ["grim", "slurp"], "commands": ["grim", "slurp"] }, "missing": { "packages": [], "commands": [] } },
            { "id": "ewe.companion", "name": "Shaun", "description": "A notch under the top bar with what your AI agents are doing", "icon": "icMessage", "category": "System", "version": "0.5.0", "kinds": ["service", "overlay", "bar-status"], "installed": false, "enabled": false, "requires": { "packages": ["ewe-companion"], "commands": ["ewe-companion"] }, "missing": { "packages": ["ewe-companion"], "commands": ["ewe-companion"] } },
            { "id": "ewe.passwords", "name": "Passwords", "description": "Fill a password from your manager with Super+P", "icon": "icKey", "category": "Productivity", "version": "1.1.0", "kinds": ["panel", "service"], "installed": true, "enabled": false, "requires": { "packages": ["wtype"], "commands": ["wtype"] }, "missing": { "packages": [], "commands": [] } }
        ],
        "removed": ["ewe.screenshot"]
    });
    let scene = scene.unwrap_or("");
    if scene.contains("noplugins") || scene.ends_with("-none") || scene.contains("plugins-new") {
        // only what ewe ships: nothing from a git address or another machine
        if let Some(list) = v["plugins"].as_array_mut() {
            list.retain(|p| p["bundled"] == Value::Bool(true));
        }
        v["missing"] = json!([]);
    }
    if scene.contains("oldewe")
        && let Some(o) = v.as_object_mut()
    {
        o.remove("available");
        o.remove("removed");
    }
    v
}

fn find<'a>(list: &'a mut Value, key: &str, id: &str) -> Option<&'a mut Value> {
    list.get_mut(key)?
        .as_array_mut()?
        .iter_mut()
        .find(|p| p["id"] == id)
}

/// The mock's answer to a call, its state changed as the mock changed it.
pub fn answer(state: &mut Value, call: &Call) -> Result<String, String> {
    match call {
        Call::List => Ok(state.to_string()),
        Call::Install(id) => {
            let Some(a) = find(state, "available", id) else {
                return Err(format!("{id} is not a plugin this ewe ships"));
            };
            a["installed"] = json!(true);
            a["enabled"] = json!(true);
            a["missing"] = json!({ "packages": [], "commands": [] });
            let a = a.clone();
            if let Some(r) = state["removed"].as_array_mut() {
                r.retain(|x| x != id);
            }
            if find(state, "plugins", id).is_none()
                && let Some(list) = state["plugins"].as_array_mut()
            {
                list.push(json!({
                    "id": id, "name": a["name"], "version": a["version"], "kinds": a["kinds"],
                    "icon": a["icon"], "category": a["category"], "bundled": true, "git": false,
                    "valid": true, "enabled": true, "installed": true, "source": "bundled",
                    "description": a["description"], "requires": a["requires"], "problems": [],
                    "settingsSchema": [], "settings": {}
                }));
            }
            Ok(json!({ "ok": true, "id": id, "source": "bundled", "enabled": true }).to_string())
        }
        Call::Remove(id) => {
            if let Some(a) = find(state, "available", id) {
                a["installed"] = json!(false);
                a["enabled"] = json!(false);
                if let Some(r) = state["removed"].as_array_mut() {
                    r.push(json!(id));
                }
            }
            if let Some(list) = state["plugins"].as_array_mut() {
                list.retain(|p| p["id"] != id.as_str());
            }
            Ok(format!("removed {id}"))
        }
        Call::SetEnabled(id, on) => {
            if let Some(a) = find(state, "available", id) {
                a["enabled"] = json!(on);
            }
            if let Some(p) = find(state, "plugins", id) {
                p["enabled"] = json!(on);
            }
            Ok(format!("{} {id}", if *on { "enabled" } else { "disabled" }))
        }
        Call::Set { id, key, value } => {
            let Some(p) = find(state, "plugins", id) else {
                return Err(format!("no plugin {id}"));
            };
            let kind = p["settingsSchema"]
                .as_array()
                .and_then(|a| a.iter().find(|o| o["key"] == key.as_str()))
                .map(|o| o["type"].as_str().unwrap_or("").to_string())
                .unwrap_or_default();
            let typed = match kind.as_str() {
                "bool" => json!(value == "true"),
                "int" => value
                    .parse::<i64>()
                    .map(|n| json!(n))
                    .map_err(|_| format!("{key}: must be an integer"))?,
                _ => json!(value),
            };
            p["settings"][key.as_str()] = typed;
            Ok(json!({ "ok": true, "id": id, "settings": p["settings"] }).to_string())
        }
        Call::Place(id, place) => {
            let Some(w) = find(state, "plugins", id)
                .and_then(|p| p.get_mut("widget"))
                .filter(|w| w.is_object())
            else {
                return Err(format!("{id} has no desktop-widget entry point"));
            };
            if place.reset {
                w["x"] = json!(48);
                w["y"] = json!(64);
                w["layer"] = json!("desktop");
                w["pin_level"] = json!("top");
                w["locked"] = json!(false);
                w["visible"] = json!(true);
            }
            if let Some(l) = &place.pin_level {
                w["pin_level"] = json!(l);
                if w["pinned"] == json!(true) {
                    w["layer"] = json!(l);
                }
            }
            if let Some(p) = place.pinned {
                w["layer"] = if p {
                    w["pin_level"].clone()
                } else {
                    json!("desktop")
                };
            }
            if let Some(l) = place.locked {
                w["locked"] = json!(l);
            }
            if let Some(v) = place.visible {
                w["visible"] = json!(v);
            }
            w["pinned"] = json!(w["layer"] != "desktop");
            Ok(json!({ "ok": true, "id": id, "widget": w }).to_string())
        }
        Call::Bar(id, on) => {
            let Some(bar) = find(state, "plugins", id)
                .and_then(|p| p.get_mut("bar"))
                .filter(|b| b.is_object())
            else {
                return Err(format!("{id} puts nothing in the bar"));
            };
            bar["shown"] = json!(on);
            Ok(json!({ "ok": true, "id": id, "bar": bar }).to_string())
        }
        // the mock answered every other verb with an empty string
        Call::Add(..) | Call::Update(_) | Call::Restore | Call::Arrange => Ok(String::new()),
        Call::Create { dir, id, .. } => Ok(format!("{}/{id}", dir.trim_end_matches('/'))),
    }
}

/// A scene's plugin (`plugins-sheet-dock` → `ewe.dock`, `clock` →
/// `acme.clock`): the id whose last part it is.
pub fn id_of(which: &str) -> String {
    let all = state(None);
    let ids = all["plugins"]
        .as_array()
        .into_iter()
        .chain(all["available"].as_array())
        .flatten()
        .filter_map(|p| p["id"].as_str().map(String::from));
    ids.into_iter()
        .find(|id| id.rsplit('.').next() == Some(which))
        .unwrap_or_else(|| which.to_string())
}
