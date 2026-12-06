//! The AUR page, the install wizard, drops and `komble <file>` under
//! `ewe::test`, on the demo's answers. No task runs, so nothing is fetched,
//! built or installed: the answers a task would bring are handed to `update`.

use std::path::PathBuf;
use std::sync::Arc;

use ewe::app::{App, Args};
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::{Point, Size, window};
use ewe::test;
use ewe::transfer::{Action, DropEvent, Payload};
use komble::app::{Komble, Message, Op};
use komble::model::Page;
use komble::model::demo::Demo;
use komble::model::wizard::Step;
use komble::services::aur::{DEMO_APPIMAGE, DEMO_PKGBUILD, demo_file_info, demo_hits};
use komble::services::backend::Backend;
use komble::services::launch::Launch;
use komble::view::aur::AurMsg;
use komble::view::wizard::WizardMsg;
use komble_core::pacman::AurMeta;

fn app(demo: Demo) -> Komble {
    Komble::new(Backend::Demo(Arc::new(demo)), Launch::default()).with_demo_data()
}

fn core() -> ewe::app::Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

fn esc(a: &Komble) -> Message {
    a.shortcuts()
        .dispatch(&Key::Named(Named::Escape), Modifiers::empty(), false)
        .cloned()
        .expect("Esc is mapped")
}

/// The messages a click on `label` sends.
fn click(a: &Komble, core: &ewe::app::Core, label: &str) -> Vec<Message> {
    let mut ui = test::app(a, core);
    ui.click_text(label);
    ui.messages()
}

fn aur(m: AurMsg) -> Message {
    Message::Aur(m)
}

const VSCODE: &str = "visual-studio-code-bin";

/// The AUR page with "code" searched and its hits in.
fn searched() -> (Komble, ewe::app::Core) {
    let (mut a, core) = (app(Demo::default()), core());
    let _ = a.update(&core, Message::Go(Page::Aur));
    let _ = a.update(&core, aur(AurMsg::Query("code".into())));
    let seq = a.aur.seq;
    let _ = a.update(&core, aur(AurMsg::Search(seq)));
    assert!(a.aur.searching);
    let _ = a.update(&core, aur(AurMsg::Found(seq, Ok(demo_hits()))));
    (a, core)
}

#[test]
fn the_page_puts_the_gate_first_and_lists_hits_with_their_review() {
    let _pin = test::dark();
    let (a, core) = searched();
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Read the PKGBUILD before you build"));
    assert!(ui.has_text("zen-browser-bin"));
    assert!(ui.has_text("1.104.0-1"));
    assert!(
        ui.has_text("Installed"),
        "an installed hit has no review button"
    );
    assert!(ui.has_text("Review PKGBUILD"));
    assert!(ui.has_text("Install a package file"));
    // nothing is open, so nothing can build
    assert!(!ui.has_text("I’ve read it, build and install"));
}

