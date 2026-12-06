//! Plugins and Settings under `ewe::test`: the page with the dev mock's
//! plugins in, clicks and what `update` asks of `ewe-plugin` (the page's call
//! log — what 0.28 invoked), the sheets' fields, `--options=<id>`, Settings.
//! No task runs here: a call's answer is handed to `update` as the runtime
//! would. `plugins_stub.rs` runs the same calls through komble-core against
//! a stub `ewe-plugin`.

use std::sync::Arc;

use ewe::app::App;
use ewe::iced::Size;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::test;
use komble::app::{Komble, Message};
use komble::model::Page;
use komble::model::demo::Demo;
use komble::model::plugins::{Call, Filter, Msg, Place, Sheet, State};
use komble::model::{plugins_demo, settings};
use komble::services::backend::Backend;
use komble::services::launch::{Launch, Route};

fn core() -> ewe::app::Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

/// The window on Plugins with the dev mock's list read (`scene` picks the
/// mock's variant: `noplugins`, `oldewe`).
fn plugins_app(scene: Option<&str>) -> Komble {
    let mut a =
        Komble::new(Backend::Demo(Arc::new(Demo::default())), Launch::default()).with_demo_data();
    a.page = Page::Plugins;
    a.plugins.demo = Some(plugins_demo::state(scene));
    let list = plugins_demo::state(scene);
    let _ = komble::model::plugins::update(&mut a, Msg::Listed(Ok(list)));
    a
}

fn send(a: &mut Komble, core: &ewe::app::Core, m: Msg) {
    let _ = a.update(core, Message::Plugins(m));
}

fn last_call(a: &Komble) -> Option<&Call> {
    a.plugins.calls.last()
}

/// The plugin messages a click sent.
fn clicked(a: &Komble, core: &ewe::app::Core, text: &str) -> Vec<Msg> {
    let mut ui = test::app(a, core);
    ui.click_text(text);
    ui.messages()
        .into_iter()
        .filter_map(|m| match m {
            Message::Plugins(p) => Some(p),
            _ => None,
        })
        .collect()
}

#[test]
fn the_page_has_its_three_groups_as_0_28_had_them() {
    let _pin = test::dark();
    let (a, core) = (plugins_app(None), core());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Extras for your desktop, from ewe or from a git address."));
    assert!(ui.has_text("From ewe · 14"));
    assert!(ui.has_text("Other plugins · 2"));
    assert!(ui.has_text("From your other machine · 1"));
    assert!(ui.has_text("Needs networkmanager-l2tp"));
    assert!(
        ui.has_text("manifest.json: missing “entry”"),
        "Weather's problem"
    );
    assert!(ui.has_text("Was on"));
    assert!(ui.has_text("Hand-made"));
    assert!(
        !ui.has_text("Restore all"),
        "one plugin to fetch: no Restore all"
    );
}

#[test]
fn a_row_opens_its_sheet_and_the_trail_does_not() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    let msgs = clicked(&a, &core, "Dock");
    assert!(
        matches!(msgs.as_slice(), [Msg::Open(id)] if id == "ewe.dock"),
        "{msgs:?}"
    );
    send(&mut a, &core, Msg::Open("ewe.dock".into()));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    // a tag in the trail is not the row
    let msgs = clicked(&a, &core, "Network");
    assert!(msgs.is_empty(), "the trail swallows the click: {msgs:?}");
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("1.1.0 · From ewe"));
        assert!(ui.has_text("Off hides it everywhere; it stays installed"));
        assert!(ui.has_text("Intelligent auto-hide"));
        assert!(ui.has_text("Updates come with ewe"));
    }
    // Esc closes it
    let esc = a
        .shortcuts()
        .dispatch(&Key::Named(Named::Escape), Modifiers::empty(), false)
        .cloned()
        .expect("Esc is mapped");
    let _ = a.update(&core, esc);
    assert_eq!(a.plugins.sheet, None);
}

