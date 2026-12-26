#![deny(unsafe_code)]
use std::{
    path::Path,
    process::{Command, Stdio},
};
use vibe_settings::resolver::ResolvedPrefs;
pub(super) struct Launcher {
    pub label: String,
    exe: String,
    args: Vec<String>,
}
impl Launcher {
    pub fn command(&self, path: &Path) -> Option<Command> {
        if !path.is_absolute() {
            return None;
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(&self.args)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(cmd)
    }
}
pub(super) fn local(prefs: &ResolvedPrefs) -> Vec<Launcher> {
    let present = |name: &str| std::env::var_os(name).is_some();
    if present("SSH_CONNECTION")
        || present("SSH_CLIENT")
        || present("SSH_TTY")
        || cfg!(target_os = "linux") && !present("WAYLAND_DISPLAY") && !present("DISPLAY")
    {
        return vec![];
    }
    entries(prefs)
}
fn entries(prefs: &ResolvedPrefs) -> Vec<Launcher> {
    // Only machine-owned L1 may supply executable commands. Do not trust project overrides.
    let Some(value) = prefs
        .inspect("agents.general.open_in_apps")
        .and_then(|v| v.l1)
    else {
        return vec![Launcher {
            label: "VS Code".into(),
            exe: "code".into(),
            args: vec![],
        }];
    };
    let Some(rows) = value.as_array().filter(|a| a.len() <= 8) else {
        return vec![];
    };
    rows.iter()
        .filter_map(|row| {
            let text = |key: &str| {
                row.get(key)?
                    .as_str()
                    .filter(|s| !s.trim().is_empty() && !s.contains(char::is_control))
            };
            let args = match row.get("args") {
                None => vec![],
                Some(a) => a
                    .as_array()?
                    .iter()
                    .map(|v| v.as_str().map(String::from))
                    .collect::<Option<Vec<_>>>()?,
            };
            Some(Launcher {
                label: text("label")?.into(),
                exe: text("command")?.into(),
                args,
            })
        })
        .collect()
}
#[test]
// effect-witness: SET-GENERAL-OPEN-IN-APPS
fn shell_launch() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file with spaces");
    for name in ["code", "editor"] {
        let text = format!(
            "agents.general.open_in_apps=[{{label='Editor',command='{name}',args=['--wait']}}]"
        );
        let raw = vibe_settings::loader::LayeredRaw {
            l1: toml::from_str(&text).unwrap(),
            ..Default::default()
        };
        let prefs = vibe_settings::resolver::resolve(
            raw,
            &crate::commands::tree::tui::settings::build_schema(),
            Default::default(),
            Default::default(),
        );
        let cmd = entries(&prefs)[0].command(&file).unwrap();
        assert_eq!(cmd.get_program(), name);
        assert_eq!(cmd.get_args().last(), Some(file.as_os_str()));
    }
}
