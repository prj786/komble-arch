//! Flows across the pages, run the way the window runs them: every `Task` an
//! `update` returns is driven ([`Runner`]: iced's task streams on a tokio
//! runtime, the messages fed back to `update` in the order they come), so a
//! click goes through the page, ops, the demo's stand-in transaction (its
//! `install-progress` events and pauses, dev-mock.html's answers) and back.
//! Nothing is installed: the demo back end never runs komble-core's
//! transactions, `pkexec`, pacman, makepkg, eep or ewe-plugin.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ewe::app::{App, Args, Core};
use ewe::iced::futures::StreamExt;
use ewe::iced::futures::stream::{BoxStream, SelectAll};
use ewe::iced::{Point, Size, Task, window};
use ewe::test;
use ewe::transfer::{Action as DropAction, DropEvent, Payload};
use iced_runtime::Action;
use komble::app::{Komble, Message};
use komble::model::Page;
use komble::model::demo::Demo;
use komble::model::discover::Source;
use komble::model::installed::{self, Msg as IM};
use komble::model::plugins::{Msg as PM, State};
use komble::model::updates::{self, Msg as UM};
use komble::model::wizard::Step;
use komble::ops::{self, Dialog, Op};
use komble::services::backend::Backend;
use komble::services::launch::Launch;
use komble::view::aur::AurMsg;
use komble::view::wizard::WizardMsg;

fn app(demo: Demo) -> Komble {
    Komble::new(Backend::Demo(Arc::new(demo)), Launch::default()).with_demo_data()
}

fn core() -> Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

/// The window's task loop, without the window: the tasks `update` returns
/// run on a tokio runtime; their messages go back to `update` as they come.
/// Widget, window and clipboard actions are dropped (no window here).
struct Runner {
    rt: tokio::runtime::Runtime,
    streams: SelectAll<BoxStream<'static, Action<Message>>>,
}

impl Runner {
    fn new() -> Runner {
        Runner {
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .expect("a runtime"),
            streams: SelectAll::new(),
        }
    }

    fn push(&mut self, t: Task<Message>) {
        if let Some(s) = iced_runtime::task::into_stream(t) {
            self.streams.push(s);
        }
    }

    /// `m` through `update`, its tasks queued.
    fn send(&mut self, a: &mut Komble, core: &Core, m: Message) {
        let t = a.update(core, m);
        self.push(t);
    }

    /// Run until `until(a)` holds (true) or `limit` passes (false).
    fn run(
        &mut self,
        a: &mut Komble,
        core: &Core,
        limit: Duration,
        until: impl Fn(&Komble) -> bool,
    ) -> bool {
        let Runner { rt, streams } = self;
        rt.block_on(async {
            let deadline = tokio::time::Instant::now() + limit;
            loop {
                if until(a) {
                    return true;
                }
                match tokio::time::timeout_at(deadline, streams.next()).await {
                    Ok(Some(Action::Output(m))) => {
                        let t = a.update(core, m);
                        if let Some(s) = iced_runtime::task::into_stream(t) {
                            streams.push(s);
                        }
                    }
                    Ok(Some(_)) => {}
                    // nothing left to run, or out of time
                    Ok(None) | Err(_) => return until(a),
                }
            }
        })
    }
}

const SOON: Duration = Duration::from_secs(10);

fn item_of(a: &Komble, id: &str) -> Box<komble::model::Item> {
    Box::new(
        a.store
            .catalog
            .iter()
            .chain(a.store.eep_apps.iter())
            .find(|i| i.id == id || (i.is_eep() && i.eep == id))
            .cloned()
            .expect("the demo's app"),
    )
}