#[test]
fn nothing_builds_before_its_pkgbuild_is_on_screen() {
    let _pin = test::dark();
    let (mut a, _) = searched();
    // tall enough that the card's foot is in view without scrolling
    let core = test::core_sized::<Komble>(Size::new(1280.0, 1400.0));
    // the gate is shut with no review open: the message is refused
    let _ = a.update(&core, aur(AurMsg::Build));
    assert!(!a.aur.building);

    let review = click(&a, &core, "Review PKGBUILD")
        .into_iter()
        .find(|m| matches!(m, Message::Aur(AurMsg::Review(n)) if n == VSCODE))
        .expect("the hit's button opens its review");
    let _ = a.update(&core, review);
    assert_eq!(a.aur.query, "code", "a hit's review keeps the search");
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text(&format!("PKGBUILD of {VSCODE}")));
        assert!(ui.has_text("Fetching…"));
        assert!(!ui.has_text("I’ve read it, build and install"));
    }
    // still fetching: refused
    let _ = a.update(&core, aur(AurMsg::Build));
    assert!(!a.aur.building);
    // another package's text does not open this one's gate
    let _ = a.update(
        &core,
        aur(AurMsg::Pkgbuild("paru".into(), Ok("pkgname=paru".into()))),
    );
    let _ = a.update(&core, aur(AurMsg::Build));
    assert!(!a.aur.building);

    let _ = a.update(
        &core,
        aur(AurMsg::Pkgbuild(VSCODE.into(), Ok(DEMO_PKGBUILD.into()))),
    );
    let meta = AurMeta {
        validpgpkeys: vec!["BC528686B50D79E339D3721CEB3E94ADBE1229CF".into()],
        ..AurMeta::default()
    };
    let _ = a.update(&core, aur(AurMsg::Meta(VSCODE.into(), Some(meta))));
    let build = {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("The sources are PGP-signed"));
        assert!(ui.has_text("Skip the signature check (unsafe: only if the key can’t be fetched)"));
        ui.click_text("I’ve read it, build and install");
        ui.messages()
            .into_iter()
            .find(|m| matches!(m, Message::Aur(AurMsg::Build)))
            .expect("the gate is open")
    };
    let _ = a.update(&core, build);
    assert!(a.aur.building);
    assert!(!a.aur.skip_pgp, "the signature check stays on unless asked");
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Starting…"));
    }
    // a second press while it builds is refused
    let _ = a.update(&core, aur(AurMsg::Build));
    assert!(a.aur.building);
}

#[test]
fn a_failed_build_keeps_its_log_on_the_card_and_a_done_one_opens_the_next() {
    let _pin = test::dark();
    let (mut a, core) = searched();
    a.aur.queue = vec!["paru-bin".into()];
    let _ = a.update(&core, aur(AurMsg::Review(VSCODE.into())));
    let _ = a.update(
        &core,
        aur(AurMsg::Pkgbuild(VSCODE.into(), Ok(DEMO_PKGBUILD.into()))),
    );
    let _ = a.update(&core, aur(AurMsg::Build));
    let event = |name: &str, payload: serde_json::Value| {
        Message::Event(komble::services::events::Event {
            name: name.into(),
            payload,
        })
    };
    let _ = a.update(
        &core,
        event(
            "install-progress",
            serde_json::json!({ "id": VSCODE, "stage": "build" }),
        ),
    );
    assert_eq!(a.aur.stage, "Building");
    let _ = a.update(
        &core,
        event(
            "install-log",
            serde_json::json!({ "id": VSCODE, "ok": false, "log": "==> ERROR: no source" }),
        ),
    );
    let _ = a.update(
        &core,
        aur(AurMsg::Built(VSCODE.into(), Err("makepkg failed".into()))),
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text(&format!("Couldn’t build {VSCODE}")));
        assert!(ui.has_text("==> ERROR: no source"), "the full log is open");
        assert!(ui.has_text("Hide the full log"));
        assert!(ui.has_text("Try again"));
    }
    let _ = a.update(&core, aur(AurMsg::ToggleLog));
    assert!(test::app(&a, &core).has_text("makepkg failed"));

    let _ = a.update(&core, aur(AurMsg::Build));
    let _ = a.update(&core, aur(AurMsg::Built(VSCODE.into(), Ok(String::new()))));
    assert_eq!(
        a.aur.reviewing.as_deref(),
        Some("paru-bin"),
        "the queue's next review opens by itself"
    );
    assert_eq!(a.aur.query, "paru-bin");
    assert!(a.aur.queue.is_empty());
}

#[test]
fn an_aur_pick_in_for_you_reviews_it_and_queues_the_other_picks() {
    let _pin = test::dark();
    let (mut a, core) = (
        app(Demo {
            picks: true,
            ..Demo::default()
        }),
        core(),
    );
    let _ = a.update(&core, Message::Go(Page::ForYou));
    let first = a
        .store
        .picks
        .iter()
        .find(|p| p.source == "aur")
        .map(|p| p.pkg.clone())
        .expect("an AUR pick");
    let _ = a.update(
        &core,
        Message::Ops(Op::InstallPick(first.clone(), "aur".into())),
    );
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.reviewing.as_deref(), Some(first.as_str()));
    assert_eq!(a.aur.query, first);
    let others: Vec<String> = a
        .store
        .picks
        .iter()
        .filter(|p| p.source == "aur" && p.pkg != first)
        .map(|p| p.pkg.clone())
        .collect();
    assert!(!others.is_empty());
    assert_eq!(a.aur.queue, others);
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text(&a.aur.queue_title()));
    assert!(ui.has_text("Skip to the next"));
    assert!(ui.has_text("Stop"));
}

