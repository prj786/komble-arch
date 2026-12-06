//! Komble on libewe. `komble-next --version` prints JSON; the launch flags are
//! komble-core's (`--updates`, `--settings`, `--addons`/`--plugins`,
//! `--options=<id>`, `--search=<words>`, a file to install) and
//! `--shot=<scene>` for screenshots (docs/KOMBLE-LIBEWE.md).

fn main() -> ewe::iced::Result {
    // two malloc arenas, before any thread exists (services/trim.rs), unless
    // the environment chose (glibc reads MALLOC_ARENA_MAX itself)
    if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        komble::services::trim::limit_arenas();
    }
    // Relaunch Komble exec'd this process in place of the old one: its bus
    // name may still be the old one's for a moment (ops::after_relaunch)
    if std::env::var_os(komble::ops::RELAUNCHED).is_some() {
        // SAFETY: before any thread of ours exists
        unsafe { std::env::remove_var(komble::ops::RELAUNCHED) };
        komble::ops::after_relaunch(<komble::Komble as ewe::app::App>::ID);
    }
    komble::services::trace::mark("main");
    // The software renderer unless the environment chose one: ewe Files
    // measured wgpu at ~250 ms of start-up and ~150 MB of PSS for a window of
    // text and small pictures that tiny-skia draws the same
    // (ewe-apps docs/FILES-LIBEWE.md, "Renderer"). ICED_BACKEND=wgpu turns it on.
    if std::env::var_os("ICED_BACKEND").is_none() {
        // SAFETY: the first thing main does, before any thread exists.
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    ewe::app::run::<komble::Komble>()
}
