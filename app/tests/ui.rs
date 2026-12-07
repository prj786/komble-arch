//! Komble under `ewe::test`: the window with the demo's answers in (what
//! dev-mock.html answers the Tauri page), clicks and keys, and what `update`
//! does with them. No task runs, so nothing is read, fetched or installed.

use std::sync::Arc;

use ewe::app::App;
use ewe::iced::Size;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::test;
use komble::app::{DiscoverMsg, Komble, Message, Op};
use komble::model::Page;
use komble::model::demo::Demo;
use komble::services::backend::{Backend, Reply};
use komble::services::launch::{Launch, Route};

fn app(demo: Demo) -> Komble {
    Komble::new(Backend::Demo(Arc::new(demo)), Launch::default()).with_demo_data()
}

fn core() -> ewe::app::Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

/// What a key press sends through the app's shortcut map.
fn key(app: &Komble, key: Key, mods: Modifiers) -> Option<Message> {
    app.shortcuts().dispatch(&key, mods, false).cloned()
}

#[test]
fn discover_shows_eep_apps_then_appimages_with_popular_above() {
    let _pin = test::dark();
    let (a, core) = (app(Demo::default()), core());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Discover"));
    assert!(ui.has_text(
        "8 eep apps, 9 AppImages from the AM catalog, plus the Arch repositories and the AUR"
    ));
    assert!(ui.has_text("Popular"));
    assert!(ui.has_text("Code editors and IDEs"));
    assert!(ui.has_text("Calculator"));
    assert!(ui.has_text("Command-line tool"), "ripgrep's line");
    // the rail counts the updates: eight packages and two eep apps
    assert!(ui.has_text("10"));
}

#[test]
fn a_card_opens_the_apps_page_and_esc_closes_it() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let msgs = {
        let mut ui = test::app(&a, &core);
        ui.click_text("Calculator");
        ui.messages()
    };
    let open = msgs
        .into_iter()
        .find(|m| matches!(m, Message::Open(_)))
        .expect("the card opens its page");
    let _ = a.update(&core, open);
    let d = a.detail.as_ref().expect("the app's page");
    assert_eq!(d.item.name, "Calculator");
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("361\u{a0}MB download"));
        assert!(ui.has_text("Installs to Applications"));
        assert!(ui.has_text("Homepage"));
    }
    let esc = key(&a, Key::Named(Named::Escape), Modifiers::empty()).expect("Esc is mapped");
    let _ = a.update(&core, esc);
    assert!(a.detail.is_none());
}

#[test]
fn an_appimage_page_waits_for_its_release_then_shows_it() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let zed = a
        .store
        .catalog
        .iter()
        .find(|i| i.id == "zed")
        .cloned()
        .unwrap();
    let _ = a.update(&core, Message::Open(Box::new(zed)));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Checking the latest version…"));
        assert!(ui.has_text("by Zed Industries"));
    }
    let (github, release) = komble::model::demo::am_release();
    let _ = a.update(
        &core,
        Message::Reply(Box::new(Reply::Release {
            id: "zed".into(),
            result: Ok((github, release)),
        })),
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("0.203.4"));
    // the GitHub page an AM recipe names is kept for the install, never
    // shown: the Tauri page did not show it either (detail-needs reference)
    assert!(!ui.has_text("GitHub"));
    assert_eq!(
        a.detail.as_ref().unwrap().github.as_deref(),
        Some("https://github.com/zed-industries/zed")
    );
}

#[test]
fn ctrl_numbers_walk_the_rail_in_its_order() {
    let a = app(Demo::default());
    for (n, page) in [
        (1, Page::Discover),
        (2, Page::ForYou),
        (3, Page::Aur),
        (5, Page::Updates),
        (7, Page::Settings),
    ] {
        let m = key(&a, Key::Character(n.to_string().into()), Modifiers::CTRL)
            .expect("Ctrl+number is mapped");
        assert!(matches!(m, Message::Shortcut(p) if p == page), "Ctrl+{n}");
    }
}

#[test]
fn the_rail_opens_for_you_with_the_manifest() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let msgs = {
        let mut ui = test::app(&a, &core);
        ui.click_text("For you");
        ui.messages()
    };
    for m in msgs {
        let _ = a.update(&core, m);
    }
    assert_eq!(a.page, Page::ForYou);
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("4 apps missing from this machine"));
    assert!(ui.has_text(
        "2 from the repositories install in one go; 1 from the AUR waits for your review."
    ));
    assert!(ui.has_text("Missing from this machine · 4"));
    assert!(ui.has_text("Already installed · 3"));
    assert!(ui.has_text("+3 part of ewe"));
}

#[test]
fn picks_wait_on_for_you_with_their_curated_names() {
    let _pin = test::light();
    let (mut a, core) = (
        app(Demo {
            picks: true,
            ..Demo::default()
        }),
        core(),
    );
    let _ = a.update(&core, Message::Go(Page::ForYou));
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Apps you picked while installing ewe · 4"));
    assert!(ui.has_text("Spotify"));
    assert!(ui.has_text("Dismiss all"));
    assert!(ui.has_text("The apps you picked, and the ones from your other computers"));
}

#[test]
fn a_query_narrows_the_grid_and_a_miss_says_what_to_drop() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let _ = a.update(
        &core,
        Message::Discover(DiscoverMsg::Query("obsidian".into())),
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Obsidian"));
        assert!(
            !ui.has_text("Popular"),
            "a typed query hides the curated lists"
        );
    }
    let _ = a.update(
        &core,
        Message::Discover(DiscoverMsg::Source(
            komble::model::discover::Source::AppImage,
        )),
    );
    let _ = a.update(
        &core,
        Message::Discover(DiscoverMsg::Query("photoshop".into())),
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("No apps match “photoshop”"));
    assert!(ui.has_text("Only AppImages were searched."));
    assert!(ui.has_text("Search everything"));
}

#[test]
fn a_curated_chip_shows_its_apps_and_the_way_back() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let msgs = {
        let mut ui = test::app(&a, &core);
        ui.click_text("Code editors and IDEs");
        ui.messages()
    };
    for m in msgs {
        let _ = a.update(&core, m);
    }
    assert_eq!(a.discover.curated, "editors");
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Back to the full catalog"));
    assert!(ui.has_text("Visual Studio Code"));
}

#[test]
fn an_aur_review_never_installs_it_goes_to_the_aur_page() {
    let (mut a, core) = (app(Demo::default()), core());
    let _ = a.update(&core, Message::Ops(Op::Review("brave-bin".into())));
    assert_eq!(a.page, Page::Aur);
    assert!(a.detail.is_none());
}

#[test]
fn launch_flags_land_on_their_pages() {
    let (mut a, _core) = (app(Demo::default()), core());
    let _ = a.route(&Route::Search("pdf viewer".into()));
    assert_eq!(
        (a.page, a.discover.query.as_str()),
        (Page::Discover, "pdf viewer")
    );
    let _ = a.route(&Route::Page(Page::Updates));
    assert_eq!(a.page, Page::Updates);
    let _ = a.route(&Route::Options("ewe.dock".into()));
    assert_eq!(a.page, Page::Plugins);
}

#[test]
fn below_720px_the_rail_shows_icons_only() {
    let _pin = test::dark();
    let a = app(Demo::default());
    let core = test::core_sized::<Komble>(Size::new(700.0, 720.0));
    let mut ui = test::app(&a, &core);
    assert!(
        !ui.has_text("Get apps"),
        "no group headings in the collapsed rail"
    );
    assert!(ui.has_text("Discover"), "the page title stays");
}