#[test]
fn discovers_review_leaves_the_queue_as_it_is() {
    let (mut a, core) = (app(Demo::default()), core());
    a.aur.queue = vec!["yay-bin".into()];
    let _ = a.update(&core, Message::Ops(Op::Review("paru-bin".into())));
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.reviewing.as_deref(), Some("paru-bin"));
    assert_eq!(a.aur.queue, vec!["yay-bin".to_string()]);
}

#[test]
fn the_wizard_goes_details_install_done_and_esc_waits_while_it_installs() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let _ = komble::view::wizard::open_wizard(&mut a, DEMO_APPIMAGE.into());
    assert!(
        !test::app(&a, &core).has_text("Install this AppImage?"),
        "drawn once the file is read"
    );
    let _ = a.update(
        &core,
        Message::Wizard(WizardMsg::Info(
            DEMO_APPIMAGE.into(),
            Ok(demo_file_info(DEMO_APPIMAGE)),
        )),
    );
    let install = {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Install this AppImage?"));
        assert!(ui.has_text("Step 1 of 3"));
        assert!(ui.has_text("Cursor-1.6.27-x86_64.AppImage"));
        assert!(ui.has_text("/home/you/Downloads · 215\u{a0}MB"));
        assert!(ui.has_text("Details"));
        ui.click_id(ewe::iced::widget::Id::new(komble::view::wizard::PRIMARY));
        ui.messages()
            .into_iter()
            .find(|m| matches!(m, Message::Wizard(WizardMsg::Install)))
            .expect("Install is enabled with a name")
    };
    let _ = a.update(&core, install);
    let w = a.wizard.as_ref().expect("open");
    assert_eq!(w.step, Step::Installing);
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Installing Cursor…"));
        assert!(ui.has_text("Copying it into place…"));
        assert!(ui.has_text("Step 2 of 3"));
    }
    let _ = a.update(&core, esc(&a));
    assert!(a.wizard.is_some(), "Esc waits while it installs");
    let _ = a.update(&core, Message::Wizard(WizardMsg::Installed(Ok(()))));
    let done = {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Installed Cursor"));
        assert!(ui.has_text("Step 3 of 3"));
        ui.click_id(ewe::iced::widget::Id::new(komble::view::wizard::PRIMARY));
        ui.messages()
    };
    for m in done {
        let _ = a.update(&core, m);
    }
    assert!(a.wizard.is_none());
}

#[test]
fn the_wizard_wants_a_name_and_shows_why_an_install_failed() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let _ = komble::view::wizard::open_wizard(&mut a, DEMO_APPIMAGE.into());
    let _ = a.update(
        &core,
        Message::Wizard(WizardMsg::Info(
            DEMO_APPIMAGE.into(),
            Ok(demo_file_info(DEMO_APPIMAGE)),
        )),
    );
    let _ = a.update(&core, Message::Wizard(WizardMsg::Name("  ".into())));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Give the app a name."));
    }
    let _ = a.update(&core, Message::Wizard(WizardMsg::Install));
    assert_eq!(
        a.wizard.as_ref().map(|w| w.step),
        Some(Step::Info),
        "no name, no install"
    );
    let _ = a.update(&core, Message::Wizard(WizardMsg::Name("Cursor".into())));
    let _ = a.update(&core, Message::Wizard(WizardMsg::Install));
    let _ = a.update(
        &core,
        Message::Wizard(WizardMsg::Installed(Err("No space left on device".into()))),
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Couldn’t install Cursor"));
    assert!(ui.has_text("No space left on device"));
    assert!(ui.has_text("Step 1 of 3"));
}

