//! The ops under `ewe::test`: installs, updates and removals as the 0.28 page
//! ran them — the busy state a card and the app page share, the progress
//! events, the answers, the dialogs, the window's life. No task runs: the back
//! end's answers are sent by hand (`Op::Done`), as the demo's stand-in or
//! komble-core would send them, so nothing is installed anywhere.

use std::sync::Arc;

use ewe::app::App;
use ewe::iced::Size;
use ewe::iced::keyboard::key::Named;
use ewe::test;
use komble::app::{Komble, Message};
use komble::model::demo::Demo;
use komble::model::{Item, Page};
use komble::ops::{self, Done, EepApp, EepVerb, ForYouJob, Op, Stage, Step};
use komble::services::backend::Backend;
use komble::services::events::Event;
use komble::services::launch::Launch;
use serde_json::{Value, json};

fn app() -> Komble {
    Komble::new(Backend::Demo(Arc::new(Demo::default())), Launch::default()).with_demo_data()
}

fn core() -> ewe::app::Core {
    test::core_sized::<Komble>(Size::new(1280.0, 720.0))
}

fn eep(a: &Komble, id: &str) -> Box<Item> {
    Box::new(
        a.store
            .eep_apps
            .iter()
            .find(|i| i.eep == id)
            .cloned()
            .expect("the demo's eep app"),
    )
}

fn send(a: &mut Komble, core: &ewe::app::Core, op: Op) {
    let _ = a.update(core, Message::Ops(op));
}

fn answer(a: &mut Komble, core: &ewe::app::Core, d: Done) {
    send(a, core, Op::Done(Box::new(d)));
}

fn progress(id: &str, phase: &str, done: u64, total: u64) -> Message {
    Message::Event(Event {
        name: "install-progress".into(),
        payload: json!({ "id": id, "phase": phase, "downloaded": done, "total": total }),
    })
}

fn calculator() -> Vec<EepApp> {
    vec![EepApp {
        eep: "calculator".into(),
        name: "Calculator".into(),
    }]
}

#[test]
fn an_eep_install_is_busy_shows_its_progress_and_ends_installed() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let item = eep(&a, "calculator");
    send(&mut a, &core, Op::Install(item.clone()));
    assert_eq!(
        a.store.eep_busy.get("eep:calculator").map(String::as_str),
        Some("install")
    );
    assert!(
        !a.toasts.is_empty(),
        "Installing **Calculator**. You may be asked…"
    );
    // a second press while it runs does nothing
    send(&mut a, &core, Op::Install(item.clone()));
    let _ = a.update(&core, progress("eep:calculator", "downloading", 3, 6));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Installing… 50%"), "the card's progress label");
    }
    let _ = a.update(&core, progress("eep:calculator", "done", 6, 6));
    assert!(!a.store.progress.contains_key("eep:calculator"));
    answer(
        &mut a,
        &core,
        Done::Eep {
            verb: EepVerb::Install,
            apps: calculator(),
            result: Ok(
                json!({ "download": 361_395_480u64, "apps": [{ "id": "calculator", "version": "51.1" }] }),
            ),
            then: None,
        },
    );
    assert!(a.store.eep_busy.is_empty());
    assert_eq!(
        a.store.live(&item).installed_version.as_deref(),
        Some("51.1"),
        "the card says Installed at once; `eep available` confirms it"
    );
}

#[test]
fn a_failed_eep_install_says_eeps_words_and_frees_the_card() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let item = eep(&a, "calculator");
    send(&mut a, &core, Op::Install(item));
    answer(
        &mut a,
        &core,
        Done::Eep {
            verb: EepVerb::Install,
            apps: calculator(),
            result: Err("nix-store --realise of 6 paths failed (exit status: 1)".into()),
            then: None,
        },
    );
    assert!(a.store.eep_busy.is_empty());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("nix-store --realise of 6 paths failed (exit status: 1)"));
}

#[test]
fn a_repository_install_is_busy_until_pacman_answers() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let gimp_help = Item::from_package("gimp-help-en", "GIMP help files", "extra", "", false);
    a.discover.pkg_results = vec![gimp_help.clone()];
    send(&mut a, &core, Op::Install(Box::new(gimp_help.clone())));
    assert!(a.store.busy_pkgs.contains("gimp-help-en"));
    answer(
        &mut a,
        &core,
        Done::Package {
            pkg: "gimp-help-en".into(),
            ok: "Installed **gimp-help-en**".into(),
            remove: false,
            result: Ok(Value::Null),
            then: None,
        },
    );
    assert!(a.store.busy_pkgs.is_empty());
    assert!(
        a.discover.pkg_results[0].installed,
        "AppCard's item.installed = true"
    );
    assert!(a.store.installed(&a.discover.pkg_results[0]));
}

