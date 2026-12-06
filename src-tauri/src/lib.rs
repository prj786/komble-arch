mod commands;
mod crash;
mod pointer;

// The back end is `komble-core` (crates/komble-core): no UI toolkit in it, so
// the libewe app (app/) builds on the same code. commands.rs wraps it for the
// page.
use komble_core::launch::{openable_path, route_from_args};
use komble_core::{appimage, eep, notify, pacman, registry, util, Ctx};

use tauri::{
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent,
};
use tauri_plugin_store::StoreExt;

/// A file the user opened Komble WITH (double-click / "Open with" — the .desktop
/// entry passes it as an argv). Stashed because the page may not be listening
/// yet — at process start, and again whenever the window is built on demand
/// (a second launch while a transaction keeps a windowless Komble alive); the
/// frontend collects it via `take_pending_open` once mounted, and an open page
/// is told to come and get it (the `open-file` event carries no payload).
static PENDING_OPEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A route the app was launched INTO (`komble --updates`, used by the DE bar's
/// update indicator). Same stash-then-collect pattern as PENDING_OPEN.
static PENDING_ROUTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn stash(slot: &std::sync::Mutex<Option<String>>, v: String) {
    if let Ok(mut g) = slot.lock() {
        *g = Some(v);
    }
}

#[tauri::command]
fn take_pending_route() -> Option<String> {
    PENDING_ROUTE.lock().ok().and_then(|mut g| g.take())
}

#[tauri::command]
fn take_pending_open() -> Option<String> {
    PENDING_OPEN.lock().ok().and_then(|mut g| g.take())
}

const MAIN: &str = "main";

/// Show the window, building it when there is none. It is not declared in
/// tauri.conf.json any more: a window that exists only while it is on screen
/// means a WebKit page (and its ~130 MB of WebKitWebProcess) exists only
/// then. Closing it destroys it; lib.rs decides whether the process stays.
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    // the same window tauri.conf.json declared until 0.22.1. No minimum size:
    // Hyprland gives a tiled window the size of its tile whatever the window
    // asks for, and a window that insists on more is drawn squeezed into the
    // tile (cropped on a scale-1 screen) while the pointer is not, so every
    // hover and click lands beside what is drawn. The page takes any size.
    let built = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("Komble")
        .inner_size(1180.0, 760.0)
        .center()
        .decorations(false)
        .build();
    match built {
        Ok(w) => pointer::forget_hover_on_leave(&w),
        Err(e) => eprintln!("komble: could not open the window: {e}"),
    }
}

/// Close = destroy, and the WebKit web process with it. WebKit keeps a
/// page-less web process in its process cache for up to 30 minutes (~90 MB),
/// and a reopened window gets a fresh one anyway — so while a transaction
/// keeps a windowless Komble alive, the process it holds is the Rust side
/// alone. `terminate_web_process` runs synchronously on the main thread from
/// inside the close request, before the window is torn down; afterwards the
/// heap glibc kept from the page's lifetime is handed back to the kernel.
fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN {
        return;
    }
    match event {
        WindowEvent::CloseRequested { .. } => {
            if let Some(wv) = window.webviews().into_iter().next() {
                let _ = wv.with_webview(|pw| {
                    use webkit2gtk::WebViewExt;
                    pw.inner().terminate_web_process();
                });
            }
        }
        WindowEvent::Destroyed => {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(3));
                extern "C" {
                    fn malloc_trim(pad: usize) -> i32;
                }
                // glibc: give freed arenas back; Arch only, so glibc always
                unsafe { malloc_trim(0) };
            });
        }
        _ => {}
    }
}

