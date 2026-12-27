#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::Stage;
use crate::commands::workspace_tui::prefs_effects_tests::World;
use std::{fs, path::Path};
use vibe_agents::state_api::w9_w10::Hosts;
fn open(root: &Path) -> Result<(Stage, Preferences)> {
    let mut st = Stage::default();
    let prefs = Preferences::open_stage(&mut st, root, false, Some(root), &root.join("state"))?;
    Ok((st, prefs))
}
#[test]
fn migrate_then_edit_and_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = root.join("settings.toml");
    fs::write(
        &path,
        r#"[agents]
hibernation=7
[agents_native]
launch_host='here'
bell=true
wrap=false
separators='@'
history=false
args="-l\nwith spaces"
windows='cmd'
powershell='7'
launch=[['shell',true],['claude',false]]
ssh_hosts=['example.test:22','other.test:2222','ssh://user@other.test:2222','[::1]:2200']
"#,
    )?;
    let (mut st, mut prefs) = open(root)?;
    let original = fs::read_to_string(&path)?;
    let raw: Table = toml::from_str(&original)?;
    assert!(!raw.contains_key("agents_native"));
    let a = &raw["agents"];
    assert!(a.get("hibernation").is_none());
    assert_eq!(a["per_agent_availability"][0].as_str(), Some("claude"));
    assert!(a.get("newMenuOrder").is_none());
    assert_eq!(a["workspaces"]["sleep_minutes"].as_integer(), Some(7));
    let mut store = Hosts::open(&root.join("state"))?;
    assert_eq!(store.names().count(), 4);
    for id in [
        "example.test",
        "other.test:2222",
        "user@other.test:2222",
        "[::1]:2200",
    ] {
        assert!(store.begin(id).is_ok());
    }
    store.edit("remove", "other.test:2222").unwrap();
    open(root)?;
    assert_eq!(fs::read_to_string(&path)?, original);
    assert_eq!(Hosts::open(&root.join("state"))?.names().count(), 3);
    let s = &mut st.settings;
    assert!(s.bell && !s.wrap && !s.history);
    assert_eq!(s.separators, "@");
    assert_eq!(s.shell_arguments(), ["-l", "with spaces"]);
    assert_eq!(
        effects::shell(s, "test", root, true, || false)["provider"],
        "cmd.exe"
    );
    assert_eq!(s.powershell, "pwsh.exe");
    assert!(effects::due(s, 420000));
    s.bell = false;
    s.wrap = true;
    s.history = true;
    s.separators = ";".into();
    s.args.clear();
    s.windows = "powershell.exe".into();
    s.powershell = "powershell.exe".into();
    s.sleep = 0;
    prefs.save(s)?;
    let (fresh, _) = open(root)?;
    let s = &fresh.settings;
    assert!(!s.bell && s.wrap && s.history);
    assert_eq!(s.separators, ";");
    assert_eq!(
        effects::shell(s, "test", root, true, || true)["provider"],
        "powershell.exe"
    );
    assert!(!effects::due(s, u64::MAX));
    assert!(s.shell_arguments().is_empty());
    let raw = vibe_settings::loader::load_layer(&path)?;
    assert!(!raw.contains_key("agents_native"));
    assert_eq!(raw["agents"]["shell_args"], V::Array(vec![]));
    Ok(())
}
#[test]
fn canonical_wins_and_parking_delay_is_editable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(
        root.join("settings.toml"),
        "[agents]\nbell=false\nshell_args=[]\nhibernation=4\nworkspaces.sleep=false\nworkspaces.sleep_minutes=9\n[agents_native]\nbell=true\nargs='-x'\n",
    )?;
    let (mut st, mut prefs) = open(root)?;
    assert!(!st.settings.bell);
    assert!(st.settings.shell_arguments().is_empty());
    assert_eq!(st.settings.sleep_minutes, 9);
    assert!(!effects::due(&st.settings, u64::MAX));
    st.settings.sleep = 8;
    prefs.save(&st.settings)?;
    let (st, _) = open(root)?;
    assert!(!effects::due(&st.settings, 479999));
    assert!(effects::due(&st.settings, 480000));
    Ok(())
}
#[test]
// effect-witness: SET-TERMINAL-PER-WORKSPACE-HISTORY
// effect-witness: SET-TERMINAL-DEFAULT-SHELL-ARGS
fn history_environment_not_scrollback() {
    World::run(|w| {
        let root = &w.0;
        w.set("scrollback", 4321);
        for (name, key) in [
            ("bash", "HISTFILE"),
            ("zsh", "HISTFILE"),
            ("fish", "fish_history"),
        ] {
            w.set("shell", name);
            for on in [true, false] {
                w.set("terminal.per_workspace_history", on);
                for arg in ["-l", "-i"] {
                    w.set("shell_args", format!("['{arg}']"));
                    let st = reopen(&w);
                    let s = &st.settings;
                    let req = effects::shell(s, "test", root, false, || false);
                    assert_eq!(s.history_capacity(), 4321);
                    assert_eq!(req["env"][key].is_string(), on);
                    if on {
                        assert_ne!(
                            req["env"][key],
                            effects::shell(s, "test", &root.join("other"), false, || false)["env"]
                                [key]
                        );
                    }
                    assert_eq!(req["args"], json!([arg]));
                }
            }
        }
    });
}