#[test]
fn the_aur_is_never_one_click_it_opens_the_review() {
    let (mut a, core) = (app(), core());
    let aur = Item::from_package("brave-bin", "Web browser", "aur", "1.0-1", false);
    send(&mut a, &core, Op::Install(Box::new(aur)));
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.reviewing.as_deref(), Some("brave-bin"));
    assert!(a.store.busy_pkgs.is_empty());
}

#[test]
fn remove_on_the_apps_page_takes_two_presses() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let firefox = eep(&a, "firefox");
    let _ = a.update(&core, Message::Open(firefox.clone()));
    send(&mut a, &core, Op::Remove(firefox.clone()));
    assert!(a.detail.as_ref().unwrap().confirming);
    assert!(a.store.eep_busy.is_empty(), "the first press only arms it");
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Remove Firefox"));
    }
    // the arming runs out
    let _ = a.update(&core, Message::Disarm);
    assert!(!a.detail.as_ref().unwrap().confirming);
    send(&mut a, &core, Op::Remove(firefox.clone()));
    send(&mut a, &core, Op::Remove(firefox));
    assert_eq!(
        a.store.eep_busy.get("eep:firefox").map(String::as_str),
        Some("remove")
    );
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Removing…"));
}

#[test]
fn an_eep_update_on_the_apps_page_shows_its_percent() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let firefox = eep(&a, "firefox");
    let _ = a.update(&core, Message::Open(firefox.clone()));
    send(&mut a, &core, Op::Update(firefox));
    let _ = a.update(&core, progress("eep:firefox", "downloading", 3, 6));
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Updating… 50%"));
}

#[test]
fn for_you_installs_the_missing_repository_apps_in_one_go() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let _ = a.update(&core, Message::Go(Page::ForYou));
    send(&mut a, &core, Op::InstallMissing);
    assert_eq!(a.foryou.busy, "*");
    let job = ForYouJob::Missing {
        names: vec!["inkscape".into(), "obs-studio".into()],
        aur_left: 1,
    };
    // nothing waits: the install comes next
    answer(
        &mut a,
        &core,
        Done::ForYou {
            job: job.clone(),
            step: Step::Pending,
            result: Ok(json!(0)),
            then: None,
        },
    );
    assert_eq!(
        a.foryou.install_note,
        "Installing 2 apps from the repositories in one go. You may be asked for your password…"
    );
    assert!(a.ops.current, "once a session");
    answer(
        &mut a,
        &core,
        Done::ForYou {
            job,
            step: Step::Installed,
            result: Ok(Value::Null),
            then: None,
        },
    );
    assert!(a.foryou.busy.is_empty() && a.foryou.install_note.is_empty());
    let missing: Vec<_> = a.foryou.missing().iter().map(|m| m.name.clone()).collect();
    assert_eq!(missing, ["spotify", "LosslessCut"]);
}

#[test]
fn for_you_brings_the_system_up_to_date_first() {
    let (mut a, core) = (app(), core());
    let _ = a.update(&core, Message::Go(Page::ForYou));
    send(&mut a, &core, Op::InstallManifest("inkscape".into()));
    assert_eq!(a.foryou.busy, "inkscape");
    answer(
        &mut a,
        &core,
        Done::ForYou {
            job: ForYouJob::Manifest {
                name: "inkscape".into(),
            },
            step: Step::Pending,
            result: Ok(json!(3)),
            then: None,
        },
    );
    assert_eq!(
        a.foryou.install_note,
        "Updating the system first (3 updates pending), so pacman can fetch the apps. You may be asked for your password…"
    );
    assert!(!a.ops.current);
}