fn setting_bool(app: &AppHandle, key: &str, default: bool) -> bool {
    app.store("settings.json")
        .ok()
        .and_then(|s| s.get(key))
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

fn setting_string(app: &AppHandle, key: &str) -> Option<String> {
    app.store("settings.json")
        .ok()
        .and_then(|s| s.get(key))
        .and_then(|v| v.as_str().map(String::from))
        .filter(|s| !s.trim().is_empty())
}

/// Self-update via tauri-plugin-updater. Only functional when built with
/// `--features self-update` and a `plugins.updater` config (see README).
#[tauri::command]
async fn check_self_update(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(feature = "self-update")]
    {
        use tauri_plugin_updater::UpdaterExt;
        let updater = app.updater().map_err(|e| e.to_string())?;
        match updater.check().await {
            Ok(Some(update)) => Ok(Some(update.version.clone())),
            Ok(None) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    #[cfg(not(feature = "self-update"))]
    {
        let _ = app;
        Err("Self-updater is not enabled in this build (see README: self-update).".into())
    }
}

async fn background_update_loop(app: AppHandle) {
    let ctx = app.state::<Ctx>().inner().clone();
    // RFC-002: publish the installed-apps manifest into ewe.conf at startup
    // too — a machine that never installs anything still describes itself.
    registry::mirror_manifest(&ctx);
    // Installs from before extracted run dirs existed get one now, in the
    // background; a no-op once every entry is up to date.
    appimage::ensure_run_dirs(ctx.clone());
    // First check a few minutes after launch, then every 6 hours.
    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
    let mut last: i64 = -1;
    loop {
        if setting_bool(&app, "notifyUpdates", true) {
            let mut count = 0usize;
            if let Ok(list) = pacman::upgradable_inner().await {
                count += list.len();
            }
            let token = setting_string(&app, "githubToken");
            if let Ok(res) = appimage::check_updates_inner(&ctx, token).await {
                count += res.updates.len();
            }
            // eep apps: the cheap count (no Nix call), 0 without eep
            count += eep::update_count().await;
            if count > 0 && count as i64 != last {
                // a note nobody received is not worth a word (notify.rs)
                let _ = notify::updates_ready(count).await;
                let _ = app.emit("updates-count", count);
            }
            last = count as i64;
        }
        tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
    }
}

pub fn run() {
    crash::log_panics();
    if let Some(p) = std::env::args().skip(1).find_map(|a| openable_path(&a)) {
        stash(&PENDING_OPEN, p);
    }
    if let Some(r) = route_from_args(std::env::args().skip(1)) {
        stash(&PENDING_ROUTE, r);
    }

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A second launch while Komble is alive (a transaction in flight,
            // or its window simply open): a file to open, a route to go to.
            // Stashed first, then the page is told — it may not exist yet
            // (show_main builds it and it mounts a moment later), in which
            // case it collects the stash on mount instead.
            if let Some(p) = args.iter().skip(1).find_map(|a| openable_path(a)) {
                stash(&PENDING_OPEN, p);
                let _ = app.emit("open-file", ());
            }
            // `komble --updates` from the bar indicator, or `--search=…` from
            // the desktop's store stand-in, while already running
            if let Some(r) = route_from_args(args.iter().skip(1).cloned()) {
                stash(&PENDING_ROUTE, r);
                let _ = app.emit("navigate", ());
            }
            show_main(app);
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ));

    #[cfg(feature = "self-update")]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    let app = builder
        .setup(|app| {
            // The back end's folders (Tauri's app cache and data dirs, where
            // the stores always lived) and its events, forwarded to the page.
            let emitter = app.handle().clone();
            app.manage(Ctx::system(std::sync::Arc::new(
                move |name: &str, payload| {
                    let _ = emitter.emit(name, payload);
                },
            )));
            // No tray icon — the DE bar's always-on indicator IS the tray
            // (font-icon states + update count, live even before first launch).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(background_update_loop(handle));
            show_main(app.handle());
            Ok(())
        })
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::fetch_catalog,
            commands::resolve_release,
            commands::resolve_am_app,
            commands::app_needs,
            commands::fix_app_need,
            commands::install_appimage,
            commands::remove_appimage,
            commands::list_appimages,
            commands::check_appimage_updates,
            commands::update_appimage,
            commands::appimage_file_info,
            commands::install_local_appimage,
            // eep apps (the `eep` CLI, when it is on PATH)
            commands::eep_available,
            commands::eep_list,
            commands::eep_apps,
            commands::eep_start,
            commands::eep_install,
            commands::eep_remove,
            commands::eep_update,
            commands::eep_updates,
            commands::eep_doctor,
            // repositories
            commands::browse_packages,
            commands::package_repos,
            commands::package_info,
            commands::install_package,
            commands::install_packages,
            commands::remove_package,
            commands::list_tracked_packages,
            commands::installed_package_names,
            commands::package_file_info,
            commands::install_package_file,
            // updates — note there is no per-REPO-package upgrade command on
            // purpose; partial upgrades are unsupported on Arch (see pacman.rs).
            // aur_upgrade rebuilds foreign packages, which -Syu never touches.
            commands::list_upgradable,
            commands::system_upgrade,
            commands::system_upgrade_accept_removals,
            commands::restart_state,
            commands::restart_action,
            commands::aur_upgrade,
            commands::refresh_lists,
            // first-party ewe apps + the desktop itself
            commands::first_party_status,
            commands::first_party_installed,
            commands::app_manifest,
            commands::manifest_dump,
            // apps picked in the ewe installer (ewe-os 0.17)
            commands::install_picks,
            commands::install_picks_dismiss,
            commands::install_first_party,
            commands::ewe_status,
            commands::ewe_update,
            commands::ewe_update_terminal,
            // AUR
            commands::aur_search,
            commands::aur_pkgbuild,
            commands::aur_srcinfo,
            commands::aur_install,
            commands::system_check,
            commands::de_prefs,
            commands::theme_tokens,
            commands::poke_shell_updates,
            // shell plugins (ewe-plugin)
            commands::plugin_list,
            commands::plugin_install,
            commands::plugin_add,
            commands::plugin_set_enabled,
            commands::plugin_update,
            commands::plugin_remove,
            commands::plugin_restore,
            commands::plugin_create,
            commands::plugin_set,
            commands::plugin_place,
            commands::plugin_bar,
            commands::plugin_arrange,
            commands::install_fuse2,
            commands::install_pacman_contrib,
            take_pending_open,
            take_pending_route,
            check_self_update
        ])
        .build(tauri::generate_context!())
        .expect("error while building Komble");

    app.run(|app, event| {
        // Closing the window ends Komble: nothing of it needs to stay
        // resident (the bar's update indicator is the shell's own, fed by
        // updates-check.sh), and until 0.22.1 "minimize to tray" kept a
        // windowless process with a live WebKit page — ~250 MB — around
        // after `komble --updates`. The one exception is a transaction in
        // flight (util::Working — a pacman run under pkexec, a makepkg
        // build, an AppImage download): the window goes, the process stays
        // until the work is done, then leaves unless a window came back.
        if let RunEvent::ExitRequested {
            api, code: None, ..
        } = &event
        {
            if util::working() {
                api.prevent_exit();
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    while util::working() {
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                    if app.get_webview_window(MAIN).is_none() {
                        app.exit(0);
                    }
                });
            }
        }
    });
}