#[test]
fn the_switch_turns_a_plugin_off_through_ewe_plugin() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::SetEnabled("ewe.dock".into(), false));
    assert_eq!(
        last_call(&a),
        Some(&Call::SetEnabled("ewe.dock".into(), false))
    );
    assert_eq!(a.plugins.busy, "ewe.dock");
    assert!(test::app(&a, &core).has_text("Working…"));
    // one command at a time
    send(
        &mut a,
        &core,
        Msg::SetEnabled("ewe.clipboard".into(), false),
    );
    assert_eq!(
        last_call(&a),
        Some(&Call::SetEnabled("ewe.dock".into(), false))
    );
    send(
        &mut a,
        &core,
        Msg::Ran {
            ok: Some("Turned off **Dock**. The shell is restarting.".into()),
            result: Ok("disabled ewe.dock".into()),
        },
    );
    assert!(a.plugins.busy.is_empty());
    assert_eq!(a.ops.said, "Turned off **Dock**. The shell is restarting.");
    // the re-read sees the mock's flipped flag
    let list =
        komble::model::plugins_demo::answer(a.plugins.demo.as_mut().unwrap(), &Call::List).unwrap();
    send(
        &mut a,
        &core,
        Msg::Listed(Ok(serde_json::from_str(&list).unwrap())),
    );
    let dock = a
        .plugins
        .listing
        .as_ref()
        .unwrap()
        .entry("ewe.dock")
        .unwrap();
    assert!(!dock.enabled && !dock.lit());
}

#[test]
fn install_says_what_comes_first_then_installs() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Install("ewe.vpn".into()));
    assert_eq!(last_call(&a), Some(&Call::Install("ewe.vpn".into())));
    assert!(
        test::app(&a, &core)
            .has_text("Installing networkmanager-l2tp first. You may be asked for your password…")
    );
    // a plugin of the other machine is cloned from its address, as it was
    send(
        &mut a,
        &core,
        Msg::Ran {
            ok: None,
            result: Ok(String::new()),
        },
    );
    send(&mut a, &core, Msg::Install("acme.notes".into()));
    assert_eq!(
        last_call(&a),
        Some(&Call::Add(
            "https://github.com/acme/ewe-notes.git".into(),
            true
        ))
    );
}

#[test]
fn remove_is_two_presses_and_the_menu_arms_it_in_the_sheet() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::RemoveFromMenu("ewe.dock".into()));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    assert_eq!(a.plugins.confirming.as_deref(), Some("ewe.dock"));
    assert!(test::app(&a, &core).has_text("Remove Dock"));
    let before = a.plugins.calls.len();
    send(&mut a, &core, Msg::Disarm("ewe.dock".into()));
    assert!(test::app(&a, &core).has_text("Remove"));
    send(&mut a, &core, Msg::Remove("ewe.dock".into()));
    assert_eq!(a.plugins.calls.len(), before, "the first press only arms");
    send(&mut a, &core, Msg::Remove("ewe.dock".into()));
    assert_eq!(last_call(&a), Some(&Call::Remove("ewe.dock".into())));
}

