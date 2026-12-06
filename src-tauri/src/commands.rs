//! The Tauri commands: thin wrappers over `komble-core`, which holds the back
//! end with no UI toolkit in it (the libewe app builds on the same crate).
//! Every name and parameter is the one the page invokes (`src/lib/api.js`):
//! Tauri turns `github_url` into `githubUrl`, so a renamed parameter breaks
//! the page. A command that needs Komble's folders or its events gets the
//! [`Ctx`] the app manages (lib.rs `setup`).

use komble_core::appimage::{InstallRequest, UpdatesResult};
use komble_core::catalog::{AmResolved, CatalogItem, ReleaseInfo};
use komble_core::eep::{EepCard, EepInstalled};
use komble_core::first_party::RepoUpdate;
use komble_core::pacman::{
    AurMeta, BrowseItem, BrowseResult, PkgFileInfo, PkgUpdate, RestartNeed, UpgradeOutcome,
};
use komble_core::system::SystemInfo;
use komble_core::{
    appimage, catalog, de, eep, first_party, needs, pacman, picks, plugins, system, Ctx,
};
use serde_json::Value;
use tauri::{AppHandle, Manager};

fn ctx(app: &AppHandle) -> Ctx {
    app.state::<Ctx>().inner().clone()
}

// ── catalog ────────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn fetch_catalog(
    app: AppHandle,
    force: Option<bool>,
) -> Result<Vec<CatalogItem>, String> {
    catalog::fetch_catalog(ctx(&app), force).await
}
#[tauri::command]
pub async fn resolve_release(
    app: AppHandle,
    github_url: String,
    token: Option<String>,
) -> Result<ReleaseInfo, String> {
    catalog::resolve_release(ctx(&app), github_url, token).await
}
#[tauri::command]
pub async fn resolve_am_app(
    app: AppHandle,
    id: String,
    token: Option<String>,
) -> Result<AmResolved, String> {
    catalog::resolve_am_app(ctx(&app), id, token).await
}

// ── what an installed app needs ────────────────────────────────────────────
#[tauri::command]
pub fn app_needs(id: String) -> Value {
    needs::app_needs(id)
}
#[tauri::command]
pub async fn fix_app_need(need: String) -> Result<Value, String> {
    needs::fix_app_need(need).await
}

// ── AppImages ──────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn install_appimage(app: AppHandle, req: InstallRequest) -> Result<Value, String> {
    appimage::install_appimage(ctx(&app), req).await
}
#[tauri::command]
pub async fn remove_appimage(app: AppHandle, id: String) -> Result<(), String> {
    appimage::remove_appimage(ctx(&app), id).await
}
#[tauri::command]
pub async fn list_appimages(app: AppHandle) -> Result<Vec<Value>, String> {
    appimage::list_appimages(ctx(&app)).await
}
#[tauri::command]
pub async fn check_appimage_updates(
    app: AppHandle,
    token: Option<String>,
) -> Result<UpdatesResult, String> {
    appimage::check_appimage_updates(ctx(&app), token).await
}
#[tauri::command]
pub async fn update_appimage(
    app: AppHandle,
    id: String,
    token: Option<String>,
) -> Result<Value, String> {
    appimage::update_appimage(ctx(&app), id, token).await
}
#[tauri::command]
pub async fn appimage_file_info(path: String) -> Result<Value, String> {
    appimage::appimage_file_info(path).await
}
#[tauri::command]
pub async fn install_local_appimage(
    app: AppHandle,
    path: String,
    name: String,
    version: Option<String>,
    dir: Option<String>,
) -> Result<Value, String> {
    appimage::install_local_appimage(ctx(&app), path, name, version, dir).await
}

// ── eep apps ───────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn eep_available(refresh: bool) -> Value {
    eep::eep_available(refresh).await
}
#[tauri::command]
pub async fn eep_list() -> Result<Vec<EepInstalled>, String> {
    eep::eep_list().await
}
#[tauri::command]
pub async fn eep_apps() -> Result<Vec<EepCard>, String> {
    eep::eep_apps().await
}
#[tauri::command]
pub async fn eep_start(id: String) -> Result<(), String> {
    eep::eep_start(id).await
}
#[tauri::command]
pub async fn eep_install(app: AppHandle, ids: Vec<String>) -> Result<Value, String> {
    eep::eep_install(ctx(&app), ids).await
}
#[tauri::command]
pub async fn eep_remove(app: AppHandle, ids: Vec<String>) -> Result<Value, String> {
    eep::eep_remove(ctx(&app), ids).await
}
#[tauri::command]
pub async fn eep_update(app: AppHandle, ids: Vec<String>) -> Result<Value, String> {
    eep::eep_update(ctx(&app), ids).await
}
#[tauri::command]
pub async fn eep_updates(count: bool, refresh: bool) -> Result<Value, String> {
    eep::eep_updates(count, refresh).await
}
#[tauri::command]
pub async fn eep_doctor() -> Result<Value, String> {
    eep::eep_doctor().await
}