#[test]
fn an_appimage_from_discover_shows_its_progress_on_the_card_and_the_page_then_installed_lists_it() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let mut r = Runner::new();
    r.send(
        &mut a,
        &core,
        Message::Discover(komble::app::DiscoverMsg::Source(Source::AppImage)),
    );
    let zed = item_of(&a, "zed");
    // the card's Install
    r.send(&mut a, &core, Message::Ops(Op::Install(zed.clone())));
    assert!(r.run(&mut a, &core, SOON, |a| {
        a.store
            .progress
            .get("zed")
            .and_then(|p| p.percent())
            .is_some_and(|p| p >= 50)
    }));
    let pct = a.store.progress["zed"].percent().unwrap();
    assert!(
        test::app(&a, &core).has_text(&format!("Installing… {pct}%")),
        "the card says how far it is"
    );
    // the app's page agrees (one busy state in Store)
    r.send(&mut a, &core, Message::Open(zed.clone()));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Downloading…"));
        assert!(ui.has_text(&format!("{pct}%")));
    }
    // a second press while it runs starts nothing
    r.send(&mut a, &core, Message::Ops(Op::Install(zed.clone())));
    assert!(r.run(&mut a, &core, SOON, |a| a.store.appimages.contains("zed")));
    assert!(a.store.progress.is_empty());
    assert_eq!(a.ops.said, "Installed **Zed**");
    assert_eq!(
        a.ops
            .take_asked()
            .iter()
            .filter(|c| *c == "install zed")
            .count(),
        2,
        "asked twice, run once"
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Installed"), "the page's badge");
        assert!(ui.has_text("Remove"));
    }
    // Installed: it reads its lists when it opens; the back end's answer
    // (eep's card for the AppImage Komble put in Applications) lists it
    r.send(&mut a, &core, Message::CloseDetail);
    r.send(&mut a, &core, Message::Go(Page::Installed));
    assert!(r.run(&mut a, &core, SOON, |a| matches!(
        a.installed.lists.cards,
        installed::Cards::List(_)
    )));
    let mut lists = a.installed.lists.clone();
    if let installed::Cards::List(cards) = &mut lists.cards {
        cards.push(installed::Card {
            id: "zed".into(),
            name: "Zed".into(),
            kind: "gui".into(),
            version: "0.205.4".into(),
            source: "system".into(),
            from: "appimage".into(),
            entry: "komble-zed.desktop".into(),
            present: true,
            ..installed::Card::default()
        });
    }
    lists.appimages.push(installed::AppImage {
        id: "zed".into(),
        name: "Zed".into(),
        version: "0.205.4".into(),
        ..installed::AppImage::default()
    });
    let seq = a.installed.seq;
    r.send(
        &mut a,
        &core,
        Message::Installed(IM::Loaded(seq, Box::new(lists))),
    );
    assert!(
        a.store.appimages.contains("zed"),
        "the store follows the read"
    );
    let tile = a
        .installed
        .tiles(&a)
        .into_iter()
        .find(|t| t.name == "Zed")
        .expect("Installed lists it");
    assert_eq!(
        tile.line, "AppImage",
        "Komble's own AppImage: Komble removes it"
    );
    assert!(test::app(&a, &core).has_text("Zed"));
}

#[test]
fn update_all_runs_every_step_through_ops_then_checks_again() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let mut r = Runner::new();
    updates::demo_into(&mut a, &Demo::default());
    r.send(&mut a, &core, Message::Go(Page::Updates));
    assert!(r.run(&mut a, &core, SOON, |a| a.updates.checked
        && !a.updates.checking));
    let _ = a.ops.take_asked();
    r.send(&mut a, &core, Message::Updates(UM::UpdateAll));
    assert!(a.updates.updating_all);
    assert!(test::app(&a, &core).has_text("Updating…"));
    // one step at a time, each through ops, then a check
    assert!(r.run(&mut a, &core, Duration::from_secs(20), |a| {
        !a.updates.busy_any() && a.updates.queue.is_empty()
    }));
    assert_eq!(
        a.ops.take_asked(),
        [
            "update_appimage obsidian",
            "eep Update firefox,libreoffice",
            "upgrade_system repo=true aur=true",
        ]
    );
    assert_eq!(a.ops.said, "System updated");
    assert!(!a.store.upgrading);
    assert!(a.store.eep_busy.is_empty() && a.store.progress.is_empty());
    assert!(a.updates.checked, "checked again after");
}

#[test]
fn an_aur_package_is_reviewed_then_built_and_installed() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let mut r = Runner::new();
    // Discover's AUR card: never one click, its PKGBUILD first
    let vscode = komble::model::Item::from_package(
        "visual-studio-code-bin",
        "Visual Studio Code (vscode)",
        "aur",
        "1.104.0-1",
        false,
    );
    r.send(&mut a, &core, Message::Ops(Op::Install(Box::new(vscode))));
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.reviewing.as_deref(), Some("visual-studio-code-bin"));
    assert!(r.run(&mut a, &core, SOON, |a| a.aur.can_build()));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("PKGBUILD of visual-studio-code-bin"));
        assert!(ui.has_text("I’ve read it, build and install"));
    }
    r.send(&mut a, &core, Message::Aur(AurMsg::Build));
    assert!(a.aur.building);
    assert!(r.run(&mut a, &core, SOON, |a| !a.aur.building));
    assert!(a.aur.error.is_empty());
    assert_eq!(a.ops.said, "Installed **visual-studio-code-bin**");
    assert!(a.aur.reviewing.is_none(), "the review closes once it is in");
    assert!(
        a.ops
            .take_asked()
            .contains(&"aur_build visual-studio-code-bin skip_pgp=false".to_string())
    );
}