#[test]
fn options_are_written_once_they_settle_one_after_another() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Open("ewe.sysmon".into()));
    {
        let mut ui = test::app(&a, &core);
        for words in [
            "Show in the bar",
            "Show on the desktop",
            "In the bar",
            "All three",
            "Speed in",
            "MB/s like downloads, or Mbit/s like speed tests",
            "On the desktop",
            "Above windows",
            "Above your windows; a fullscreen app still covers it.",
            "Lock position",
            "At 48, 64",
            "Arrange…",
        ] {
            assert!(ui.has_text(words), "{words}");
        }
    }
    // a segment sends the choice
    let msgs = clicked(&a, &core, "CPU + memory");
    assert!(
        matches!(msgs.as_slice(), [Msg::Set { id, key, value }]
            if id == "ewe.sysmon" && key == "bar_shows" && value == "CPU + memory"),
        "{msgs:?}"
    );
    // two picks inside the pause: only the last is written
    let set = |v: &str| Msg::Set {
        id: "ewe.sysmon".into(),
        key: "bar_shows".into(),
        value: v.into(),
    };
    send(&mut a, &core, set("Speed"));
    let first = a.plugins.settling("ewe.sysmon", "bar_shows").unwrap();
    send(&mut a, &core, set("CPU + memory"));
    let second = a.plugins.settling("ewe.sysmon", "bar_shows").unwrap();
    assert!(test::app(&a, &core).has_text("CPU + memory"));
    let calls = a.plugins.calls.len();
    let settled = |seq| Msg::Settled {
        id: "ewe.sysmon".into(),
        key: "bar_shows".into(),
        seq,
    };
    send(&mut a, &core, settled(first));
    assert_eq!(a.plugins.calls.len(), calls, "a stale pause writes nothing");
    send(&mut a, &core, settled(second));
    assert_eq!(
        last_call(&a),
        Some(&Call::Set {
            id: "ewe.sysmon".into(),
            key: "bar_shows".into(),
            value: "CPU + memory".into()
        })
    );
    // another option while that write runs waits for it
    send(
        &mut a,
        &core,
        Msg::Set {
            id: "ewe.sysmon".into(),
            key: "speed_unit".into(),
            value: "Mbit/s".into(),
        },
    );
    let seq = a.plugins.settling("ewe.sysmon", "speed_unit").unwrap();
    send(
        &mut a,
        &core,
        Msg::Settled {
            id: "ewe.sysmon".into(),
            key: "speed_unit".into(),
            seq,
        },
    );
    assert_eq!(a.plugins.queued(), 1);
    send(
        &mut a,
        &core,
        Msg::Written {
            id: "ewe.sysmon".into(),
            key: "bar_shows".into(),
            result: Ok("{}".into()),
        },
    );
    assert_eq!(a.ops.said, "Saved **In the bar** for System monitor");
    assert_eq!(
        last_call(&a),
        Some(&Call::Set {
            id: "ewe.sysmon".into(),
            key: "speed_unit".into(),
            value: "Mbit/s".into()
        })
    );
    assert_eq!(a.plugins.queued(), 0);
}

#[test]
fn a_number_is_written_on_enter_and_when_its_sheet_goes() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Open("ewe.clipboard".into()));
    assert!(test::app(&a, &core).has_text("Items to keep"));
    let draft = |t: &str| Msg::Draft {
        id: "ewe.clipboard".into(),
        key: "max".into(),
        text: t.into(),
    };
    send(&mut a, &core, draft("250"));
    send(
        &mut a,
        &core,
        Msg::Commit {
            id: "ewe.clipboard".into(),
            key: "max".into(),
        },
    );
    let seq = a.plugins.settling("ewe.clipboard", "max").unwrap();
    send(
        &mut a,
        &core,
        Msg::Settled {
            id: "ewe.clipboard".into(),
            key: "max".into(),
            seq,
        },
    );
    assert_eq!(
        last_call(&a),
        Some(&Call::Set {
            id: "ewe.clipboard".into(),
            key: "max".into(),
            value: "250".into()
        })
    );
    // typed, not entered: the sheet going writes it (a blur did in 0.28)
    send(
        &mut a,
        &core,
        Msg::Written {
            id: "ewe.clipboard".into(),
            key: "max".into(),
            result: Ok(String::new()),
        },
    );
    send(&mut a, &core, draft("300"));
    send(&mut a, &core, Msg::CloseSheet);
    assert!(a.plugins.settling("ewe.clipboard", "max").is_some());
}

#[test]
fn the_desktop_widget_and_the_bar_are_placed_through_ewe_plugin() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Open("ewe.sysmon".into()));
    send(&mut a, &core, Msg::ShowInBar("ewe.sysmon".into()));
    assert_eq!(last_call(&a), Some(&Call::Bar("ewe.sysmon".into(), false)));
    send(
        &mut a,
        &core,
        Msg::Ran {
            ok: Some("**System monitor** is hidden from the bar".into()),
            result: Ok(String::new()),
        },
    );
    let msgs = clicked(&a, &core, "Above everything");
    let [Msg::Place { id, place, ok }] = msgs.as_slice() else {
        panic!("{msgs:?}")
    };
    assert_eq!(id, "ewe.sysmon");
    assert_eq!(
        place,
        &Place {
            pin_level: Some("overlay".into()),
            ..Place::default()
        }
    );
    assert_eq!(ok, "Saved");
    let msgs = clicked(&a, &core, "Reset");
    assert!(
        matches!(msgs.as_slice(), [Msg::Place { place, .. }] if place.reset),
        "{msgs:?}"
    );
    send(&mut a, &core, msgs.into_iter().next().unwrap());
    assert_eq!(
        last_call(&a),
        Some(&Call::Place(
            "ewe.sysmon".into(),
            Place {
                reset: true,
                ..Place::default()
            }
        ))
    );
}

