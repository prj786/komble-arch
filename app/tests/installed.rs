//! Installed and Updates under `ewe::test`: the dev mock's answers in (what
//! dev-mock.html answers the Tauri page), clicks, and what `update` does with
//! them. No task runs: nothing is read, started, installed or removed. The
//! removals and updates are ops' (`komble::ops`): what was asked for is ops'
//! journal ([`calls`]), the busy state ops keeps is in `Store`.

use std::collections::HashMap;
use std::sync::Arc;

use ewe::app::{App, Core};
use ewe::iced::Size;
use ewe::test;
use komble::app::{Komble, Message};
use komble::model::Page;
use komble::model::demo::Demo;
use komble::model::installed::{self, Msg as IM};
use komble::model::updates::{self, After, Msg as UM};
use komble::ops::{Done, Op};
use komble::services::backend::Backend;
use komble::services::events::Event;
use komble::services::launch::Launch;

fn core() -> Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

/// The window on `page`, with the demo's lists (and its check) in.
fn app(demo: Demo, page: Page) -> Komble {
    let d = demo.clone();
    let mut a = Komble::new(Backend::Demo(Arc::new(demo)), Launch::default()).with_demo_data();
    installed::demo_into(&mut a, &d);
    if page == Page::Updates {
        updates::demo_into(&mut a, &d);
    }
    a.page = page;
    let _ = a.ops.take_asked();
    a
}

/// What the pages asked ops for since the last look.
fn calls(a: &mut Komble) -> Vec<String> {
    a.ops.take_asked()
}

/// The messages a click on `label` sends.
fn click(a: &Komble, core: &Core, label: &str) -> Vec<Message> {
    let mut ui = test::app(a, core);
    ui.click_text(label);
    ui.messages()
}

fn send_all(a: &mut Komble, core: &Core, msgs: Vec<Message>) {
    for m in msgs {
        let _ = a.update(core, m);
    }
}

fn tile_key(a: &Komble, name: &str) -> String {
    a.installed
        .tiles(a)
        .into_iter()
        .find(|t| t.name == name)
        .map(|t| t.key)
        .expect("a tile of that name")
}

// ---------------------------------------------------------------------------
// Installed
// ---------------------------------------------------------------------------

#[test]
fn installed_is_applications_every_card_with_its_line() {
    let _pin = test::dark();
    let (a, core) = (app(Demo::default(), Page::Installed), core());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Every app on this computer, as in Applications"));
    assert!(ui.has_text("Apps · 22"));
    for line in [
        "Comes with ewe",
        "Added by you",
        "Steam",
        "AppImage",
        "Repository",
        "AUR",
        "Command line",
        "Update available",
    ] {
        assert!(ui.has_text(line), "a tile says {line}");
    }
    // what Komble installed with no card of its own
    assert!(ui.has_text("Other packages · 1"));
    assert!(ui.has_text("yt-dlp"));
    assert!(ui.has_text(
        "2026.11.20-1 · A feature-rich command-line audio/video downloader · Nov 1, 2025"
    ));
    assert!(ui.has_text("Repository"));
}

#[test]
fn tiles_sort_as_a_person_reads_names_and_say_how_they_go() {
    let _pin = test::dark();
    let a = app(Demo::default(), Page::Installed);
    let tiles = a.installed.tiles(&a);
    let names: Vec<&str> = tiles.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names[0], "Bluetooth Manager");
    let pos = |n: &str| names.iter().position(|x| *x == n).unwrap();
    assert!(pos("ewe Browser") < pos("Firefox"), "case does not count");
    let by = |n: &str| tiles.iter().find(|t| t.name == n).unwrap();
    assert!(by("Komble").take_away.is_none(), "it comes with ewe");
    assert_eq!(by("Claude").take_away.as_ref().unwrap().word(), "Hide");
    assert_eq!(by("Obsidian").take_away.as_ref().unwrap().word(), "Remove");
    assert_eq!(by("Obsidian").needs.as_deref(), Some("obsidian"));
    assert_eq!(by("Zen Browser").line, "AUR");
    assert_eq!(
        by("GNU Image Manipulation Program").needs.as_deref(),
        Some("gimp"),
        "a package Komble installed"
    );
    assert!(by("Steam").needs.is_none(), "pacman's own business");
    assert!(by("Firefox").lit);
    assert!(by("ripgrep").cli);
}

