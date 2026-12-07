//! What the Plugins and Settings pages make the desktop's tools do, end to
//! end through komble-core: every call the page issues (`plugins::execute`,
//! the very function its `Task`s run) against a logging stub `ewe-plugin`
//! and `ewe-conf` in a throwaway HOME — never the person's tools, `ewe.conf`
//! or shell. The argv each stub saw is compared with what 0.28's commands
//! passed.
//!
//! One test in this binary: it points HOME at the stubs for the whole
//! process (komble-core finds the tools at `$HOME/.config/quickshell/../../bin`
//! before `/usr/bin`), and asserts that before the first call.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use komble::model::plugins::{Call, Place, execute};
use komble::model::settings;

const STUB: &str = r#"#!/bin/sh
# a stand-in for an ewe CLI: log the argv (one line, | between), answer
log="$HOME/$(basename "$0").log"
printf '%s|' "$@" >> "$log"; echo >> "$log"
case "$1" in
  list) echo '{"plugins": [], "missing": [], "safeMode": false, "available": [
          {"id": "ewe.insomnia", "name": "Insomnia", "installed": false, "enabled": false,
           "requires": {"packages": [], "commands": []}, "missing": {"packages": [], "commands": []}}]}' ;;
  install) echo '{"ok": true, "id": "ewe.insomnia"}' ;;
  get) echo '{"packages": [], "appimages": []}' ;;
  *) echo "done $1" ;;
esac
"#;

fn stub(dir: &Path, name: &str) {
    let p = dir.join(name);
    std::fs::write(&p, STUB).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn log(home: &Path, tool: &str) -> Vec<String> {
    std::fs::read_to_string(home.join(format!("{tool}.log")))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim_end_matches('|').to_string())
        .collect()
}

#[test]
fn every_call_reaches_ewe_plugin_as_0_28_made_it() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    std::fs::create_dir_all(home.join(".config/quickshell")).unwrap();
    std::fs::create_dir_all(home.join("bin")).unwrap();
    stub(&home.join("bin"), "ewe-plugin");
    stub(&home.join("bin"), "ewe-conf");
    // SAFETY: this binary has one test and sets the environment before any
    // thread of its own reads it.
    unsafe {
        std::env::set_var("HOME", home);
    }
    // the tools komble-core will run are the stubs, or nothing runs at all
    let farm = |tool: &str| {
        Path::new(&std::env::var("HOME").unwrap())
            .join(".config/quickshell/../../bin")
            .join(tool)
    };
    assert!(farm("ewe-plugin").exists() && farm("ewe-conf").exists());
    assert!(farm("ewe-plugin").starts_with(home));

    let calls = vec![
        Call::List,
        Call::SetEnabled("ewe.dock".into(), false),
        Call::SetEnabled("ewe.dock".into(), true),
        Call::Set {
            id: "ewe.clipboard".into(),
            key: "images".into(),
            value: "false".into(),
        },
        Call::Set {
            id: "ewe.clipboard".into(),
            key: "max".into(),
            value: "250".into(),
        },
        Call::Set {
            id: "ewe.sysmon".into(),
            key: "bar_shows".into(),
            value: "CPU + memory".into(),
        },
        Call::Place(
            "ewe.sysmon".into(),
            Place {
                pin_level: Some("overlay".into()),
                ..Place::default()
            },
        ),
        Call::Place(
            "ewe.sysmon".into(),
            Place {
                pinned: Some(true),
                ..Place::default()
            },
        ),
        Call::Place(
            "ewe.sysmon".into(),
            Place {
                visible: Some(false),
                ..Place::default()
            },
        ),
        Call::Place(
            "ewe.sysmon".into(),
            Place {
                locked: Some(true),
                ..Place::default()
            },
        ),
        Call::Place(
            "ewe.sysmon".into(),
            Place {
                reset: true,
                ..Place::default()
            },
        ),
        Call::Bar("ewe.sysmon".into(), false),
        Call::Remove("ewe.dock".into()),
        Call::Add("https://github.com/acme/ewe-x.git".into(), true),
        Call::Add("git@github.com:acme/ewe-y.git".into(), false),
        Call::Update("acme.clock".into()),
        Call::Restore,
        // nothing missing: no pacman, only ewe-plugin
        Call::Install("ewe.insomnia".into()),
        Call::Create {
            id: "acme.clock".into(),
            name: "Big clock".into(),
            kinds: vec!["bar-widget".into(), "panel".into()],
            dir: "/tmp/plugins".into(),
        },
    ];
    for c in calls {
        let r = komble_core::rt::block_on(execute(c.clone()));
        assert!(r.is_ok(), "{c:?}: {r:?}");
    }
    assert_eq!(
        log(home, "ewe-plugin"),
        [
            "list|--json",
            "disable|ewe.dock",
            "enable|ewe.dock",
            "set|ewe.clipboard|images|false",
            "set|ewe.clipboard|max|250",
            "set|ewe.sysmon|bar_shows|CPU + memory",
            "place|ewe.sysmon|--pin-level|overlay",
            "place|ewe.sysmon|--pinned|on",
            "place|ewe.sysmon|--visible|off",
            "place|ewe.sysmon|--locked|on",
            "place|ewe.sysmon|--reset",
            "bar|ewe.sysmon|off",
            "remove|ewe.dock|--yes",
            "add|https://github.com/acme/ewe-x.git|--yes|--enable",
            "add|git@github.com:acme/ewe-y.git|--yes",
            "update|acme.clock|--yes",
            "restore|--yes",
            "list|--json",
            "install|ewe.insomnia",
            "create|acme.clock|--name|Big clock|--kinds|bar-widget,panel|--dir|/tmp/plugins/acme.clock",
        ]
    );

    // the page refuses what the CLI would: nothing runs
    let before = log(home, "ewe-plugin").len();
    for bad in [
        Call::Add("/home/a/plugin".into(), true),
        Call::SetEnabled("Bad Id".into(), true),
        Call::Set {
            id: "ewe.clipboard".into(),
            key: "Max-Items".into(),
            value: "1".into(),
        },
    ] {
        assert!(komble_core::rt::block_on(execute(bad)).is_err());
    }
    assert_eq!(log(home, "ewe-plugin").len(), before);

    // Settings › Advanced › Copy manifest reads ewe.conf, never writes it
    let ctx = komble_core::Ctx::quiet(home);
    let dump = komble_core::de::manifest_dump(ctx.clone()).unwrap();
    assert!(dump.is_object());
    assert_eq!(log(home, "ewe-conf"), ["get|apps.installed"]);

    // Save settings writes Komble's own file, nothing of the desktop's
    let mut p = settings::read(&ctx);
    p.github_token = "ghp_test".into();
    settings::write(&ctx, &p).unwrap();
    assert!(
        home.join(".local/share/io.github.komble.arch/settings.json")
            .exists()
    );
    assert_eq!(log(home, "ewe-conf").len(), 1);
}