#[test]
fn a_failed_for_you_install_keeps_its_reason_on_the_page() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let _ = a.update(&core, Message::Go(Page::ForYou));
    send(&mut a, &core, Op::InstallManifest("inkscape".into()));
    answer(
        &mut a,
        &core,
        Done::ForYou {
            job: ForYouJob::Manifest {
                name: "inkscape".into(),
            },
            step: Step::Installed,
            result: Err("error: target not found: inkscape".into()),
            then: None,
        },
    );
    assert_eq!(
        a.foryou.install_error,
        "inkscape: error: target not found: inkscape"
    );
    assert!(a.foryou.busy.is_empty());
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Couldn’t install"));
}

#[test]
fn an_aur_pick_queues_the_other_aur_picks_behind_its_review() {
    let (mut a, core) = (app(), core());
    a.store.picks = vec![
        komble::services::backend::Pick {
            pkg: "spotify".into(),
            source: "aur".into(),
        },
        komble::services::backend::Pick {
            pkg: "stremio-linux-shell".into(),
            source: "aur".into(),
        },
        komble::services::backend::Pick {
            pkg: "vlc".into(),
            source: "repo".into(),
        },
    ];
    send(
        &mut a,
        &core,
        Op::InstallPick("spotify".into(), "aur".into()),
    );
    assert_eq!(a.page, Page::Aur);
    assert_eq!(a.aur.reviewing.as_deref(), Some("spotify"));
    assert_eq!(a.aur.queue, ["stremio-linux-shell"]);
}

fn conflicts() -> Value {
    json!({ "ok": false, "error": "unresolvable package conflicts detected", "conflicts": [
        { "remove": "jack2", "keep": "pipewire-jack", "reason": "in conflict" },
        { "remove": "iptables", "keep": "iptables-nft", "reason": "replaced" }
    ] })
}

#[test]
fn pacmans_question_is_a_dialog_and_yes_updates_with_the_removals() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    send(
        &mut a,
        &core,
        Op::UpgradeSystem {
            repo: true,
            aur: false,
        },
    );
    assert!(a.store.upgrading);
    answer(
        &mut a,
        &core,
        Done::Upgrade {
            stage: Stage::Repo,
            aur: false,
            result: Ok(conflicts()),
            then: None,
        },
    );
    assert!(matches!(a.ops.dialog, Some(ops::Dialog::Conflict { .. })));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Remove 2 packages to finish the update?"));
        assert!(ui.has_text("is replaced by"));
        assert!(ui.has_text("Cancel the update"));
        assert!(ui.has_text("Remove 2 packages and update"));
    }
    send(&mut a, &core, Op::Conflict(true));
    assert!(a.ops.dialog.is_none());
    assert!(a.store.upgrading, "the rerun with --ask 4 runs");
    answer(
        &mut a,
        &core,
        Done::Upgrade {
            stage: Stage::Repo,
            aur: false,
            result: Ok(json!({ "ok": true, "restart": {
                "level": "reboot", "reasons": ["linux 7.2.6 is installed; 7.2.5 is running"], "packages": ["linux"] } })),
            then: None,
        },
    );
    assert!(!a.store.upgrading);
    assert!(matches!(a.ops.dialog, Some(ops::Dialog::Restart)));
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Restart to finish updating?"));
    assert!(ui.has_text("Restart now"));
}

#[test]
fn esc_cancels_the_conflict_and_nothing_changes() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    send(
        &mut a,
        &core,
        Op::UpgradeSystem {
            repo: true,
            aur: true,
        },
    );
    answer(
        &mut a,
        &core,
        Done::Upgrade {
            stage: Stage::Repo,
            aur: true,
            result: Ok(conflicts()),
            then: None,
        },
    );
    let msgs = {
        let mut ui = test::app(&a, &core);
        ui.press(Named::Escape);
        ui.messages()
    };
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Ops(Op::Conflict(false)))),
        "Esc is the secondary action: {msgs:?}"
    );
    send(&mut a, &core, Op::Conflict(false));
    assert!(a.ops.dialog.is_none() && !a.store.upgrading);
    let mut ui = test::app(&a, &core);
    assert!(ui.has_text("Update canceled. Nothing was changed."));
}