#[test]
fn the_search_narrows_the_grid_and_a_miss_says_so() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let _ = a.update(&core, Message::Installed(IM::Query("zen".into())));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Apps · 1"));
        assert!(ui.has_text("Zen Browser"));
        assert!(!ui.has_text("Other packages · 1"));
    }
    // the line counts too: every found app of Steam's
    let _ = a.update(&core, Message::Installed(IM::Query("steam".into())));
    assert!(test::app(&a, &core).has_text("Apps · 2"));
    let _ = a.update(&core, Message::Installed(IM::Query("photoshop ".into())));
    assert!(test::app(&a, &core).has_text("No app matches “photoshop”"));
}

#[test]
fn a_tile_starts_its_app_and_says_why_it_could_not() {
    let _pin = test::dark();
    let (mut a, core) = (
        app(
            Demo {
                fail_start: true,
                ..Demo::default()
            },
            Page::Installed,
        ),
        core(),
    );
    let msgs = click(&a, &core, "Bluetooth Manager");
    let key = tile_key(&a, "Bluetooth Manager");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Installed(IM::Open(k)) if *k == key))
    );
    send_all(&mut a, &core, msgs);
    assert_eq!(a.installed.opening.as_deref(), Some(key.as_str()));
    assert!(test::app(&a, &core).has_text("Opening…"));
    let _ = a.update(
        &core,
        Message::Installed(IM::Started(
            key.clone(),
            Err(format!("{key} is not installed (no card in /Applications)")),
        )),
    );
    assert!(a.installed.opening.is_none());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("sys-blueman-manager is not installed (no card in /Applications)"));
}

#[test]
fn a_command_line_tool_says_where_it_runs() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let key = tile_key(&a, "ripgrep");
    let _ = a.update(&core, Message::Installed(IM::Open(key)));
    assert!(a.installed.opening.is_none(), "nothing to start");
    // the toast names it in bold (its spans are not `has_text`'s to find)
    assert!(!a.toasts.is_empty());
    assert_eq!(
        installed::cli_words("ripgrep"),
        "**ripgrep** is a command-line tool: type its name in a terminal."
    );
}

#[test]
fn the_tile_menu_arms_remove_then_removes_with_the_second_press() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let key = tile_key(&a, "Obsidian");
    let _ = a.update(&core, Message::Installed(IM::Menu(key.clone(), false)));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Open"));
        assert!(ui.has_text("Remove"));
    }
    // the first press arms it and the menu stays open (its close is ignored)
    let _ = a.update(&core, Message::Installed(IM::MenuTakeAway(key.clone())));
    let _ = a.update(&core, Message::Installed(IM::MenuClosed));
    let m = a.installed.menu.as_ref().expect("still open");
    assert!(m.armed);
    assert!(test::app(&a, &core).has_text("Remove Obsidian"));
    assert!(calls(&mut a).is_empty(), "nothing removed yet");
    // the second press does it
    let _ = a.update(&core, Message::Installed(IM::MenuTakeAway(key.clone())));
    let _ = a.update(&core, Message::Installed(IM::MenuClosed));
    assert!(a.installed.menu.is_none());
    assert_eq!(calls(&mut a), ["remove_appimage obsidian"]);
    assert!(a.store.removing.contains("obsidian"), "ops' busy set");
    let t = a
        .installed
        .tiles(&a)
        .into_iter()
        .find(|t| t.key == key)
        .unwrap();
    assert_eq!(t.busy, "Removing…");
    assert!(t.locked);
}

#[test]
fn arming_runs_out_after_four_seconds() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let key = tile_key(&a, "Claude");
    let _ = a.update(&core, Message::Installed(IM::Menu(key.clone(), true)));
    let _ = a.update(&core, Message::Installed(IM::MenuTakeAway(key.clone())));
    assert!(a.installed.menu.as_ref().unwrap().armed);
    let timer = a.installed.timer;
    // an older timer does nothing; the newest disarms
    let _ = a.update(&core, Message::Installed(IM::Disarm(timer - 1)));
    assert!(a.installed.menu.as_ref().unwrap().armed);
    let _ = a.update(&core, Message::Installed(IM::Disarm(timer)));
    assert!(!a.installed.menu.as_ref().unwrap().armed);
    // a found app is hidden, through eep
    let _ = a.update(&core, Message::Installed(IM::MenuTakeAway(key.clone())));
    let _ = a.update(&core, Message::Installed(IM::MenuTakeAway(key.clone())));
    assert_eq!(calls(&mut a), ["eep Hide sys-com-anthropic-claude"]);
}