#[test]
fn options_flag_opens_that_sheet_once_the_list_is_read() {
    let core = core();
    let mut a =
        Komble::new(Backend::Demo(Arc::new(Demo::default())), Launch::default()).with_demo_data();
    let _ = a.route(&Route::Options("ewe.dock".into()));
    assert_eq!(a.page, Page::Plugins);
    assert_eq!(a.plugins.sheet, None, "not before the list");
    let _ = komble::model::plugins::update(&mut a, Msg::Listed(Ok(plugins_demo::state(None))));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    // a plugin this machine does not know: a word; the open sheet stays
    let _ = a.route(&Route::Options("acme.nothing".into()));
    let _ = komble::model::plugins::update(&mut a, Msg::Listed(Ok(plugins_demo::state(None))));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    let _pin = test::dark();
    assert!(
        test::app(&a, &core)
            .has_text("acme.nothing isn’t a plugin this machine knows. Add it with Add plugin…")
    );
    // a second launch with the flag does the same (single instance)
    let args = ewe::app::Args::parse(vec!["--options=ewe.sysmon".into()], "/".into());
    let _ = a.update(&core, Message::Activated(Box::new(Launch::parse(&args))));
    let _ = komble::model::plugins::update(&mut a, Msg::Listed(Ok(plugins_demo::state(None))));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.sysmon".into())));
}

#[test]
fn the_rail_to_the_open_page_keeps_its_sheet() {
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Open("ewe.dock".into()));
    let _ = a.update(&core, Message::Go(Page::Plugins));
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    let _ = a.update(&core, Message::Go(Page::Settings));
    let _ = a.update(&core, Message::Go(Page::Plugins));
    assert_eq!(a.plugins.sheet, None, "a page opened anew starts over");
    assert_eq!(last_call(&a), Some(&Call::List));
}

#[test]
fn add_plugin_clones_the_address_and_closes() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    let msgs = clicked(&a, &core, "Add plugin…");
    assert!(matches!(msgs.as_slice(), [Msg::OpenAdd]), "{msgs:?}");
    send(&mut a, &core, Msg::OpenAdd);
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Read it before you turn it on"));
        assert!(ui.has_text("https://… or git@… — Komble clones it and checks its manifest."));
    }
    send(&mut a, &core, Msg::Add);
    assert!(
        a.plugins.calls.iter().all(|c| !matches!(c, Call::Add(..))),
        "empty: nothing"
    );
    send(
        &mut a,
        &core,
        Msg::Url(" https://github.com/acme/ewe-x.git ".into()),
    );
    send(&mut a, &core, Msg::EnableNew(false));
    send(&mut a, &core, Msg::Add);
    assert_eq!(
        last_call(&a),
        Some(&Call::Add(
            "https://github.com/acme/ewe-x.git".into(),
            false
        ))
    );
    assert!(test::app(&a, &core).has_text("Cloning…"));
    send(
        &mut a,
        &core,
        Msg::Ran {
            ok: None,
            result: Ok("cloned acme.x\ninstalled acme.x".into()),
        },
    );
    assert_eq!(a.plugins.sheet, None);
    assert!(a.plugins.url.is_empty());
    assert!(
        test::app(&a, &core).has_text("installed acme.x"),
        "the tool's last line"
    );
}

