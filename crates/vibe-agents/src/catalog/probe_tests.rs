#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
use super::{options::Catalog, preflight::*, source::includes};
use crate::{
    Tier1Agent::{Hermes, OpenCode, Qwen},
    launch_seam::LocalProcessExecutor,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
fn script(dir: &Path, name: &str, body: &str) {
    let file = dir.join(name);
    fs::write(&file, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap()
}
fn search(dir: &Path) -> Search {
    Search {
        dirs: vec![dir.into()],
        ..Default::default()
    }
}
#[test]
fn temp_homes_and_dynamic_help() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let sentinel = dir.join("real-home");
    fs::write(&sentinel, "untouched").unwrap();
    for agent in [Qwen, Hermes] {
        for offered in [true, false] {
            let guard = if agent == Hermes {
                "test \"$1\" = --ignore-user-config; shift"
            } else {
                ""
            };
            let flag = if offered {
                "-m, --model MODEL"
            } else {
                "--model-dir"
            };
            script(
                dir,
                agent.slug(),
                &format!(
                    r#"{guard}
for h in "$HOME" "$HERMES_HOME" "$CLAUDE_CONFIG_DIR" "$CODEX_HOME" "$XDG_CONFIG_HOME"; do
 case "$h" in "$PWD"/*) test -d "$h";; *) exit 2;; esac
 printf test > "$h/bootstrap"
done
printf '%s' "$PWD" > "$0.receipt"
case "$1" in --version) printf 'v0.23.4';; --help) printf '%s' '{flag}';; esac"#
                ),
            );
            let s = Search {
                only: Some(agent),
                ..search(dir)
            };
            let rows = s.inventory(&LocalProcessExecutor, dir);
            assert_eq!(rows.len(), 1);
            let c = &rows[0];
            assert_eq!(c.status, Verdict::Ready);
            assert_eq!(c.model_flag, offered);
            let cat = Catalog::new(c, Default::default());
            assert_eq!(cat.model_input, offered);
            assert_eq!(cat.settings_line(true).is_none(), offered);
            if !offered && agent == Hermes {
                assert_eq!(
                    cat.settings_line(false).unwrap(),
                    "Model: in Hermes settings"
                )
            }
            let home = fs::read_to_string(dir.join(format!("{}.receipt", agent.slug()))).unwrap();
            assert!(!Path::new(&home).exists());
            assert_eq!(fs::read_to_string(&sentinel).unwrap(), "untouched");
        }
    }
}
#[test]
fn floors_and_access() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let s = search(dir);
    let check = || s.check(&LocalProcessExecutor, dir, OpenCode);
    assert_eq!(check().status, Verdict::Missing);
    fs::write(dir.join("opencode"), "not executable").unwrap();
    assert_eq!(check().status, Verdict::Missing);
    for (v, want) in [
        ("1.18.30", Verdict::TooOld),
        ("1.18.31", Verdict::Ready),
        ("2.0.13", Verdict::TooOld),
        ("2.0.14", Verdict::Ready),
        ("3.0.0", Verdict::Ready),
        ("unavailable", Verdict::Unknown),
    ] {
        script(dir, "opencode", &format!("printf {v}"));
        let c = check();
        assert_eq!(c.status, want);
        assert_eq!(c.launchable(), want != Verdict::TooOld)
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0)).unwrap();
    assert_eq!(check().status, Verdict::CwdAccessDenied);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap()
}
#[test]
fn forge_fallback() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    for (name, status, want) in [
        ("gh", "ETIMEDOUT", true),
        ("gh", "You are not logged into any hosts", false),
        ("glab", "No token provided", false),
        ("glab", "timed out", true),
    ] {
        script(
            dir,
            name,
            &format!(
                r#"case "$*" in
 --version) exit 0;;
 'auth status') printf '%s' '{status}' >&2;;
 'config get host') printf 'https://GitLab.Example.com/gitlab/';;
 'config get token --host gitlab.com') exit 0;;
 'auth token'|'config get token --host gitlab.example.com') printf private;;
 *) exit 3;; esac"#
            ),
        );
        let f = search(dir).hosted(&LocalProcessExecutor, name == "glab", &Forge::default(), 0);
        assert!(f.installed);
        assert_eq!(f.authenticated, want);
        assert!(!serde_json::to_string(&f).unwrap().contains("private"))
    }
}
#[test]
fn change_gating_and_host_guard() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let cache = Cache::default();
    let s = search(dir);
    let run = |host: &str, t, force| cache.refresh(&LocalProcessExecutor, host, dir, &s, t, force);
    assert!(run("stopped-guest", 0, true).is_err());
    assert!(run("remote", 0, true).is_err());
    assert!(!run("local", 0, false).unwrap().1);
    script(dir, "qwen", "printf 1.0.0");
    assert!(!run("local", 14999, false).unwrap().1);
    assert!(run("local", 15000, false).unwrap().1);
    assert!(!run("local", 30000, false).unwrap().1);
    assert!(run("local", 30001, true).unwrap().1)
}
#[test]
fn include_literals_first_and_exclude_links() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    for s in [
        ".agent/deep/one.json",
        ".agent/deep/two.json",
        ".agent/worktrees/w/.envrc",
        "node_modules/debug.log",
        "debug.log",
        "untracked.txt",
        "svc/.envrc",
    ] {
        let p = dir.join(s);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "data").unwrap()
    }
    std::os::unix::fs::symlink(dir.join(".agent/worktrees/w"), dir.join("link.log")).unwrap();
    fs::write(
        dir.join(".worktreeinclude"),
        ".agent/deep/two.json\n**/.agent*/\n*.log\n!keep-out.log\n.envrc\n../bad",
    )
    .unwrap();
    let ignored = ".agent/deep/one.json\0.agent/deep/two.json\0.agent/worktrees/w/.envrc\0node_modules/debug.log\0debug.log\0link.log\0";
    let result = includes(&dir, &[dir.join(".agent/worktrees/w")], |args| {
        if args[0] == "check-ignore" {
            Ok(args[3].clone())
        } else if args.contains(&"--directory".into()) {
            Ok("node_modules/\0.agent/\0".into())
        } else if args.contains(&"--exclude-standard".into()) {
            Ok(format!("{ignored}svc/.envrc\0"))
        } else {
            assert!(args.contains(&"--exclude=!keep-out.log".into()));
            Ok(format!("{ignored}untracked.txt\0"))
        }
    })
    .unwrap();
    assert_eq!(
        result,
        [".agent/deep/two.json", ".agent/deep/one.json", "debug.log"]
    )
}

#[test]
fn linked_alias_is_canonicalized_even_when_listing_exposes_nested_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join(".agent/worktrees/one")).unwrap();
    fs::write(root.join(".agent/settings.json"), "{}").unwrap();
    fs::write(root.join(".agent/worktrees/one/secret"), "secret").unwrap();
    let alias = root.join("alias");
    std::os::unix::fs::symlink(root.join(".agent/worktrees/one"), &alias).unwrap();
    for (pattern, expected) in [
        (".agent*", vec![]),
        ("**/.agent*", vec![]),
        (".agent/**", vec![".agent/settings.json"]),
    ] {
        fs::write(root.join(".worktreeinclude"), pattern).unwrap();
        let result = includes(root, std::slice::from_ref(&alias), |args| {
            Ok(if args.iter().any(|a| a == "--directory") {
                ".agent/\0"
            } else {
                ".agent/settings.json\0.agent/worktrees/one/secret\0"
            }
            .into())
        })
        .unwrap();
        assert_eq!(result, expected, "{pattern}");
    }
}

#[test]
fn stale_probe_cannot_repopulate() {
    use crate::launch_seam::*;
    use std::sync::Barrier;
    struct Slow(Barrier, Barrier);
    impl ProcessExecutor for Slow {
        fn spawn(&self, request: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError> {
            if request.args[0] == "--version" {
                self.0.wait();
                self.1.wait();
            }
            StubProcessExecutor {
                stdout: b"0.1.0".to_vec(),
                stderr: vec![],
                code: 0,
                running: false,
            }
            .spawn(request)
        }
    }
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    script(dir, "qwen", "printf 1.0.0");
    let s = search(dir);
    let cache = Cache::default();
    let slow = Slow(Barrier::new(2), Barrier::new(2));
    std::thread::scope(|scope| {
        let old = scope.spawn(|| cache.refresh(&slow, "local", dir, &s, 0, false).unwrap());
        slow.0.wait();
        let fresh = cache
            .refresh(&LocalProcessExecutor, "local", dir, &s, 1, true)
            .unwrap();
        slow.1.wait();
        assert!(!old.join().unwrap().1);
        assert!(fresh.1);
        let cached = cache
            .refresh(&LocalProcessExecutor, "local", dir, &s, 2, false)
            .unwrap();
        assert_eq!(
            cached
                .0
                .agents
                .into_iter()
                .find(|c| c.agent == Qwen)
                .unwrap()
                .version
                .as_deref(),
            Some("1.0.0")
        );
    });
}