#[test]
fn an_app_that_comes_with_ewe_only_opens() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let key = tile_key(&a, "Komble");
    let _ = a.update(&core, Message::Installed(IM::Menu(key, false)));
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Open"));
    assert!(!ui.has_text("Hide"));
    assert!(!ui.has_text("Remove Komble"));
}

#[test]
fn the_other_packages_remove_takes_two_presses() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let msgs = click(&a, &core, "Remove");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Installed(IM::Confirm(k)) if k == "pkg:yt-dlp"))
    );
    send_all(&mut a, &core, msgs);
    assert!(test::app(&a, &core).has_text("Remove yt-dlp"));
    assert!(calls(&mut a).is_empty());
    let msgs = click(&a, &core, "Remove yt-dlp");
    send_all(&mut a, &core, msgs);
    assert_eq!(calls(&mut a), ["remove_package yt-dlp"]);
    // the package is busy: the row says so (ops' busy set)
    a.store.busy_pkgs.insert("yt-dlp".into());
    assert!(test::app(&a, &core).has_text("Removing…"));
}

#[test]
fn what_an_app_still_needs_comes_first_with_its_fix() {
    let _pin = test::dark();
    let (mut a, core) = (
        app(
            Demo {
                needs: true,
                ..Demo::default()
            },
            Page::Installed,
        ),
        core(),
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Needs Stremio’s streaming server to play"));
        assert!(ui.has_text("Apps · 23"));
    }
    let msgs = click(&a, &core, "Get the streaming server");
    assert!(msgs.iter().any(|m| matches!(m,
        Message::Installed(IM::Fix(n, a)) if n == "stremio-server" && a == "Stremio Enhanced")));
    send_all(&mut a, &core, msgs);
    assert_eq!(calls(&mut a), ["fix_need stremio-server"]);
    assert_eq!(a.store.fixing.as_deref(), Some("stremio-server"));
    assert!(test::app(&a, &core).has_text("Getting it…"));
    // ops' answer frees every fix button, then Installed reads its needs again
    let _ = a.update(
        &core,
        Message::Ops(Op::Done(Box::new(Done::Fixed {
            app: "Stremio Enhanced".into(),
            key: "stremio-enhanced".into(),
            result: Ok(serde_json::json!({ "ok": true })),
            then: Some(Box::new(Message::Installed(IM::Fixed))),
        }))),
    );
    assert!(a.store.fixing.is_none());
}

#[test]
fn nothing_installed_points_at_discover() {
    let _pin = test::dark();
    let (a, core) = (
        app(
            Demo {
                empty: true,
                ..Demo::default()
            },
            Page::Installed,
        ),
        core(),
    );
    assert!(test::app(&a, &core).has_text("Nothing installed yet"));
    let msgs = click(&a, &core, "Discover apps");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Go(Page::Discover)))
    );
}

#[test]
fn without_eeps_cards_the_page_keeps_its_four_lists() {
    let _pin = test::dark();
    let (mut a, core) = (
        app(
            Demo {
                no_cards: true,
                ..Demo::default()
            },
            Page::Installed,
        ),
        core(),
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Apps Komble manages on this machine"));
        assert!(ui.has_text("ewe apps · 4"));
        assert!(ui.has_text("ewe Settings"));
        assert!(ui.has_text("eep apps · 3"));
        assert!(ui.has_text("159.0.2 · 160.0.1 available"));
        assert!(ui.has_text("26.8.3.1 · Update available"));
        assert!(ui.has_text("15.2.0 · Command-line tool"));
        assert!(ui.has_text("AppImages · 2"));
        assert!(ui.has_text("1.9.12 · Sep 15, 2025 · ~/.local/share/appimages/Obsidian.AppImage"));
        assert!(ui.has_text("Packages installed with Komble · 3"));
    }
    // Remove on a list row: two presses, as everywhere in Installed
    let _ = a.update(&core, Message::Installed(IM::Confirm("ai:obsidian".into())));
    assert!(test::app(&a, &core).has_text("Remove Obsidian"));
    let _ = a.update(&core, Message::Installed(IM::Confirm("ai:obsidian".into())));
    let _ = a.update(&core, Message::Installed(IM::Confirm("eep:firefox".into())));
    let _ = a.update(&core, Message::Installed(IM::Confirm("eep:firefox".into())));
    assert_eq!(
        calls(&mut a),
        ["remove_appimage obsidian", "eep Remove firefox"]
    );
}