#[test]
fn a_drop_shows_the_zone_then_opens_what_it_carries() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let win = window::Id::unique();
    let _ = a.update(
        &core,
        Message::Drop(DropEvent::Enter {
            window: win,
            position: Point::ORIGIN,
            mimes: vec!["text/uri-list".into()],
        }),
    );
    assert!(test::app(&a, &core).has_text("Drop to install"));
    let _ = a.update(&core, Message::Drop(DropEvent::Leave { window: win }));
    assert!(!test::app(&a, &core).has_text("Drop to install"));

    let drop = |paths: &[&str]| {
        Message::Drop(DropEvent::Drop {
            window: win,
            position: Point::ORIGIN,
            payload: Payload {
                paths: paths.iter().map(PathBuf::from).collect(),
                text: None,
            },
            action: Action::Copy,
        })
    };
    let _ = a.update(&core, drop(&["/d/notes.txt", "/d/Zed.AppImage"]));
    assert_eq!(
        a.wizard.as_ref().map(|w| w.file.as_str()),
        Some("/d/Zed.AppImage")
    );
    a.wizard = None;
    let _ = a.update(&core, drop(&["/d/paru-bin-2.1.1-1-x86_64.pkg.tar.zst"]));
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.local_path, "/d/paru-bin-2.1.1-1-x86_64.pkg.tar.zst");
    assert!(test::app(&a, &core).has_text("Install a package file"));
    assert!(a.toasts.is_empty());
    let _ = a.update(&core, drop(&["/d/notes.txt"]));
    assert!(
        !a.toasts.is_empty(),
        "something else: the toast says what Komble takes"
    );
}

#[test]
fn komble_with_a_file_opens_the_wizard_or_the_package_installer() {
    let home = PathBuf::from("/home/you");
    let mut core = core();
    // --shot: the demo back end, so nothing of the session is touched
    core.args = Args::parse(
        vec![
            "--shot=wizard-launch".into(),
            "file:///home/you/Downloads/Zed%20Beta.AppImage".into(),
        ],
        home.clone(),
    );
    let (a, _) = Komble::init(&core);
    assert_eq!(
        a.wizard.as_ref().map(|w| w.file.as_str()),
        Some("/home/you/Downloads/Zed Beta.AppImage")
    );
    core.args = Args::parse(
        vec![
            "--shot=wizard-launch".into(),
            "/home/you/paru-bin-2.1.1-1-x86_64.pkg.tar.zst".into(),
        ],
        home.clone(),
    );
    let (mut a, _) = Komble::init(&core);
    assert!(a.wizard.is_none());
    assert_eq!(a.page, Page::Aur);
    assert_eq!(
        a.aur.local_path,
        "/home/you/paru-bin-2.1.1-1-x86_64.pkg.tar.zst"
    );
    // a second launch with an AppImage, while the window is open
    let second = Launch::parse(&Args::parse(vec!["/home/you/Zed.AppImage".into()], home));
    let _ = a.update(&core, Message::Activated(Box::new(second)));
    assert_eq!(
        a.wizard.as_ref().map(|w| w.file.as_str()),
        Some("/home/you/Zed.AppImage")
    );
}

#[test]
fn the_wizard_says_when_eep_moves_the_file_and_when_komble_copies_it() {
    let _pin = test::dark();
    for (eep, words, not) in [
        (
            false,
            "Komble copies it to your AppImage folder, makes it executable and adds a menu entry with its icon. No password needed.",
            "It moves into Applications",
        ),
        (
            true,
            "It moves into Applications as an app of its own, with a menu entry and its icon. You may be asked for your password.",
            "Komble copies it",
        ),
    ] {
        let (mut a, core) = (app(Demo::default()), core());
        let _ = komble::view::wizard::open_wizard(&mut a, DEMO_APPIMAGE.into());
        let mut info = demo_file_info(DEMO_APPIMAGE);
        info.eep = eep;
        let _ = a.update(
            &core,
            Message::Wizard(WizardMsg::Info(DEMO_APPIMAGE.into(), Ok(info))),
        );
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text(words), "eep {eep}: {words}");
        assert!(!ui.has_text(not));
    }
}
