//! The `--shot=` scenes of the AUR page, the install wizard and the drop
//! zone: each sets the state the extra reference shots of 0.28 clicked or
//! patched into the dev mock (docs/KOMBLE-LIBEWE.md, "aur + wizard + drops").
//! A scene that only needs answers runs the real messages; a state the demo
//! never reaches by itself (a search that never answers, a build that fails)
//! is set on the model directly.

use std::time::Duration;

use ewe::iced::Task;
use ewe::iced::widget::Id;
use komble_core::pacman::AurMeta;

use crate::app::{Komble, Message};
use crate::model::wizard::Wizard;
use crate::services::aur::{DEMO_APPIMAGE, DEMO_PKGBUILD, demo_file_info, demo_hits};
use crate::view::aur::{self, AurMsg};
use crate::view::wizard;

/// The hit every review scene opens.
const VSCODE: &str = "visual-studio-code-bin";

/// A failed build's log (what makepkg says when a source cannot be fetched).
pub const FAILED_LOG: &str = "==> Making package: visual-studio-code-bin 1.104.0-1 (Sat Dec  6 12:00:00 2026)\n==> Checking runtime dependencies...\n==> Checking buildtime dependencies...\n==> Retrieving sources...\n  -> Downloading code_x64_1.104.0.tar.gz...\ncurl: (6) Could not resolve host: update.code.visualstudio.com\n==> ERROR: Failure while downloading code_x64_1.104.0.tar.gz\n    Aborting...\n";

/// The scene's state, or `None` when `base` is not one of these scenes.
pub fn scene(app: &mut Komble, base: &str) -> Option<Task<Message>> {
    let t = match base {
        "aur" => Task::none(),
        "aur-search" => aur::update(app, AurMsg::Query("code".into())),
        "aur-searching" => {
            // a search that never answers
            let seq = app.aur.typed("code".into());
            app.aur.search_now(seq);
            Task::none()
        }
        "aur-review" => typed_then(app, Task::done(Message::Aur(AurMsg::Review(VSCODE.into())))),
        "aur-review-end" => typed_then(
            app,
            Task::done(Message::Aur(AurMsg::Review(VSCODE.into()))).chain(to_end()),
        ),
        "aur-fetching" => {
            hits(app);
            app.aur.review(VSCODE);
            Task::none()
        }
        "aur-review-nokeys" => {
            read(app, Some(AurMeta::default()));
            Task::none()
        }
        "aur-building" | "aur-building-end" => {
            read(app, None);
            app.aur.start_build();
            app.aur.progress(VSCODE, "build");
            if base.ends_with("-end") {
                to_end()
            } else {
                Task::none()
            }
        }
        "aur-error" | "aur-error-end" => {
            read(app, None);
            app.aur.start_build();
            app.aur.build_log(VSCODE, FAILED_LOG);
            let t = aur::update(
                app,
                AurMsg::Built(VSCODE.into(), Err(format!("makepkg failed:\n{FAILED_LOG}"))),
            );
            if base.ends_with("-end") {
                t.chain(to_end())
            } else {
                t
            }
        }
        "aur-queue" => aur::review(
            app,
            VSCODE.into(),
            Some(
                [
                    "stremio-linux-shell",
                    "spotify",
                    "obs-studio-git",
                    "paru-bin",
                    "yay-bin",
                ]
                .map(String::from)
                .to_vec(),
            ),
        ),
        "aur-local" => aur::take_package(
            app,
            "/home/you/Downloads/paru-bin-2.1.1-1-x86_64.pkg.tar.zst".into(),
        ),
        "wizard" => wizard::open_wizard(app, DEMO_APPIMAGE.into()),
        "wizard-eep" | "wizard-noname" | "wizard-installing" | "wizard-done" | "wizard-error" => {
            let mut w = Wizard::new(DEMO_APPIMAGE.into());
            let mut info = demo_file_info(DEMO_APPIMAGE);
            info.eep = base == "wizard-eep";
            w.read(info);
            match base {
                "wizard-noname" => w.name.clear(),
                "wizard-installing" => {
                    w.start();
                }
                "wizard-done" => {
                    w.start();
                    w.finished(Ok(()));
                }
                "wizard-error" => {
                    w.start();
                    w.finished(Err(
                        "copying to /home/you/Applications: No space left on device (os error 28)"
                            .into(),
                    ));
                }
                _ => {}
            }
            app.wizard = Some(w);
            Task::none()
        }
        "drop" => {
            app.drag_hover = true;
            Task::none()
        }
        "drop-other" => {
            app.toasts.push(aur::info(crate::services::drop::OTHER));
            Task::none()
        }
        _ => return None,
    };
    Some(t)
}

/// "code" typed (the search answers after its pause), then `then`.
fn typed_then(app: &mut Komble, then: Task<Message>) -> Task<Message> {
    let search = aur::update(app, AurMsg::Query("code".into()));
    search.chain(then)
}

/// The search's hits for "code", as if it had answered.
fn hits(app: &mut Komble) {
    let seq = app.aur.typed("code".into());
    app.aur.search_now(seq);
    app.aur.found(seq, Ok(demo_hits()));
}

/// The hits, and the review of the second one read.
fn read(app: &mut Komble, meta: Option<AurMeta>) {
    hits(app);
    app.aur.review(VSCODE);
    app.aur.pkgbuild_read(VSCODE, Ok(DEMO_PKGBUILD.into()));
    let meta = meta.or_else(|| {
        Some(AurMeta {
            validpgpkeys: vec![crate::services::aur::DEMO_KEY.into()],
            ..AurMeta::default()
        })
    });
    app.aur.meta_read(VSCODE, meta);
}

/// The page scrolled to its end once the scene is drawn. A widget operation
/// neither relayouts nor redraws: a message after it (one that changes
/// nothing) makes the runtime draw the scrolled page.
fn to_end() -> Task<Message> {
    Task::future(async {
        tokio::time::sleep(Duration::from_millis(300)).await; // ewe-lint: allow
    })
    .discard()
    .chain(ewe::iced::widget::operation::snap_to_end(Id::new(
        aur::PAGE,
    )))
    .chain(Task::done(Message::Painted))
}