#[test]
fn the_lists_follow_what_the_store_says_is_installed() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let _ = a.update(&core, Message::Installed(IM::Load));
    let seq = a.installed.seq;
    // an older read never lands over a newer one
    let _ = a.update(
        &core,
        Message::Installed(IM::Loaded(seq - 1, Box::default())),
    );
    assert!(test::app(&a, &core).has_text("Apps · 22"));
}

#[test]
fn ctrl_4_opens_installed_and_reads_it() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Discover), core());
    let seq = a.installed.seq;
    let _ = a.update(&core, Message::Shortcut(Page::Installed));
    assert_eq!(a.page, Page::Installed);
    assert_eq!(a.installed.seq, seq + 1, "the page reads its lists again");
}

// ---------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------

#[test]
fn updates_lists_every_kind_and_the_rail_counts_them() {
    let _pin = test::dark();
    let (a, core) = (app(Demo::default(), Page::Updates), core());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("11 updates available"));
    assert!(ui.has_text("Refresh lists"));
    assert!(ui.has_text("Check again"));
    assert!(ui.has_text("Update all"));
    assert!(ui.has_text("ewe desktop · 3 updates"));
    assert!(ui.has_text("Delivered by the [ewe] repository, so it updates with the system."));
    assert!(ui.has_text("AppImages · 1"));
    assert!(ui.has_text("Obsidian"));
    assert!(ui.has_text("eep apps · 2"));
    assert!(ui.has_text(", rebuilt"));
    assert!(ui.has_text(" · 3.2\u{a0}MB"));
    assert!(ui.has_text(" instead of 34\u{a0}MB"));
    assert!(ui.has_text("System packages · 5"));
    assert!(ui.has_text("paru-bin"));
    assert!(ui.has_text("Shaun"), "ewe-companion by its name");
    assert!(ui.has_text("ewe-companion · "));
    assert!(ui.has_text(
        "Arch updates as a whole. Updating single packages against a newer database is a partial update, which Arch doesn’t support."
    ));
    assert!(ui.has_text("11"), "the rail's count follows the check");
    assert_eq!(a.store.updates_count, 11);
}

#[test]
fn update_all_runs_one_step_at_a_time_then_checks() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let msgs = click(&a, &core, "Update all");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Updates(UM::UpdateAll)))
    );
    send_all(&mut a, &core, msgs);
    assert!(a.updates.updating_all);
    assert!(test::app(&a, &core).has_text("Updating…"));
    assert_eq!(calls(&mut a), ["update_appimage obsidian"]);
    let _ = a.update(&core, Message::Updates(UM::After(After::Next)));
    assert_eq!(calls(&mut a), ["eep Update firefox,libreoffice"]);
    assert!(a.updates.eep_working);
    let _ = a.update(&core, Message::Updates(UM::After(After::Next)));
    assert_eq!(calls(&mut a), ["upgrade_system repo=true aur=true"]);
    let _ = a.update(&core, Message::Updates(UM::After(After::Next)));
    assert!(a.updates.checking, "then a check");
    let _ = a.update(&core, Message::Updates(UM::After(After::Next)));
    assert!(!a.updates.busy_any() || a.updates.checking);
    assert!(!a.updates.updating_all && !a.updates.working && !a.updates.eep_working);
    assert!(calls(&mut a).is_empty(), "each step once");
}

