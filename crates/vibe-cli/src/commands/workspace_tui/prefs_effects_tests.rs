#![deny(unsafe_code)]
use super::*;
use crate::{
    cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
    commands::prefs,
    output,
};
use std::{fs, process::Command};
use vibe_settings::{loader::LayeredRaw, resolver::ResolvedPrefs};

// Cargo may keep the test executable and the final binaries in different trees.
fn mux_binary() -> PathBuf {
    let build = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "--locked",
            "--offline",
            "-p",
            "vibemux",
            "--bin",
            "vibemux",
            "--message-format=json-render-diagnostics",
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    String::from_utf8_lossy(&build.stdout)
        .lines()
        .find_map(|line| {
            let msg = serde_json::from_str::<serde_json::Value>(line).ok()?;
            if msg["reason"] == "compiler-artifact" && msg["target"]["name"] == "vibemux" {
                msg["executable"].as_str().map(PathBuf::from)
            } else {
                None
            }
        })
        .expect("Cargo reported no vibemux executable")
}

pub(super) struct World(pub PathBuf);
impl World {
    // The test process owns its environment. Re-enter exactly this libtest case
    // in a child rather than changing HOME underneath concurrent tests.
    pub fn run(test: impl FnOnce(Self)) {
        Self::run_inner(false, test);
    }
    pub fn run_with_mux(test: impl FnOnce(Self, PathBuf)) {
        Self::run_inner(true, |world| {
            test(
                world,
                std::env::var_os("VIBE_PREFS_WITNESS_MUX").unwrap().into(),
            );
        });
    }
    fn run_inner(mux: bool, test: impl FnOnce(Self)) {
        let thread = std::thread::current();
        let name = thread.name().unwrap();
        const CHILD: &str = "VIBE_PREFS_WITNESS_CHILD";
        if std::env::var(CHILD).as_deref() == Ok(name) {
            test(Self(std::env::current_dir().unwrap()));
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let project = home.join("project");
        fs::create_dir(&project).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap());
        if mux {
            child.env("VIBE_PREFS_WITNESS_MUX", mux_binary());
        }
        let out = child
            .args(["--exact", name, "--nocapture"])
            .current_dir(project)
            .env(CHILD, name)
            // Avoid collapsing distinct syntax colors on headless terminals.
            .env("VIBE_UI_TIER", "T3")
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("VIBE_SETTINGS", home.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
    }
    pub fn set(&self, key: &str, value: impl ToString) {
        let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
        let args = PrefsSetArgs {
            key: format!("agents.{key}"),
            value: value.to_string(),
            layer: None,
            path: self.0.clone(),
        };
        prefs::run(
            &ctx,
            PrefsArgs {
                command: Some(PrefsSubcommand::Set(args)),
            },
            true,
        )
        .unwrap();
    }
    pub fn raw(&self) -> LayeredRaw {
        prefs::load(&self.0).unwrap().raw
    }
    pub fn resolved(&self) -> ResolvedPrefs {
        let loaded = prefs::load(&self.0).unwrap();
        vibe_settings::resolver::resolve(
            loaded.raw,
            &loaded.schema,
            Default::default(),
            Default::default(),
        )
    }
    pub fn git(&self, args: &[&str]) {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&self.0)
                .status()
                .unwrap()
                .success()
        );
    }
}

fn theme(mode: &str, key: &str, values: [&str; 2], editor: bool) {
    use crate::commands::tree::tui::theme::SyntaxToken;
    World::run(|w| {
        w.set("theme", mode);
        let styles = values.map(|value| {
            w.set(key, value);
            let theme = TreeSettings::new().theme(&w.resolved());
            if editor {
                theme.syntax_style(SyntaxToken::Keyword)
            } else {
                theme.base()
            }
        });
        assert_ne!(styles[0], styles[1]);
    });
}
// witness: SET-APPEARANCE-DARK-THEME
#[test]
fn dark() {
    theme(
        "dark",
        "appearance.dark_theme",
        ["rose-pine", "midnight"],
        false,
    )
}
// witness: SET-APPEARANCE-LIGHT-THEME
#[test]
fn light() {
    theme(
        "light",
        "appearance.light_theme",
        ["catppuccin-latte", "misanthropic-light"],
        false,
    )
}
// witness: SET-APPEARANCE-DARK-EDITOR-THEME
#[test]
fn dark_editor() {
    theme(
        "dark",
        "appearance.dark_editor_theme",
        ["rose-pine", "super-vibrant"],
        true,
    )
}
// witness: SET-APPEARANCE-LIGHT-EDITOR-THEME
#[test]
fn light_editor() {
    theme(
        "light",
        "appearance.light_editor_theme",
        ["catppuccin-latte", "super-vibrant"],
        true,
    )
}

fn listing(w: &World) -> Vec<(PathBuf, bool)> {
    use dir_prober::{AsyncDirProber, Listing, ProbeOwner, Update};
    let (show, follow) = shell::ViewPrefs::read(&w.resolved()).explorer();
    let mut p = AsyncDirProber::default();
    assert!(p.submit(
        ProbeOwner::FilesLeft,
        1,
        Listing::Explorer(w.0.clone(), !show, follow)
    ));
    let start = std::time::Instant::now();
    let mut cache = Default::default();
    loop {
        let mut files = None;
        p.drain(&mut cache, |_, msg| match msg {
            Update::Files(rows, _) => files = Some(rows),
            Update::Error(e) => panic!("{e}"),
            _ => {}
        });
        if let Some(rows) = files {
            return rows;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}
// witness: SET-APPEARANCE-SHOW-GIT-IGNORED-FILES
#[test]
fn ignored() {
    World::run(|w| {
        w.git(&["init", "-q"]);
        fs::write(w.0.join(".gitignore"), "*.tmp\n").unwrap();
        fs::write(w.0.join("a.tmp"), "x").unwrap();
        for show in [false, true] {
            w.set("appearance.show_git_ignored_files", show);
            assert_eq!(listing(&w).iter().any(|(p, _)| p.ends_with("a.tmp")), show);
        }
    })
}
// witness: SET-APPEARANCE-FOLLOW-SYMLINKED-DIRS
#[test]
fn s9b_witnesses_symlink() {
    World::run(|w| {
        fs::create_dir(w.0.join("target")).unwrap();
        #[cfg(target_family = "unix")]
        std::os::unix::fs::symlink("target", w.0.join("link")).unwrap();
        #[cfg(windows)]
        if let Err(e) = std::os::windows::fs::symlink_dir(w.0.join("target"), w.0.join("link")) {
            // Without developer mode Windows can deny link creation. Still exercise the explorer policy.
            assert_eq!(e.raw_os_error(), Some(1314));
        }
        for follow in [true, false] {
            w.set("appearance.follow_symlinked_dirs", follow);
            assert_eq!(shell::ViewPrefs::read(&w.resolved()).explorer().1, follow);
            let rows = listing(&w);
            assert!(rows.iter().any(|(p, dir)| p.ends_with("target") && *dir));
            if w.0.join("link").is_symlink() {
                assert_eq!(
                    rows.iter().find(|(p, _)| p.ends_with("link")).unwrap().1,
                    follow
                );
            }
        }
    })
}
// witness: SET-APPEARANCE-THEME
#[test]
fn s9b_witnesses_theme() {
    World::run(|w| {
        let styles = ["dark", "light"].map(|mode| {
            w.set("theme", mode);
            TreeSettings::new().theme(&w.resolved()).base()
        });
        assert_ne!(styles[0], styles[1]);
    });
}