#[test]
fn the_restart_dialog_shows_once_and_later_keeps_the_alert() {
    let _pin = test::light();
    let (mut a, core) = (app(), core());
    let need =
        json!({ "level": "komble", "reasons": ["komble is this app"], "packages": ["komble"] });
    answer(&mut a, &core, Done::RestartState(Ok(need.clone())));
    {
        let mut ui = test::app(&a, &core);
        assert!(ui.has_text("Relaunch Komble to finish updating?"));
        assert!(ui.has_text("Relaunch Komble"));
        assert!(ui.has_text("komble is this app"));
        ui.press(Named::Escape);
        let msgs = ui.messages();
        assert!(
            msgs.iter()
                .any(|m| matches!(m, Message::Ops(Op::RestartLater))),
            "Esc is Later: {msgs:?}"
        );
    }
    send(&mut a, &core, Op::RestartLater);
    assert!(a.ops.dialog.is_none());
    assert!(a.store.restart_need.is_some(), "Updates keeps its alert");
    // Updates opening again does not bring the dialog back
    answer(&mut a, &core, Done::RestartState(Ok(need)));
    assert!(a.ops.dialog.is_none());
    // the shell's restart: the alert goes
    a.store.restart_need.as_mut().unwrap().level = "shell".into();
    answer(
        &mut a,
        &core,
        Done::Restarted {
            kind: "shell".into(),
            dialog: false,
            result: Ok(Value::Bool(false)),
        },
    );
    assert!(a.store.restart_need.is_none());
}

#[test]
fn a_need_is_fixed_once_at_a_time() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    let fix = |need: &str| Op::FixNeed {
        need: need.into(),
        app: "Stremio Enhanced".into(),
        key: "stremio-enhanced".into(),
    };
    send(&mut a, &core, fix("stremio-server"));
    assert_eq!(a.store.fixing.as_deref(), Some("stremio-server"));
    send(&mut a, &core, fix("another"));
    assert_eq!(a.store.fixing.as_deref(), Some("stremio-server"));
    answer(
        &mut a,
        &core,
        Done::Fixed {
            app: "Stremio Enhanced".into(),
            key: "stremio-enhanced".into(),
            result: Ok(Value::Null),
            then: None,
        },
    );
    assert!(a.store.fixing.is_none());
}

#[test]
fn the_back_ends_events_fill_the_store() {
    let (mut a, core) = (app(), core());
    let _ = a.update(&core, progress("zed", "downloading", 42, 100));
    assert_eq!(a.store.progress["zed"].percent(), Some(42));
    let _ = a.update(&core, progress("zed", "integrating", 0, 0));
    assert!(a.store.progress["zed"].integrating);
    let _ = a.update(&core, progress("zed", "done", 0, 0));
    assert!(a.store.progress.is_empty());
    let _ = a.update(
        &core,
        Message::Event(Event {
            name: "install-progress".into(),
            payload: json!({ "id": "brave-bin", "stage": "build" }),
        }),
    );
    assert_eq!(a.store.progress["brave-bin"].stage, "build");
    // the AUR page keeps the open review's build log, Updates update.sh's lines
    let _ = a.update(
        &core,
        Message::Event(Event {
            name: "ewe-update".into(),
            payload: json!({ "event": "phase", "name": "payload", "status": "ok", "message": "deployed" }),
        }),
    );
    assert_eq!(a.updates.ewe_log, ["payload: ok — deployed"]);
}

#[test]
fn closing_the_window_quits_unless_a_transaction_runs() {
    let (mut a, mut core) = (app(), core());
    core.windows.clear();
    let _ = ops::window_closed(&mut a, &core);
    assert!(
        a.ops.windowless && !a.ops.lingering,
        "nothing runs: it quits"
    );
    {
        let _work = komble_core::util::Working::begin();
        let _ = ops::window_closed(&mut a, &core);
        assert!(a.ops.lingering, "a transaction runs: the process stays");
    }
    // a second launch: a window again, fresh
    a.page = Page::Updates;
    let _ = ops::reopen(&mut a, &core);
    assert!(!a.ops.windowless && !a.ops.lingering);
    assert_eq!(a.page, Page::Discover);
}

#[test]
fn every_scene_of_the_ops_has_its_stand_in() {
    for (scene, hold, fail) in [
        ("ops-installing", true, ""),
        ("ops-failed", false, "install"),
        ("ops-foryou-failed", false, "package"),
        ("ops-installed", false, ""),
    ] {
        let d = komble::app::demo_for(scene);
        assert_eq!((d.hold, d.fail.as_str()), (hold, fail), "{scene}");
    }
    assert!(komble::app::demo_for("conflict").conflict);
    assert_eq!(komble::app::demo_for("restart").restart, "reboot");
}