#[test]
fn a_dropped_appimage_opens_the_wizard_and_installs() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let mut r = Runner::new();
    let win = window::Id::unique();
    r.send(
        &mut a,
        &core,
        Message::Drop(DropEvent::Drop {
            window: win,
            position: Point::ORIGIN,
            payload: Payload {
                paths: vec![PathBuf::from(
                    "/home/you/Downloads/Cursor-1.6.27-x86_64.AppImage",
                )],
                text: None,
            },
            action: DropAction::Copy,
        }),
    );
    assert!(r.run(&mut a, &core, SOON, |a| {
        a.wizard.as_ref().is_some_and(|w| w.info.is_some())
    }));
    assert!(test::app(&a, &core).has_text("Cursor"));
    r.send(&mut a, &core, Message::Wizard(WizardMsg::Install));
    assert!(r.run(&mut a, &core, SOON, |a| {
        a.wizard.as_ref().is_some_and(|w| w.step == Step::Done)
    }));
    assert!(
        a.ops
            .take_asked()
            .iter()
            .any(|c| c.starts_with("install_local_appimage /home/you/Downloads/Cursor"))
    );
    r.send(&mut a, &core, Message::Wizard(WizardMsg::Close));
    assert!(a.wizard.is_none());
}

#[test]
fn a_plugin_from_ewe_installs_its_packages_first_then_itself() {
    let _pin = test::dark();
    let (mut a, core) = (app(Demo::default()), core());
    let mut r = Runner::new();
    r.send(&mut a, &core, Message::Go(Page::Plugins));
    assert!(r.run(&mut a, &core, SOON, |a| a.plugins.listing.is_some()));
    let vpn = a
        .plugins
        .listing
        .as_ref()
        .unwrap()
        .entry("ewe.vpn")
        .cloned();
    assert_eq!(vpn.map(|e| e.state), Some(State::Available));
    r.send(
        &mut a,
        &core,
        Message::Plugins(PM::Install("ewe.vpn".into())),
    );
    assert_eq!(
        a.ops.said,
        "Installing networkmanager-l2tp first. You may be asked for your password…"
    );
    assert_eq!(a.plugins.busy, "ewe.vpn", "the row says Working…");
    assert!(r.run(&mut a, &core, SOON, |a| a.plugins.busy.is_empty()));
    assert_eq!(a.ops.said, "Installed **VPN**. The shell is restarting.");
    assert_eq!(a.ops.take_asked(), ["install_plugin ewe.vpn"]);
    // the list is read again (the mock's copy now has it)
    assert!(r.run(&mut a, &core, SOON, |a| {
        a.plugins
            .listing
            .as_ref()
            .and_then(|l| l.entry("ewe.vpn"))
            .is_some_and(|e| e.state == State::Installed)
    }));
}

#[test]
fn a_system_upgrade_that_needs_a_restart_asks_once_and_updates_keeps_the_alert() {
    let _pin = test::dark();
    let demo = Demo {
        restart: "reboot".into(),
        ..Demo::default()
    };
    let (mut a, core) = (app(demo.clone()), core());
    let mut r = Runner::new();
    updates::demo_into(&mut a, &demo);
    a.page = Page::Updates;
    r.send(&mut a, &core, Message::Updates(UM::UpdateSystem));
    assert!(r.run(&mut a, &core, SOON, |a| !a.updates.busy_any()
        && a.updates.queue.is_empty()));
    assert!(matches!(a.ops.dialog, Some(Dialog::Restart)));
    assert_eq!(
        a.store.restart_need.as_ref().map(|r| r.level.as_str()),
        Some("reboot")
    );
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Restart to finish updating?"));
        assert!(ui.has_text("Restart now"));
    }
    // "Later": the dialog goes, Updates keeps its alert
    r.send(&mut a, &core, Message::Ops(Op::RestartLater));
    assert!(a.ops.dialog.is_none());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Restart to finish updating"));
    assert!(!ui.has_text("Restart to finish updating?"));
}

#[test]
fn closing_the_window_mid_install_keeps_the_process_and_a_second_launch_reopens_it() {
    let _pin = test::dark();
    let demo = Demo {
        hold: true,
        ..Demo::default()
    };
    let (mut a, mut core) = (app(demo), core());
    let mut r = Runner::new();
    let calc = item_of(&a, "calculator");
    r.send(&mut a, &core, Message::Ops(Op::Install(calc)));
    // the stand-in holds halfway: a transaction is in flight
    assert!(r.run(&mut a, &core, SOON, |a| {
        a.store.progress.contains_key("eep:calculator")
    }));
    assert!(komble_core::util::working());
    core.windows.clear();
    let _ = ops::window_closed(&mut a, &core);
    assert!(a.ops.windowless && a.ops.lingering, "the process stays");
    // its tick finds work still going: it keeps waiting
    r.send(&mut a, &core, Message::Ops(Op::Linger));
    assert!(a.ops.lingering);
    // a second launch: a window again, on the page it asks for
    let args = Args::parse(vec!["--updates".into()], PathBuf::from("/home/you"));
    let t = a.activate(&core, args);
    r.push(t);
    assert!(!a.ops.windowless && !a.ops.lingering);
    assert!(r.run(&mut a, &core, SOON, |a| a.page == Page::Updates));
    // the install it left behind still shows
    assert_eq!(
        a.store.eep_busy.get("eep:calculator").map(String::as_str),
        Some("install")
    );
    drop(r);
}