#[test]
fn new_plugin_creates_the_repository_with_the_kinds_picked() {
    let _pin = test::dark();
    let core = test::core_sized::<Komble>(Size::new(1280.0, 1600.0));
    let mut a = plugins_app(Some("noplugins"));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("No plugins from a git address yet"));
    }
    let msgs = clicked(&a, &core, "New plugin…");
    assert!(matches!(msgs.as_slice(), [Msg::OpenNew]), "{msgs:?}");
    send(&mut a, &core, Msg::OpenNew);
    assert!(!a.plugins.can_create());
    send(&mut a, &core, Msg::NewId("acme.clock".into()));
    send(&mut a, &core, Msg::NewKind(2, true));
    send(&mut a, &core, Msg::DirPicked(Some("/home/a/src".into())));
    assert!(test::app(&a, &core).has_text("/home/a/src"));
    send(&mut a, &core, Msg::Create);
    assert_eq!(
        last_call(&a),
        Some(&Call::Create {
            id: "acme.clock".into(),
            name: String::new(),
            kinds: vec!["bar-widget".into(), "panel".into()],
            dir: "/home/a/src".into(),
        })
    );
}

#[test]
fn filters_and_the_states_of_an_older_ewe() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Show(Filter::On));
    {
        let mut ui = test::app(&a, &core);
        assert!(!ui.has_text("Insomnia"));
        assert!(ui.has_text("Big clock"));
        assert!(!ui.has_text("From your other machine"));
    }
    let a = plugins_app(Some("oldewe noplugins"));
    let mut ui = test::app(&a, &core);
    assert!(!ui.has_text("From ewe"));
    assert!(ui.has_text("Installed · 5"));
    let a = plugins_app(Some("oldewe"));
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Installed · 7"));
    assert!(ui.has_text("From your other machine · 1"));
}

#[test]
fn a_broken_plugin_cannot_be_turned_on() {
    let _pin = test::dark();
    let (mut a, core) = (plugins_app(None), core());
    send(&mut a, &core, Msg::Open("me.weather".into()));
    let e = a.plugins.current().unwrap();
    assert_eq!(e.state, State::Installed);
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("It doesn’t load, so it can’t be turned on"));
    assert!(ui.has_text("This plugin doesn’t load"));
    assert!(ui.has_text("Not from ewe"));
    assert!(ui.has_text("Remove keeps a backup copy"));
}

#[test]
fn the_page_reads_again_on_focus_but_never_while_a_command_runs() {
    let (mut a, core) = (plugins_app(None), core());
    let n = a.plugins.calls.len();
    let _ = a.update(&core, Message::Focused);
    assert_eq!(last_call(&a), Some(&Call::List));
    assert_eq!(a.plugins.calls.len(), n + 1);
    send(&mut a, &core, Msg::Install("ewe.insomnia".into()));
    let _ = a.update(&core, Message::Focused);
    send(&mut a, &core, Msg::Load);
    assert_eq!(last_call(&a), Some(&Call::Install("ewe.insomnia".into())));
}

// ── Settings ────────────────────────────────────────────────────────────────

fn settings_app(scene: &str) -> Komble {
    let launch = Launch {
        shot: Some(scene.into()),
        ..Launch::default()
    };
    let mut a = Komble::new(Backend::Demo(Arc::new(Demo::default())), launch).with_demo_data();
    a.page = Page::Settings;
    let _ = settings::update(&mut a, settings::Msg::Read(settings::Prefs::default()));
    let _ = settings::update(
        &mut a,
        settings::Msg::System(
            Some(settings::System {
                fuse2: false,
                pkexec: true,
                pacman: true,
                helper_installed: false,
                gnome: false,
                appindicator_ok: true,
            }),
            false,
        ),
    );
    let _ = settings::update(
        &mut a,
        settings::Msg::Eep(Some(settings::Eep {
            ready: false,
            problems: vec!["No graphics driver for eep apps yet (eep driver install).".into()],
        })),
    );
    a
}