#[test]
fn while_one_runs_every_action_waits() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let _ = a.update(&core, Message::Updates(UM::UpdateSystem));
    assert_eq!(calls(&mut a), ["upgrade_system repo=true aur=true"]);
    assert!(a.updates.working);
    let _ = a.update(&core, Message::Updates(UM::UpdateAll));
    let _ = a.update(&core, Message::Updates(UM::UpdateDesktop));
    let _ = a.update(&core, Message::Updates(UM::RefreshLists));
    assert!(calls(&mut a).is_empty(), "nothing else starts");
    assert!(
        !test::app(&a, &core).has_text("Update system"),
        "it says Updating…"
    );
    let msgs = click(&a, &core, "Check again");
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, Message::Updates(UM::Check))),
        "the button waits"
    );
}

#[test]
fn the_desktops_update_is_the_system_upgrade_when_ewe_delivers_it() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    // the desktop group's foot says "Update system" (all of it rides [ewe])
    let _ = a.update(&core, Message::Updates(UM::UpdateDesktop));
    assert!(a.updates.ewe_working);
    assert_eq!(calls(&mut a), ["upgrade_system repo=true aur=true"]);
    // a desktop update that needs sudo in a terminal offers one
    let _ = a.update(&core, Message::Updates(UM::DesktopFailed(true)));
    let msgs = click(&a, &core, "Update in a terminal…");
    send_all(&mut a, &core, msgs);
    assert_eq!(calls(&mut a), ["update_ewe_in_terminal"]);
}

#[test]
fn one_appimage_updates_alone_and_leaves_the_list_when_it_landed() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let _ = a.update(
        &core,
        Message::Updates(UM::UpdateAppImage("obsidian".into())),
    );
    assert_eq!(calls(&mut a), ["update_appimage obsidian"]);
    let _ = a.update(
        &core,
        Message::Updates(UM::AppImageVersions(HashMap::from([(
            "obsidian".to_string(),
            "1.9.14".to_string(),
        )]))),
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("AppImages · 0"));
    assert!(ui.has_text("Your AppImages are up to date"));
    assert!(ui.has_text("10 updates available"));
    assert_eq!(a.store.updates_count, 10);
    // its tile in Installed no longer says so either
    let t = a
        .installed
        .tiles(&a)
        .into_iter()
        .find(|t| t.name == "Obsidian")
        .unwrap();
    assert_eq!(t.line, "AppImage");
}

#[test]
fn one_eep_app_updates_on_its_own() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let _ = a.update(&core, Message::Updates(UM::UpdateEep("firefox".into())));
    assert_eq!(calls(&mut a), ["eep Update firefox"]);
    // eep at work: the row says how far
    a.store
        .eep_busy
        .insert("eep:firefox".into(), "update".into());
    a.store.progress.insert(
        "eep:firefox".into(),
        komble::model::store::Progress {
            downloaded: 3,
            total: 6,
            integrating: false,
            stage: String::new(),
        },
    );
    assert!(test::app(&a, &core).has_text("Updating… 50%"));
}

#[test]
fn up_to_date_says_so_in_every_group() {
    let _pin = test::dark();
    let (a, core) = (
        app(
            Demo {
                up_to_date: true,
                ..Demo::default()
            },
            Page::Updates,
        ),
        core(),
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("You’re up to date"));
    assert!(ui.has_text("ewe desktop · up to date"));
    assert!(ui.has_text("Up to date"));
    assert!(ui.has_text("Your AppImages are up to date"));
    assert!(ui.has_text("Your eep apps are up to date"));
    assert!(ui.has_text("Your system is up to date"));
    assert!(!ui.has_text("Update all"));
}

#[test]
fn a_check_in_flight_says_checking() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Discover), core());
    let _ = a.update(&core, Message::Go(Page::Updates));
    assert!(a.updates.checking);
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Checking…"));
}

#[test]
fn without_pacman_contrib_the_page_offers_it() {
    let _pin = test::dark();
    // tall enough that the alert under the system group is in view
    let core = test::core_sized::<Komble>(Size::new(1280.0, 1400.0));
    let mut a = app(
        Demo {
            up_to_date: true,
            ..Demo::default()
        },
        Page::Updates,
    );
    a.updates.checkupdates = Some(false);
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Repository updates unknown"));
        assert!(ui.has_text("Full system updates need pacman-contrib"));
    }
    let msgs = click(&a, &core, "Install pacman-contrib");
    send_all(&mut a, &core, msgs);
    assert_eq!(calls(&mut a), ["install_pacman_contrib"]);
    assert!(test::app(&a, &core).has_text("Installing…"));
}