#[test]
fn legacy_hidden_is_consumed_once_and_canonical_wins() -> Result<()> {
    use std::io::Write;
    for canonical in [false, true] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.toml");
        let mut fixture = std::fs::File::create(&path)?;
        writeln!(
            fixture,
            r#"[agents]
newMenuHidden=["claude"]"#
        )?;
        if canonical {
            writeln!(fixture, "per_agent_availability=[]")?;
        }
        drop(fixture);
        let (stage, _) = open(dir.path())?;
        let saved = std::fs::read(&path)?;
        let raw = vibe_settings::loader::load_layer(&path)?;
        assert!(raw["agents"].get("newMenuHidden").is_none());
        assert_eq!(
            raw["agents"]["per_agent_availability"]
                .as_array()
                .unwrap()
                .is_empty(),
            canonical
        );
        assert_eq!(
            stage
                .settings
                .launch
                .iter()
                .find(|(id, _)| id == "claude")
                .unwrap()
                .1,
            canonical
        );
        open(dir.path())?;
        assert_eq!(saved, std::fs::read(path)?);
    }
    Ok(())
}

fn reopen(w: &World) -> Stage {
    let mut st = Stage::default();
    let global = vibe_core::settings::settings_dir().unwrap();
    Preferences::open_stage(&mut st, &w.0, false, Some(&global), &w.0.join("state")).unwrap();
    st
}
#[test]
// effect-witness: SET-EXPERIMENTAL-IDLE-AGENT-SLEEP
// effect-witness: SET-EXPERIMENTAL-IDLE-AGENT-SLEEP-MINUTES
fn saved_parking_deadline() {
    World::run(|w| {
        for minutes in [2, 8] {
            w.set("workspaces.sleep_minutes", minutes);
            for enabled in [true, false] {
                w.set("workspaces.sleep", enabled);
                let st = reopen(&w);
                let deadline = minutes * 60000;
                assert!(!effects::due(&st.settings, deadline - 1));
                assert_eq!(effects::due(&st.settings, deadline), enabled);
            }
        }
    });
}
#[test]
// effect-witness: SET-SSH-TARGET-CONNECTION-IDENTITY
fn saved_identity_selects_destination() {
    use vibe_agents::remote::{
        Caller,
        ssh::{Client, Mode, Platform, Target},
    };
    World::run(|w| {
        let client = Client {
            platform: Platform::Linux,
            reuse: Some(false),
            state: w.0.join("state"),
            targets: [(
                "test".into(),
                Target {
                    destination: "example.test".into(),
                    unclaimed_hostname: None,
                    port: None,
                    identity_file: None,
                    jump: None,
                },
            )]
            .into(),
        };
        for user in ["one", "two"] {
            w.set(
                "ssh.target_connection_identity",
                format!("{{host='example.test',username='{user}',port=22}}"),
            );
            let plan = client
                .plan(
                    "test",
                    Caller::Person,
                    Mode::Plain { rows: 24, cols: 80 },
                    "test".into(),
                )
                .unwrap();
            assert!(plan.args.contains(&format!("{user}@example.test")));
        }
    });
}