#[test]
fn settings_shows_the_checks_and_saves_the_copy() {
    let _pin = test::dark();
    let (mut a, core) = (settings_app("settings"), core());
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Checks every 6 hours while Komble is open"));
        assert!(ui.has_text("Missing"));
        assert!(ui.has_text("Install fuse2"));
        assert!(ui.has_text("Not ready"));
        assert!(ui.has_text("No graphics driver for eep apps yet (eep driver install)."));
        assert!(ui.has_text("Without the helper, package actions call pkexec and pacman directly: one password prompt per action. The PKGBUILD installs the helper and its polkit policy."));
        assert!(!ui.has_text("Copy manifest"));
    }
    let _ = a.update(
        &core,
        Message::Prefs(settings::Msg::Token("ghp_abc".into())),
    );
    let _ = a.update(&core, Message::Prefs(settings::Msg::NotifyUpdates(false)));
    assert_eq!(a.prefs.saved.github_token, "", "kept until Save");
    let _ = a.update(&core, Message::Prefs(settings::Msg::Advanced(true)));
    assert!(test::app(&a, &core).has_text("Copy manifest"));
    let _ = a.update(
        &core,
        Message::Prefs(settings::Msg::Stored(Ok({
            settings::Prefs {
                advanced_mode: true,
                ..settings::Prefs::default()
            }
        }))),
    );
    assert_eq!(
        a.prefs.draft.github_token, "ghp_abc",
        "advanced keeps the draft"
    );
    let msgs = {
        let mut ui = test::app(&a, &core);
        ui.click_text("Save settings");
        ui.messages()
    };
    assert!(
        matches!(msgs.as_slice(), [Message::Prefs(settings::Msg::Save)]),
        "{msgs:?}"
    );
    let saved = a.prefs.draft.clone();
    let _ = a.update(&core, Message::Prefs(settings::Msg::Saved(Ok(saved))));
    assert_eq!(
        a.prefs.saved.token().as_deref(),
        Some("ghp_abc"),
        "GitHub calls use it"
    );
    assert!(!a.prefs.saved.notify_updates);
    assert!(test::app(&a, &core).has_text("Saved the settings"));
}

#[test]
fn settings_json_is_the_tauri_builds_file() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = komble_core::Ctx::quiet(dir.path());
    // what the Tauri build left: a key of its own and a value
    komble_core::store::set(
        &ctx,
        settings::FILE,
        "minimizeToTray",
        serde_json::json!(true),
    )
    .unwrap();
    komble_core::store::set(
        &ctx,
        settings::FILE,
        "githubToken",
        serde_json::json!("ghp_old"),
    )
    .unwrap();
    let mut p = settings::read(&ctx);
    assert_eq!(p.github_token, "ghp_old");
    assert!(p.notify_updates, "a missing key keeps its default");
    p.appimage_dir = "/data/apps".into();
    p.notify_updates = false;
    settings::write(&ctx, &p).unwrap();
    let raw = komble_core::store::read_all(&ctx, settings::FILE);
    assert_eq!(raw["appimageDir"], "/data/apps");
    assert_eq!(raw["notifyUpdates"], false);
    assert_eq!(raw["theme"], "system");
    assert_eq!(raw["hintShown"], false);
    assert_eq!(raw["minimizeToTray"], true, "another key is left as it was");
    assert_eq!(settings::read(&ctx), p);
}

#[test]
fn a_wizard_a_second_launch_opens_comes_over_the_plugin_sheet() {
    use komble::services::aur::{DEMO_APPIMAGE, demo_file_info};
    use komble::view::wizard::WizardMsg;
    let _pin = test::dark();
    // narrow: the floating sheet covers the window, the wizard's Cancel too
    let core = test::core_sized::<Komble>(Size::new(560.0, 720.0));
    let mut a = plugins_app(None);
    send(&mut a, &core, Msg::Open("ewe.dock".into()));
    let _ = komble::view::wizard::open_wizard(&mut a, DEMO_APPIMAGE.into());
    let _ = a.update(
        &core,
        Message::Wizard(WizardMsg::Info(
            DEMO_APPIMAGE.into(),
            Ok(demo_file_info(DEMO_APPIMAGE)),
        )),
    );
    assert_eq!(a.plugins.sheet, Some(Sheet::Plugin("ewe.dock".into())));
    let mut ui = test::app(&a, &core);
    ui.click_text("Cancel");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Wizard(WizardMsg::Close))),
        "the wizard is on top and takes the click: {msgs:?}"
    );
}
