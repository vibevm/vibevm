//! Exercise process selection and checkout authority through real CLI processes and Git worktrees.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};
use vibe_workspace::user_project::stealth::checkout_key;

struct World {
    scratch: TempDir,
    src: PathBuf,
    host: PathBuf,
}
fn success(out: Output) -> Vec<u8> {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn git(dir: &Path, args: &[&str]) {
    success(
        Command::new("git")
            .current_dir(dir)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap(),
    );
}
fn write(root: &Path, path: &str, data: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, data).unwrap();
}
impl World {
    fn new() -> Self {
        let scratch = tempdir().unwrap();
        let src = scratch.path().join("checkout");
        let host = scratch.path().join("private");
        fs::create_dir(&src).unwrap();
        git(&src, &["init", "-b", "main"]);
        git(&src, &["commit", "--allow-empty", "-m", "initial"]);
        Self { scratch, src, host }
    }
    fn run(&self, dir: &Path, args: &[&str]) -> Output {
        self.with_settings(dir, args, &self.scratch.path().join("settings"))
    }
    fn with_settings(&self, dir: &Path, args: &[&str], settings: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(dir)
            .env("VIBE_SETTINGS", settings)
            .env("HOME", self.scratch.path())
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env(
                "VIBE_REGISTRY_CACHE",
                self.scratch.path().join("registry-cache"),
            )
            .env(
                "VIBEVM_SEARCH_CACHE_DIR",
                self.scratch.path().join("search-cache"),
            )
            .args(["--unattended", "--offline", "--json"])
            .args(args)
            .output()
            .unwrap()
    }
    fn init(&self, mode: &str, stealth: bool, extra: &[&str]) -> Output {
        let mut args = vec![
            "init",
            "--process-mode",
            mode,
            "--group",
            "org.acme",
            "--name",
            "sample",
        ];
        if stealth {
            args.extend(["--stealth", "--vibe-dir", self.host.to_str().unwrap()]);
        }
        args.extend(extra);
        self.run(&self.src, &args)
    }
    fn mirror(&self, src: &Path, mode: &str) -> PathBuf {
        self.host
            .join(".vibe/mirrors")
            .join(checkout_key(src).unwrap())
            .join(mode)
    }
}
fn manifest(path: &Path) -> toml::Value {
    toml::from_str(&fs::read_to_string(path.join("vibe.toml")).unwrap()).unwrap()
}
#[test]
fn init_four_process_modes_normal_and_stealth() {
    for stealth in [false, true] {
        for mode in ["vibesdd", "classic", "openspec", "speckit"] {
            let w = World::new();
            success(w.init(mode, stealth, &[]));
            let root = if stealth { &w.host } else { &w.src };
            assert_eq!(
                manifest(root)["project"]["process_mode"].as_str(),
                Some(mode)
            );
            if stealth {
                assert!(!w.src.join("vibe.toml").exists());
                assert!(!w.src.join("vibevm").exists());
            }
        }
    }
}
#[test]
fn invalid_combinations_leave_no_scaffold_or_settings() {
    for (mode, stealth, extra) in [
        ("openspec", true, vec!["--dialect", "speckit"]),
        ("openspec", false, vec!["--stealth-specs", "overlay"]),
        ("classic", true, vec!["--stealth-specs", "isolated"]),
    ] {
        let w = World::new();
        assert!(!w.init(mode, stealth, &extra).status.success());
        assert!(!w.host.exists());
        assert!(!w.src.join("vibe.toml").exists());
        assert!(!w.scratch.path().join("settings/project-overrides").exists());
    }
}
fn brownfield(mode: &str, seed: &str, bytes: &str) {
    for placement in ["isolated", "overlay", "auto"] {
        let w = World::new();
        write(&w.src, seed, bytes);
        let mut extra = vec!["--dialect", mode];
        if placement != "auto" {
            extra.extend(["--stealth-specs", placement]);
        }
        success(w.init(mode, true, &extra));
        assert_eq!(fs::read_to_string(w.src.join(seed)).unwrap(), bytes);
        let doc = manifest(&w.host);
        let row = &doc["project"]["sources"][0];
        if placement == "isolated" {
            assert!(row.get("anchor").is_none());
            assert!(w.host.join(seed).is_file());
            assert!(w.host.join("vibevm/vibespecs").join(mode).is_dir());
            assert!(!w.mirror(&w.src, mode).exists());
        } else {
            assert_eq!(row["anchor"].as_str(), Some("target"));
            assert!(!w.host.join(seed).exists());
            assert!(w.mirror(&w.src, mode).is_dir());
        }
        assert!(!w.src.join("vibe.toml").exists());
        assert!(!w.src.join("vibevm").exists());
        success(w.run(&w.src, &["dialect", "check"]));
    }
}
#[test]
fn init_openspec_isolated_and_overlay_stealth_brownfield() {
    brownfield(
        "openspec",
        "openspec/config.yaml",
        "# team settings\nschema: spec-driven\n",
    );
}
#[test]
fn init_speckit_isolated_and_overlay_stealth_brownfield() {
    brownfield(
        "speckit",
        ".specify/memory/constitution.md",
        "# Constitution\n\n## Principles\n\nKeep this wording.\n",
    );
}
#[test]
fn explicit_vibe_dir_and_source_dir_without_persistent_binding() {
    let w = World::new();
    success(w.init("openspec", true, &["--stealth-specs", "overlay"]));
    let settings = w.scratch.path().join("no-binding");
    let unrelated = w.scratch.path();
    let pair = [
        "--vibe-dir",
        w.host.to_str().unwrap(),
        "--source-dir",
        w.src.to_str().unwrap(),
    ];
    for command in [
        vec!["dialect", "check"],
        vec!["change", "list"],
        vec!["where", "missing"],
        vec!["check"],
        vec!["install"],
        vec!["spec", "new", "common/PROP-123-demo.xml", "--title", "Demo"],
        vec!["spec", "fmt", "--check", "common/PROP-123-demo.xml"],
        vec![
            "coverage",
            "--prefix",
            "spec://org.acme/sample/common/PROP-123",
        ],
    ] {
        let mut args = command;
        args.extend(pair);
        success(w.with_settings(unrelated, &args, &settings));
    }
    assert!(!settings.join("override-bindings.toml").exists());
    assert!(
        !w.with_settings(
            unrelated,
            &["check", "--global", "--source-dir", w.src.to_str().unwrap()],
            &settings
        )
        .status
        .success()
    );
}
const BASE: &str = "# Session\n\n## Purpose\n\nLimit idle sessions.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL close after 15 minutes.\n\n#### Scenario: An idle session\n\n- **WHEN** the timeout expires\n- **THEN** the session closes\n";
const SPEC: &str = "openspec/specs/session/spec.md";
const CHANGE: &str = "openspec/changes/shorten/specs/session/spec.md";
#[test]
fn stealth_check_change_pin_apply_close_from_source_dir_and_two_worktrees() {
    let w = World::new();
    write(&w.src, SPEC, BASE);
    let req = BASE
        .split_once("## Requirements\n")
        .unwrap()
        .1
        .replace("15 minutes", "10 minutes");
    write(&w.src, CHANGE, &format!("## MODIFIED Requirements\n{req}"));
    git(&w.src, &["add", "openspec"]);
    git(&w.src, &["commit", "-m", "team specs"]);
    let sibling = w.scratch.path().join("sibling");
    git(
        &w.src,
        &[
            "worktree",
            "add",
            "-b",
            "sibling",
            sibling.to_str().unwrap(),
        ],
    );
    success(w.init("openspec", true, &[]));
    success(w.run(&w.src, &["check"]));
    success(w.run(&sibling, &["install"]));
    assert!(w.mirror(&sibling, "openspec").is_dir());
    assert_ne!(w.mirror(&w.src, "openspec"), w.mirror(&sibling, "openspec"));
    let id = "openspec:shorten";
    for cmd in ["show", "pin", "check", "apply"] {
        success(w.run(&w.src, &["change", cmd, id]));
        if cmd == "pin" {
            assert!(
                w.src
                    .join("openspec/changes/shorten/vibe-change.toml")
                    .is_file()
            );
        }
    }
    assert!(!w.src.join(CHANGE).exists());
    assert!(sibling.join(CHANGE).exists());
    assert_eq!(fs::read_to_string(sibling.join(SPEC)).unwrap(), BASE);
    assert!(
        !sibling
            .join("openspec/changes/shorten/vibe-change.toml")
            .exists()
    );
    write(&sibling, SPEC, &BASE.replace("15 minutes", "10 minutes"));
    success(w.run(&sibling, &["change", "close", id]));
    assert!(!sibling.join(CHANGE).exists());
    assert!(!w.host.join("openspec").exists());
}
