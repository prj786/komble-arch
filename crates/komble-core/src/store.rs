//! Komble's JSON stores, read and written the way tauri-plugin-store did, so
//! the Tauri build and the libewe build share them: one file per store in the
//! data folder (`$XDG_DATA_HOME/io.github.komble.arch/<name>.json`), a JSON
//! object of top-level keys, written pretty and whole.
//!
//! - `registry.json` → `appimages`: installed AppImages by id (registry.rs)
//! - `packages.json` → `packages`: packages installed through Komble (registry.rs)
//! - `settings.json` → the settings, one key each (`githubToken`, `appimageDir`,
//!   `notifyUpdates`, `advancedMode`, `hintShown`, `theme`): the Tauri page
//!   wrote them through the plugin; the libewe app through [`set`].
//!
//! A write replaces the file through a temporary file in the same folder
//! (`rename`), so a reader never sees half a file. One lock per process keeps
//! read-modify-write whole.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value};

use crate::ctx::Ctx;

static LOCK: Mutex<()> = Mutex::new(());

fn path_of(ctx: &Ctx, file: &str) -> PathBuf {
    ctx.data_dir().join(file)
}

/// The whole store: every key. A missing or unreadable file is empty.
pub fn read_all(ctx: &Ctx, file: &str) -> Map<String, Value> {
    read_path(&path_of(ctx, file))
}

fn read_path(path: &Path) -> Map<String, Value> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// One key of a store.
pub fn get(ctx: &Ctx, file: &str, key: &str) -> Option<Value> {
    read_all(ctx, file).get(key).cloned()
}

/// Set one key and write the store.
pub fn set(ctx: &Ctx, file: &str, key: &str, value: Value) -> Result<(), String> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = path_of(ctx, file);
    let mut all = read_path(&path);
    all.insert(key.to_string(), value);
    write_path(&path, &all)
}

fn write_path(path: &Path, all: &Map<String, Value>) -> Result<(), String> {
    let dir = path.parent().ok_or("no folder for the store")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes =
        serde_json::to_vec_pretty(&Value::Object(all.clone())).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("store"),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_key_survives_the_others_and_a_new_process_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::quiet(dir.path());
        set(&ctx, "settings.json", "githubToken", json!("")).unwrap();
        set(&ctx, "settings.json", "notifyUpdates", json!(false)).unwrap();
        assert_eq!(
            get(&ctx, "settings.json", "notifyUpdates"),
            Some(json!(false))
        );
        assert_eq!(get(&ctx, "settings.json", "githubToken"), Some(json!("")));
        let file = dir
            .path()
            .join(".local/share/io.github.komble.arch/settings.json");
        let raw: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(raw["notifyUpdates"], json!(false));
    }

    #[test]
    fn a_missing_or_broken_store_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::quiet(dir.path());
        assert!(read_all(&ctx, "registry.json").is_empty());
        let data = dir.path().join(".local/share/io.github.komble.arch");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("registry.json"), b"{not json").unwrap();
        assert!(read_all(&ctx, "registry.json").is_empty());
    }

    #[test]
    fn the_plugin_format_reads_back() {
        // what tauri-plugin-store 2 wrote: a pretty JSON object of keys
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join(".local/share/io.github.komble.arch");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            data.join("registry.json"),
            b"{\n  \"appimages\": {\n    \"zed\": {\n      \"id\": \"zed\"\n    }\n  }\n}",
        )
        .unwrap();
        let ctx = Ctx::quiet(dir.path());
        assert_eq!(
            get(&ctx, "registry.json", "appimages").unwrap()["zed"]["id"],
            "zed"
        );
    }
}
