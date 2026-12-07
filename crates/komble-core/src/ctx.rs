//! What the back end needs from the app around it, without knowing which app
//! that is: where its files live and how to tell the window that something
//! happened.
//!
//! - **Folders.** Komble's files keep the places the Tauri build gave them
//!   (identifier `io.github.komble.arch`): the cache (`$XDG_CACHE_HOME/<id>`:
//!   the AM catalog, GitHub releases, AUR clones, first-party downloads) and the
//!   data folder (`$XDG_DATA_HOME/<id>`: `registry.json`, `packages.json`,
//!   `settings.json`, in tauri-plugin-store's format).
//! - **Events.** [`Emit`] gets an event name and a JSON payload
//!   (`install-progress`, `install-log`, `eep-changed`, `ewe-update`): the Tauri
//!   app forwards them to its webview, the libewe app turns them into messages.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

/// The Tauri identifier: the folder name under the XDG cache and data homes.
pub const IDENTIFIER: &str = "io.github.komble.arch";

/// Where events go: `(name, payload)`.
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// Komble's folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// `$HOME`.
    pub home: PathBuf,
    /// `$XDG_CACHE_HOME/io.github.komble.arch` (Tauri's `app_cache_dir`).
    pub cache: PathBuf,
    /// `$XDG_DATA_HOME/io.github.komble.arch` (Tauri's `app_data_dir`, where
    /// tauri-plugin-store kept its JSON files).
    pub data: PathBuf,
}

impl Dirs {
    /// The folders of this session's user, as Tauri resolved them: the XDG
    /// variables when they are absolute, else their defaults under `$HOME`.
    pub fn system() -> Dirs {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        Dirs {
            cache: xdg("XDG_CACHE_HOME", ".cache").join(IDENTIFIER),
            data: xdg("XDG_DATA_HOME", ".local/share").join(IDENTIFIER),
            home,
        }
    }

    /// Everything under one folder (tests, fixtures).
    pub fn under(root: &Path) -> Dirs {
        Dirs {
            home: root.to_path_buf(),
            cache: root.join(".cache").join(IDENTIFIER),
            data: root.join(".local/share").join(IDENTIFIER),
        }
    }
}

/// The back end's handle on the app: its folders and its event callback.
/// Cheap to clone; every command that used to take Tauri's `AppHandle` takes
/// a `&Ctx`.
#[derive(Clone)]
pub struct Ctx {
    emit: Emit,
    dirs: Arc<Dirs>,
}

impl std::fmt::Debug for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx").field("dirs", &self.dirs).finish()
    }
}

impl Ctx {
    pub fn new(dirs: Dirs, emit: Emit) -> Ctx {
        Ctx {
            emit,
            dirs: Arc::new(dirs),
        }
    }

    /// The session's folders and an event callback.
    pub fn system(emit: Emit) -> Ctx {
        Ctx::new(Dirs::system(), emit)
    }

    /// Folders under `root` and events dropped (tests).
    pub fn quiet(root: &Path) -> Ctx {
        Ctx::new(Dirs::under(root), Arc::new(|_, _| {}))
    }

    /// Tell the app: `name` with `payload` as JSON.
    pub fn emit(&self, name: &str, payload: impl Serialize) {
        let v = serde_json::to_value(payload).unwrap_or(Value::Null);
        (self.emit)(name, v);
    }

    pub fn dirs(&self) -> &Dirs {
        &self.dirs
    }

    /// `$HOME` (Tauri's `home_dir`).
    pub fn home(&self) -> Result<PathBuf, String> {
        Ok(self.dirs.home.clone())
    }

    /// The cache folder, made when missing (Tauri's `app_cache_dir`).
    pub fn cache_dir(&self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.dirs.cache).map_err(|e| e.to_string())?;
        Ok(self.dirs.cache.clone())
    }

    /// The data folder (where the stores live); not made here.
    pub fn data_dir(&self) -> PathBuf {
        self.dirs.data.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn events_reach_the_callback_as_json() {
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = got.clone();
        let ctx = Ctx::new(
            Dirs::under(Path::new("/r")),
            Arc::new(move |n, v| sink.lock().unwrap().push((n.to_string(), v))),
        );
        ctx.emit(
            "install-progress",
            serde_json::json!({"id": "x", "phase": "done"}),
        );
        let got = got.lock().unwrap();
        assert_eq!(got[0].0, "install-progress");
        assert_eq!(got[0].1["phase"], "done");
    }

    #[test]
    fn the_folders_are_the_tauri_identifier_folders() {
        let d = Dirs::under(Path::new("/h"));
        assert_eq!(d.cache, Path::new("/h/.cache/io.github.komble.arch"));
        assert_eq!(d.data, Path::new("/h/.local/share/io.github.komble.arch"));
    }
}