#[test]
fn a_restart_need_while_pacmans_question_waits_for_its_answer() {
    let _pin = test::dark();
    let (mut a, core) = (app(), core());
    send(
        &mut a,
        &core,
        Op::UpgradeSystem {
            repo: true,
            aur: false,
        },
    );
    answer(
        &mut a,
        &core,
        Done::Upgrade {
            stage: Stage::Repo,
            aur: false,
            result: Ok(conflicts()),
            then: None,
        },
    );
    assert!(matches!(a.ops.dialog, Some(ops::Dialog::Conflict { .. })));
    // a second launch's `--updates` opens Updates, which asks restart_state
    answer(
        &mut a,
        &core,
        Done::RestartState(Ok(
            json!({ "level": "reboot", "reasons": ["linux"], "packages": ["linux"] }),
        )),
    );
    assert!(
        matches!(a.ops.dialog, Some(ops::Dialog::Conflict { .. })),
        "the question keeps its dialog (and the upgrade its end)"
    );
    assert_eq!(
        a.store.restart_need.as_ref().map(|r| r.level.as_str()),
        Some("reboot")
    );
    send(&mut a, &core, Op::Conflict(false));
    assert!(!a.store.upgrading, "the upgrade ended");
    assert!(
        matches!(a.ops.dialog, Some(ops::Dialog::Restart)),
        "then the restart dialog"
    );
}

#[test]
fn a_transaction_before_settings_is_read_reads_settings_json_itself() {
    let (mut a, core) = (app(), core());
    assert!(!a.prefs.loaded);
    assert!(a.knobs().from_file, "the defaults are not the person's");
    let p = komble::model::settings::Prefs {
        github_token: "ghp_x".into(),
        appimage_dir: "/data/AppImages".into(),
        ..Default::default()
    };
    let _ = a.update(&core, Message::Prefs(komble::model::settings::Msg::Read(p)));
    let k = a.knobs();
    assert!(!k.from_file);
    assert_eq!(k.token.as_deref(), Some("ghp_x"));
    assert_eq!(k.dir.as_deref(), Some("/data/AppImages"));
}

#[test]
fn a_relaunch_waits_for_the_old_processs_bus_name() {
    assert_eq!(ops::bus_name("komble-next"), "org.ewe.komble_next");
    assert_eq!(ops::bus_name("komble"), "org.ewe.komble");
    let c = ops::relaunch_command("/usr/bin/komble".into());
    assert_eq!(
        c.get_args().collect::<Vec<_>>(),
        [std::ffi::OsStr::new("--updates")]
    );
    assert!(
        c.get_envs()
            .any(|(k, v)| k == ops::RELAUNCHED && v == Some(std::ffi::OsStr::new("1")))
    );
    let pause = std::time::Duration::from_millis(1);
    // owned twice, then gone: free on the third look
    let mut answers = vec![Some(false), Some(true), Some(true)];
    let mut asked = 0;
    assert!(ops::wait_free(
        || {
            asked += 1;
            answers.pop().unwrap_or(None)
        },
        10,
        pause
    ));
    assert_eq!(asked, 3);
    // no bus: nothing to wait for
    assert!(ops::wait_free(|| None, 10, pause));
    // never released: it gives up (and the app runs anyway)
    assert!(!ops::wait_free(|| Some(true), 3, pause));
}

#[test]
fn for_you_and_discover_never_install_one_appimage_twice() {
    let (mut a, core) = (
        Komble::new(
            Backend::Demo(Arc::new(Demo {
                picks: true,
                ..Demo::default()
            })),
            Launch::default(),
        )
        .with_demo_data(),
        core(),
    );
    let rows = komble::model::foryou::pick_rows(&a.store.picks);
    let lm = rows
        .iter()
        .find(|r| r.source == "appimage")
        .and_then(|r| r.item.clone())
        .expect("the demo's AppImage pick");
    // Discover's card first: asked for, its release still resolving
    send(&mut a, &core, Op::Install(Box::new(lm.clone())));
    assert!(a.appimage_busy(&lm.id));
    assert_eq!(a.ops.inflight, 1);
    // then For you's pick of the same app: nothing starts, the row is free
    send(
        &mut a,
        &core,
        Op::InstallPick("lmstudio".into(), "appimage".into()),
    );
    assert_eq!(a.ops.inflight, 1, "one download");
    assert!(a.foryou.busy.is_empty());
}
