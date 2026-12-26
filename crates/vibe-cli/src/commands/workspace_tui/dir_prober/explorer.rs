#![deny(unsafe_code)]
use super::phase_b;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
// Run only on a listing worker. A cancelled or failed Git probe never hides files.
pub(super) fn filter(
    root: &Path,
    rows: &mut Vec<(PathBuf, bool)>,
    hide: bool,
    follow: bool,
    live: impl Fn() -> bool,
) -> HashSet<PathBuf> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root).args([
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
        "-z",
        "--",
        ".",
    ]);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    cmd.env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    let data =
        phase_b::bounded(cmd, Duration::from_secs(2), phase_b::CAP, &live).unwrap_or_default();
    let ignored: HashSet<_> = data
        .split(|&b| b == 0)
        .filter_map(|b| std::str::from_utf8(b).ok())
        .map(|s| s.trim_end_matches('/'))
        .filter(|s| !s.is_empty() && !s.contains('/'))
        .map(|s| root.join(s))
        .collect();
    rows.retain_mut(|(p, dir)| {
        if follow && !*dir && live() && p.is_symlink() {
            *dir = p.is_dir();
        }
        !hide || !ignored.contains(p)
    });
    ignored
}

#[cfg(test)]
mod shell_tests {
    use super::*;
    fn list(root: &Path, text: &str) -> Vec<(PathBuf, bool)> {
        let doc: toml::Table = toml::from_str(text).unwrap();
        let prefs = vibe_settings::resolver::resolve(
            vibe_settings::loader::LayeredRaw {
                l1: doc,
                ..Default::default()
            },
            &crate::commands::tree::tui::settings::build_schema(),
            Default::default(),
            Default::default(),
        );
        let (show, follow) =
            crate::commands::workspace_tui::shell::ViewPrefs::read(&prefs).explorer();
        let mut rows = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| (e.path(), e.file_type().unwrap().is_dir()))
            .collect();
        filter(root, &mut rows, !show, follow, || true);
        rows
    }
    #[test]
    // effect-witness: SET-APPEARANCE-SHOW-GIT-IGNORED-FILES
    fn ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
        std::fs::write(root.join(".gitignore"), "*.tmp\n").unwrap();
        std::fs::write(root.join("a.tmp"), "x").unwrap();
        for value in [true, false] {
            assert_eq!(
                list(
                    root,
                    &format!("agents.appearance.show_git_ignored_files={value}")
                )
                .iter()
                .any(|(p, _)| p.ends_with("a.tmp")),
                value
            );
        }
    }
    #[cfg(unix)]
    #[test]
    // effect-witness: SET-APPEARANCE-FOLLOW-SYMLINKED-DIRS
    fn symlink() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("target")).unwrap();
        std::os::unix::fs::symlink("target", root.join("link")).unwrap();
        for value in [true, false] {
            assert_eq!(
                list(
                    root,
                    &format!("agents.appearance.follow_symlinked_dirs={value}")
                )
                .iter()
                .find(|(p, _)| p.ends_with("link"))
                .unwrap()
                .1,
                value
            );
        }
    }
}
