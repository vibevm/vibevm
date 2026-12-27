#![deny(unsafe_code)]
use std::{
    path::Path,
    process::{Command, Stdio},
};
use vibe_settings::resolver::ResolvedPrefs;
pub(super) struct Launcher {
    pub label: String,
    exe: std::path::PathBuf,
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
fn resolve(command: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(command);
    let executable = |p: &Path| {
        let Ok(m) = p.metadata() else { return false };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if m.permissions().mode() & 0o111 == 0 {
                return false;
            }
        }
        #[cfg(windows)]
        if !p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
            return false;
        }
        m.is_file()
    };
    if path.is_absolute() {
        return executable(path).then(|| path.to_owned());
    }
    if path.file_name()? != path.as_os_str() {
        return None;
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .map(|d| {
            let p = d.join(path);
            #[cfg(windows)]
            if p.extension().is_none() {
                return p.with_extension("exe");
            }
            p
        })
        .find(|p| executable(p))
}
fn entries(prefs: &ResolvedPrefs) -> Vec<Launcher> {
    // Only machine-owned L1 may supply executable commands. Do not trust project overrides.
    let Some(value) = prefs
        .inspect("agents.general.open_in_apps")
        .and_then(|v| v.l1)
    else {
        return [
            ("VS Code", "code"),
            ("Cursor", "cursor"),
            ("Zed", "zed"),
            ("Sublime Text", "subl"),
            ("IntelliJ IDEA", "idea"),
            (
                "Files",
                if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(windows) {
                    "explorer"
                } else {
                    "xdg-open"
                },
            ),
        ]
        .into_iter()
        .filter_map(|(label, command)| {
            Some(Launcher {
                label: label.into(),
                exe: resolve(command)?,
                args: vec![],
            })
        })
        .collect();
    };
    let Some(rows) = value.as_array() else {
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
                exe: resolve(text("command").or_else(|| text("path"))?)?,
                args,
            })
        })
        .take(8)
        .collect()
}
#[test]
// effect-witness: SET-GENERAL-OPEN-IN-APPS
fn shell_launch() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file with spaces");
    for count in [1, 9] {
        let exe = std::env::current_exe().unwrap();
        let name = exe.display();
        let text = format!(
            "agents.general.open_in_apps=[{{label='Editor',command='{name}',args=['--wait']}}]"
        );
        let row = text.split_once("=[").unwrap().1.trim_end_matches("]");
        let text = format!(
            "agents.general.open_in_apps=[{}]",
            vec![row; count].join(",")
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
        assert_eq!(entries(&prefs).len(), count.min(8));
        let cmd = entries(&prefs)[0].command(&file).unwrap();
        assert_eq!(cmd.get_program(), exe.as_os_str());
        assert_eq!(cmd.get_args().last(), Some(file.as_os_str()));
    }
}

#[cfg(test)]
mod prefs_effects_tests;