// ── repositories and the AUR ───────────────────────────────────────────────
#[tauri::command]
pub async fn browse_packages(
    query: Option<String>,
    section: Option<String>,
    limit: Option<usize>,
) -> Result<BrowseResult, String> {
    pacman::browse_packages(query, section, limit).await
}
#[tauri::command]
pub async fn package_repos() -> Result<Vec<(String, usize)>, String> {
    pacman::package_repos().await
}
#[tauri::command]
pub async fn package_info(package: String) -> Result<Value, String> {
    pacman::package_info(package).await
}
#[tauri::command]
pub async fn install_package(app: AppHandle, package: String) -> Result<String, String> {
    pacman::install_package(ctx(&app), package).await
}
#[tauri::command]
pub async fn install_packages(app: AppHandle, packages: Vec<String>) -> Result<String, String> {
    pacman::install_packages(ctx(&app), packages).await
}
#[tauri::command]
pub async fn remove_package(app: AppHandle, package: String) -> Result<String, String> {
    pacman::remove_package(ctx(&app), package).await
}
#[tauri::command]
pub async fn list_tracked_packages(app: AppHandle) -> Result<Vec<Value>, String> {
    pacman::list_tracked_packages(ctx(&app)).await
}
#[tauri::command]
pub async fn installed_package_names() -> Result<Vec<String>, String> {
    pacman::installed_package_names().await
}
#[tauri::command]
pub async fn package_file_info(path: String) -> Result<PkgFileInfo, String> {
    pacman::package_file_info(path).await
}
#[tauri::command]
pub async fn install_package_file(app: AppHandle, path: String) -> Result<String, String> {
    pacman::install_package_file(ctx(&app), path).await
}
// Updates — there is no per-REPO-package upgrade command on purpose; partial
// upgrades are unsupported on Arch (see pacman.rs). aur_upgrade rebuilds
// foreign packages, which -Syu never touches.
#[tauri::command]
pub async fn list_upgradable() -> Result<Vec<PkgUpdate>, String> {
    pacman::list_upgradable().await
}
#[tauri::command]
pub async fn system_upgrade() -> Result<UpgradeOutcome, String> {
    pacman::system_upgrade().await
}
#[tauri::command]
pub async fn system_upgrade_accept_removals() -> Result<UpgradeOutcome, String> {
    pacman::system_upgrade_accept_removals().await
}
#[tauri::command]
pub async fn restart_state() -> RestartNeed {
    pacman::restart_state().await
}
/// "komble" restarts this app: the core says so and Tauri does it.
#[tauri::command]
pub async fn restart_action(app: AppHandle, kind: String) -> Result<(), String> {
    if pacman::restart_action(kind).await? {
        app.restart();
    }
    Ok(())
}
#[tauri::command]
pub async fn aur_upgrade(app: AppHandle) -> Result<String, String> {
    pacman::aur_upgrade(ctx(&app)).await
}
#[tauri::command]
pub async fn refresh_lists() -> Result<String, String> {
    pacman::refresh_lists().await
}
#[tauri::command]
pub async fn aur_search(query: String) -> Result<Vec<BrowseItem>, String> {
    pacman::aur_search(query).await
}
#[tauri::command]
pub async fn aur_pkgbuild(package: String) -> Result<String, String> {
    pacman::aur_pkgbuild(package).await
}
#[tauri::command]
pub async fn aur_srcinfo(package: String) -> Result<AurMeta, String> {
    pacman::aur_srcinfo(package).await
}
#[tauri::command]
pub async fn aur_install(
    app: AppHandle,
    package: String,
    skip_pgp_check: Option<bool>,
) -> Result<String, String> {
    pacman::aur_install(ctx(&app), package, skip_pgp_check).await
}

