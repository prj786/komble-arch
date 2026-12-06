//! A stand-in for the ops slice (`app/src/ops.rs`, written beside this on
//! `komble/ops`): the calls Installed and Updates make, with the shape they
//! expect. **The lead deletes this file at the merge** and points
//! `use crate::ops_shim as ops;` (model/installed.rs, model/updates.rs) at
//! `crate::ops`, mapping each call below onto ops' entry points.
//!
//! The contract the pages rely on:
//!
//! - Each call starts the operation at once and does its bookkeeping the way
//!   `actions.js` / the Svelte page did: the busy state in `Store`
//!   (`busy_pkgs` for a package, `eep_busy` `"eep:<id>"` → verb for eep,
//!   `progress` by id for an AppImage), the toasts in the page's words (each
//!   call's doc quotes them), the refresh after (`Store`'s installed sets, so
//!   `installed::follow` reads the lists again).
//! - The returned `Task` **ends when the operation has ended**, success or
//!   not (the system upgrade only after its conflict dialog was answered and
//!   its re-run, if any, finished): the pages chain their next step on it
//!   (Updates checks again; Installed reads its lists again).
//! - Outcomes a page draws: `ewe_update` answering "needs-terminal" sends
//!   `Message::Updates(updates::Msg::NeedsTerminal)` (Updates shows "Update in
//!   a terminal…"); `ewe-update` events reach `Updates::event` (app.rs's
//!   `Event` arm); a restart a system upgrade asks for is set in
//!   `app.updates.restart` (the Updates page's alert; the restart dialog is
//!   ops').
//!
//! Until then every call says it is not in this build (as phase 1's `op` did)
//! and ends at once; tests read [`calls`].

use std::cell::RefCell;

use ewe::iced::Task;
use ewe::widget::toast;

use crate::app::{Komble, Message};
use crate::services::backend::Backend;

/// What eep is asked to do (actions.js `EEP_VERBS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EepVerb {
    Install,
    Update,
    Remove,
    /// `eep remove` of an app eep only found (`sys-…`): it leaves the
    /// launcher, nothing is uninstalled, no password.
    Hide,
}

thread_local! {
    static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The calls made on this thread since the last look (tests).
pub fn calls() -> Vec<String> {
    CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

fn stub(app: &mut Komble, call: String) -> Task<Message> {
    CALLS.with(|c| c.borrow_mut().push(call));
    app.toasts
        .push(toast("Installing and removing are not in this build yet."));
    Task::none()
}

/// `eepRun(verb, [{eep, name}])`: eep's own ids. Toasts "Removing **X**. You
/// may be asked for your password…" ("Hiding **X**…" for Hide), then
/// "Removed **X**" / "Hid **X**" / "Updated **X** (3.2 MB downloaded)", or
/// eep's words; `eep_busy` while eep runs; eep's lists read again after.
pub fn eep(app: &mut Komble, verb: EepVerb, apps: Vec<(String, String)>) -> Task<Message> {
    let ids: Vec<&str> = apps.iter().map(|(id, _)| id.as_str()).collect();
    stub(app, format!("eep {verb:?} {}", ids.join(",")))
}

/// Installed's `removeAppimage(id, name)`: "Removed **name**" (success), the
/// error's words (danger); the AppImage registry read again.
pub fn remove_appimage(app: &mut Komble, id: String, name: String) -> Task<Message> {
    let _ = name;
    stub(app, format!("remove_appimage {id}"))
}

/// Installed's `removePackage(pkg, name)`: `busy_pkgs` while it runs; "Removing
/// **name** (pkg). You may be asked for your password…" (just **pkg** when the
/// names agree), then "Removed **pkg**"; the package lists read again.
pub fn remove_package(app: &mut Komble, pkg: String, name: String) -> Task<Message> {
    let _ = name;
    stub(app, format!("remove_package {pkg}"))
}

/// Updates' `updateOne(u)`: `update_appimage(id, token)` with `progress[id]`
/// (downloading, "integrating"); "Updated **name** to latest"; the registry
/// read again.
pub fn update_appimage(
    app: &mut Komble,
    id: String,
    name: String,
    latest: String,
) -> Task<Message> {
    let _ = (name, latest);
    stub(app, format!("update_appimage {id}"))
}

/// Updates' `systemUpgradeAll`: with `repo`, "Updating system packages. You
/// may be asked for your password…" and pacman `-Syu` (a conflict asks the
/// conflict dialog, a yes re-runs with `--ask 4`; a restart it needs is the
/// restart dialog and `app.updates.restart`); with `aur`, "Rebuilding AUR
/// packages: clone, build, install…" and `aur_upgrade`; then "System updated".
pub fn upgrade_system(app: &mut Komble, repo: bool, aur: bool) -> Task<Message> {
    stub(app, format!("upgrade_system repo={repo} aur={aur}"))
}

/// Updates' first-party step: "Updating **ewe Settings** to x…",
/// `install_first_party(pkg, token)`, "Updated **ewe Settings** to x".
pub fn install_first_party(app: &mut Komble, pkg: String, latest: String) -> Task<Message> {
    let _ = latest;
    stub(app, format!("install_first_party {pkg}"))
}

/// Updates' desktop step for a git or tarball ewe: "Updating the ewe
/// desktop…", `ewe_update` (its `ewe-update` events are the page's log),
/// "Updated the ewe desktop. The shell restarts by itself."; "needs-terminal"
/// → the warning toast "The desktop update needs a terminal for sudo. Use
/// “Update in a terminal”." (7 s) and `updates::Msg::NeedsTerminal`.
pub fn update_ewe(app: &mut Komble) -> Task<Message> {
    stub(app, "update_ewe".into())
}

/// `ewe_update_terminal`: "Continuing in the terminal. This list refreshes on
/// the next check." (6 s).
pub fn update_ewe_in_terminal(app: &mut Komble) -> Task<Message> {
    stub(app, "update_ewe_in_terminal".into())
}

/// "Installing **pacman-contrib**. You may be asked for your password…",
/// `install_pacman_contrib`, "Installed **pacman-contrib**. Checking for
/// system updates…".
pub fn install_pacman_contrib(app: &mut Komble) -> Task<Message> {
    stub(app, "install_pacman_contrib".into())
}

/// The restart alert's button: `restart_action(level)` ("komble" re-execs
/// Komble).
pub fn restart(app: &mut Komble, level: String) -> Task<Message> {
    stub(app, format!("restart {level}"))
}

/// AppNeeds' fix: `fix_app_need(need)`, "Done. Restart **name** to use it."
/// or the error's words.
pub fn fix_need(app: &mut Komble, need: String, name: String) -> Task<Message> {
    let _ = name;
    stub(app, format!("fix_need {need}"))
}

/// After a check: `qs ipc call updates refresh`, so the bar's count moves with
/// this one (de.rs `poke_shell_updates`; never with the shell's runtime dir
/// missing). Real: harmless, so it runs here already; the demo pokes nothing.
pub fn poke_updates(app: &mut Komble) -> Task<Message> {
    if let Backend::Real(_) = app.backend {
        komble_core::de::poke_shell_updates();
    }
    Task::none()
}