#[test]
fn a_restart_waits_until_it_is_acted_on() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    // ops' restart_state (Updates asks it when it opens)
    let _ = a.update(
        &core,
        Message::Ops(Op::Done(Box::new(Done::RestartState(Ok(
            serde_json::json!({
                "level": "reboot",
                "reasons": [
                    "linux 7.2.6 is installed; 7.2.5 is running",
                    "nvidia-open was rebuilt for it"
                ],
                "packages": ["linux"]
            }),
        ))))),
    );
    // its dialog shows once; "Later" leaves Updates' alert
    let _ = a.update(&core, Message::Ops(Op::RestartLater));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Restart to finish updating"));
        assert!(ui.has_text(
            "linux 7.2.6 is installed; 7.2.5 is running · nvidia-open was rebuilt for it"
        ));
    }
    let msgs = click(&a, &core, "Restart now");
    send_all(&mut a, &core, msgs);
    assert_eq!(calls(&mut a), ["restart reboot"]);
}

#[test]
fn the_desktop_updates_log_and_the_warnings_show() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let _ = a.update(
        &core,
        Message::Event(Event {
            name: "ewe-update".into(),
            payload: serde_json::json!({"event": "log", "line": "pulling origin/main"}),
        }),
    );
    a.updates.info.errors = vec!["eep: the index could not be fetched".into()];
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("pulling origin/main"));
    assert!(ui.has_text("Warnings"));
    assert!(ui.has_text("Some checks didn’t finish"));
}

#[test]
fn refresh_lists_then_checks() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Updates), core());
    let msgs = click(&a, &core, "Refresh lists");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Updates(UM::RefreshLists)))
    );
    send_all(&mut a, &core, msgs);
    assert!(a.updates.working);
    let _ = a.update(&core, Message::Updates(UM::Refreshed(Ok(String::new()))));
    assert!(test::app(&a, &core).has_text("Refreshed the package lists"));
    let _ = a.update(&core, Message::Updates(UM::After(After::Next)));
    assert!(a.updates.checking);
}

#[test]
fn a_long_grid_is_built_only_near_the_view() {
    use komble::model::installed::{Card, Cards};
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    if let Cards::List(cards) = &mut a.installed.lists.cards {
        for n in 0..300 {
            cards.push(Card {
                id: format!("sys-many-{n}"),
                name: format!("Zz app {n}"),
                kind: "gui".into(),
                source: "system".into(),
                from: "local".into(),
                present: true,
                ..Card::default()
            });
        }
    }
    // 322 tiles, 8 to a row: the first screen and a half is built, the end
    // is a space as tall as its rows until its block comes near
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Apps · 322"));
        assert!(ui.has_text("Bluetooth Manager"));
        assert!(!ui.has_text("Zz app 299"));
    }
    let last = 322usize.div_ceil(8).div_ceil(4) - 1;
    let _ = a.update(&core, Message::Installed(IM::Block(last, true)));
    assert!(test::app(&a, &core).has_text("Zz app 299"));
    let _ = a.update(&core, Message::Installed(IM::Block(last, false)));
    assert!(!test::app(&a, &core).has_text("Zz app 299"));
}

#[test]
fn the_pointer_moving_back_a_tile_keeps_its_more_button() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default(), Page::Installed), core());
    let (x, y) = (tile_key(&a, "Claude"), tile_key(&a, "Dota 2"));
    // from Dota 2 back to Claude: Claude's enter can come before Dota 2's leave
    let _ = a.update(&core, Message::Installed(IM::Hover(y.clone(), true)));
    let _ = a.update(&core, Message::Installed(IM::Hover(x.clone(), true)));
    let _ = a.update(&core, Message::Installed(IM::Hover(y, false)));
    assert_eq!(a.installed.hovered.as_deref(), Some(x.as_str()));
    let _ = a.update(&core, Message::Installed(IM::Hover(x, false)));
    assert!(a.installed.hovered.is_none());
}