// ── first-party ewe apps and the desktop itself ────────────────────────────
#[tauri::command]
pub async fn first_party_status(
    token: Option<String>,
    repo_updates: Option<Vec<RepoUpdate>>,
) -> Result<Vec<Value>, String> {
    first_party::first_party_status(token, repo_updates).await
}
#[tauri::command]
pub async fn first_party_installed() -> Result<Vec<Value>, String> {
    first_party::first_party_installed().await
}
#[tauri::command]
pub async fn install_first_party(
    app: AppHandle,
    pkg: String,
    token: Option<String>,
) -> Result<String, String> {
    first_party::install_first_party(ctx(&app), pkg, token).await
}
#[tauri::command]
pub async fn ewe_status(
    token: Option<String>,
    repo_updates: Option<Vec<RepoUpdate>>,
) -> Result<Value, String> {
    first_party::ewe_status(token, repo_updates).await
}
#[tauri::command]
pub async fn ewe_update(app: AppHandle) -> Result<String, String> {
    first_party::ewe_update(ctx(&app)).await
}
#[tauri::command]
pub async fn ewe_update_terminal() -> Result<(), String> {
    first_party::ewe_update_terminal().await
}

// ── the desktop around Komble ──────────────────────────────────────────────
#[tauri::command]
pub async fn app_manifest(app: AppHandle) -> Result<Value, String> {
    de::app_manifest(ctx(&app)).await
}
#[tauri::command]
pub fn manifest_dump(app: AppHandle) -> Result<Value, String> {
    de::manifest_dump(ctx(&app))
}
#[tauri::command]
pub async fn de_prefs() -> Result<Value, String> {
    de::de_prefs().await
}
#[tauri::command]
pub async fn theme_tokens(theme: String) -> Result<Value, String> {
    de::theme_tokens(theme).await
}
#[tauri::command]
pub fn poke_shell_updates() {
    de::poke_shell_updates()
}

// ── apps picked in the ewe installer ───────────────────────────────────────
#[tauri::command]
pub async fn install_picks(app: AppHandle) -> Result<Value, String> {
    picks::install_picks(ctx(&app)).await
}
#[tauri::command]
pub async fn install_picks_dismiss(pkg: Option<String>) -> Result<Value, String> {
    picks::install_picks_dismiss(pkg).await
}

// ── the system ─────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn system_check(app: AppHandle) -> Result<SystemInfo, String> {
    system::system_check(ctx(&app)).await
}
#[tauri::command]
pub async fn install_fuse2() -> Result<String, String> {
    system::install_fuse2().await
}
#[tauri::command]
pub async fn install_pacman_contrib() -> Result<String, String> {
    system::install_pacman_contrib().await
}

// ── shell plugins (ewe-plugin) ─────────────────────────────────────────────
#[tauri::command]
pub async fn plugin_list() -> Result<Value, String> {
    plugins::plugin_list().await
}
#[tauri::command]
pub async fn plugin_install(id: String) -> Result<Value, String> {
    plugins::plugin_install(id).await
}
#[tauri::command]
pub async fn plugin_add(url: String, enable: bool) -> Result<String, String> {
    plugins::plugin_add(url, enable).await
}
#[tauri::command]
pub async fn plugin_set_enabled(id: String, on: bool) -> Result<String, String> {
    plugins::plugin_set_enabled(id, on).await
}
#[tauri::command]
pub async fn plugin_update(id: Option<String>) -> Result<String, String> {
    plugins::plugin_update(id).await
}
#[tauri::command]
pub async fn plugin_remove(id: String) -> Result<String, String> {
    plugins::plugin_remove(id).await
}
#[tauri::command]
pub async fn plugin_restore() -> Result<String, String> {
    plugins::plugin_restore().await
}
#[tauri::command]
pub async fn plugin_create(
    id: String,
    name: String,
    kinds: Vec<String>,
    dir: String,
) -> Result<String, String> {
    plugins::plugin_create(id, name, kinds, dir).await
}
#[tauri::command]
pub async fn plugin_set(id: String, key: String, value: String) -> Result<String, String> {
    plugins::plugin_set(id, key, value).await
}
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn plugin_place(
    id: String,
    layer: Option<String>,
    visible: Option<bool>,
    pinned: Option<bool>,
    pin_level: Option<String>,
    locked: Option<bool>,
    reset: Option<bool>,
) -> Result<String, String> {
    plugins::plugin_place(id, layer, visible, pinned, pin_level, locked, reset).await
}
#[tauri::command]
pub async fn plugin_bar(id: String, on: bool) -> Result<String, String> {
    plugins::plugin_bar(id, on).await
}
#[tauri::command]
pub async fn plugin_arrange() -> Result<(), String> {
    plugins::plugin_arrange().await
}
