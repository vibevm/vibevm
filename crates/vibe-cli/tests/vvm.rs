//! Integration tests for `vibe self` (PROP-019), driven through the real
//! binary. The install root is pinned inside a temp dir via
//! `VIBEVM_INSTALL_ROOT`, so nothing here ever touches the developer's
//! real `~/opt` (PROP-019 §2.4), and the settings home is pinned away
//! from `~/.vibe` by linking `vibe-test-support` (DRIFT-020).
//!
//! `HOME` is pinned per invocation too, and that one is not cosmetic.
//! `self install` and `self update` activate what they build under the
//! `Update` durable-environment policy, and activation writes the managed
//! block into the shell rc under `$HOME` (PROP-019 `#path`). Pinning only
//! the install root therefore left the real `~/.bashrc` as the write
//! target: the suite rewrote the developer's own profile to point PATH and
//! `VIBEVM_HOME` at a temp directory that vanished with the test.

use std::path::Path;
use std::process::Command as Sys;
use std::sync::{Mutex, MutexGuard};

use assert_cmd::Command;
use tempfile::TempDir;

static FIXTURE_PROCESS_LOCK: Mutex<()> = Mutex::new(());

// Serialize every fixture's copies AND process launches. A concurrent fork
// can inherit a write descriptor during fs::copy and retain it until exec,
// causing ETXTBSY even after the copying thread closed its descriptor:
// https://github.com/rust-lang/rust/issues/114554
fn fixture_process_guard() -> MutexGuard<'static, ()> {
    FIXTURE_PROCESS_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Point the child's `$HOME` at `home`, so every durable-profile write
/// this test provokes lands in a directory the test owns.
///
/// `cargo` and `rustup` find their own homes under `$HOME` when
/// `CARGO_HOME` / `RUSTUP_HOME` are unset, and `self install` really does
/// run `cargo build` — so the real ones are forwarded explicitly rather
/// than moved along with the profile target.
fn pin_home(cmd: &mut Command, home: &Path) {
    if let Some(real) = std::env::var_os("HOME") {
        for (variable, directory) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
            if std::env::var_os(variable).is_none() {
                cmd.env(variable, Path::new(&real).join(directory));
            }
        }
    }
    // A fixed shell makes the rc target deterministic (`~/.bashrc`), and
    // `ZDOTDIR` would otherwise redirect a zsh target out of `home`.
    cmd.env("HOME", home)
        .env("SHELL", "/bin/bash")
        .env_remove("ZDOTDIR");
}

/// A `vibe` invocation with the install root pinned to `base`, `HOME`
/// pinned to `home`, and no ambient `VIBEVM_HOME` leaking in.
fn vibe(base: &Path, home: &Path) -> Command {
    let mut cmd = vibe_test_support::vibe();
    cmd.env("VIBEVM_INSTALL_ROOT", base)
        .env_remove("VIBEVM_HOME");
    pin_home(&mut cmd, home);
    cmd
}

/// Copy the real test binary below `source/target/` so current_exe provenance
/// identifies that worktree rather than relying on (and accidentally trusting)
/// `current_dir`.
fn source_vibe(base: &Path, source: &Path, home: &Path) -> Command {
    let probe = vibe_test_support::vibe();
    let destination = source.join("target").join("bootstrap").join(bin_name());
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::copy(probe.get_program(), &destination).unwrap();
    let mut cmd = Command::new(destination);
    cmd.env("VIBEVM_INSTALL_ROOT", base)
        .env_remove("VIBEVM_HOME")
        .current_dir(source);
    pin_home(&mut cmd, home);
    cmd
}

fn bin_name() -> &'static str {
    if cfg!(windows) { "vibe.exe" } else { "vibe" }
}

#[cfg(not(windows))]
fn index_bin_name() -> &'static str {
    if cfg!(windows) {
        "vibe-index.exe"
    } else {
        "vibe-index"
    }
}

#[cfg(not(windows))]
fn proxy_bin_name() -> &'static str {
    "vibe-app-proxy"
}

#[test]
fn ls_on_a_fresh_root_still_identifies_the_direct_source_execution() {
    let _fixture_guard = fixture_process_guard();
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write_tiny_source(src.path());
    source_vibe(base.path(), src.path(), home.path())
        .args(["self", "ls"])
        .assert()
        .success()
        .stdout(predicates::str::contains("── running from a source tree"))
        .stdout(predicates::str::is_match(r"source +external .*\[running\]").unwrap())
        .stdout(predicates::str::contains("0 instance(s) installed"));
}

#[test]
fn which_reports_the_direct_source_executable_without_an_active_version() {
    let _fixture_guard = fixture_process_guard();
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write_tiny_source(src.path());
    source_vibe(base.path(), src.path(), home.path())
        .args(["self", "which"])
        .assert()
        .success()
        .stdout(predicates::str::contains(bin_name()));
}

#[test]
fn remove_selector_conflicts_with_all() {
    let _fixture_guard = fixture_process_guard();
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    vibe(base.path(), home.path())
        .args(["self", "remove", "tag:1.0.0", "--all"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("cannot be used with"));
    vibe(base.path(), home.path())
        .args(["self", "remove", "--all", "--tag"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("cannot be used with"));
}

#[test]
fn doctor_exits_nonzero_when_reported_problems_remain() {
    let _fixture_guard = fixture_process_guard();
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    vibe(base.path(), home.path())
        .args(["--json", "self", "doctor"])
        .assert()
        .failure()
        .stdout(predicates::str::contains("\"ok\": false"))
        .stdout(predicates::str::contains("\"problems\":"));
}

#[test]
#[cfg(not(windows))]
fn install_builds_publishes_and_records_under_the_temp_root() {
    let _fixture_guard = fixture_process_guard();
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write_tiny_source(src.path());

    source_vibe(base.path(), src.path(), home.path())
        .args(["self", "install"])
        .assert()
        .success()
        .stdout(predicates::str::contains("installed branch:main"));

    // The active binary landed under the temp root, in an instance dir named
    // by the live `current` pointer — not the real ~/opt.
    let current =
        std::fs::read_to_string(base.path().join("opt").join("vibevm").join("current")).unwrap();
    let instance_dir = std::path::PathBuf::from(current.trim());
    assert!(
        instance_dir.starts_with(base.path()),
        "instance is under the temp root"
    );
    let bin = instance_dir.join("bin");
    assert!(bin.join("vwt").is_file());
    let shim = base.path().join("opt/bin/vwt");
    Command::new(shim)
        .env_remove("VIBEVM_SHELL_HOME")
        .assert()
        .success()
        .stdout("tiny vwt\n");
    Command::new(base.path().join("opt/bin/jsonslug"))
        .env_remove("VIBEVM_SHELL_HOME")
        .env_remove("VIBEVM_HOME")
        .arg("--version")
        .assert()
        .success()
        .stdout("jsonslug 0.0.0\n");
    assert!(bin.join(bin_name()).is_file(), "vibe published under bin/");
    assert!(
        bin.join(index_bin_name()).is_file(),
        "vibe-index published under bin/"
    );
    assert!(
        bin.join(proxy_bin_name()).is_file(),
        "vibe-app-proxy published under bin/"
    );

    let state =
        std::fs::read_to_string(base.path().join("opt").join("vibevm").join("state.toml")).unwrap();
    assert!(state.contains("kind = \"branch\""), "records the kind");
    assert!(state.contains("id = \"main\""), "records the id");

    // install flipped `current`, so ls marks it active with no extra env.
    vibe(base.path(), home.path())
        .args(["self", "ls"])
        .assert()
        .success()
        .stdout(predicates::str::is_match(r"branch:main#\d+ .*\[active\]").unwrap());
}

#[test]
#[cfg(not(windows))]
fn update_builds_and_activates_latest_like_install() {
    let _fixture_guard = fixture_process_guard();
    // A source execution updates `latest`: it builds all essential binaries,
    // publishes, and flips `current` to the new immutable instance.
    let base = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write_source_fixture(src.path(), false);

    source_vibe(base.path(), src.path(), home.path())
        .args(["self", "update"])
        .assert()
        .success()
        .stdout(predicates::str::contains("installed branch:main"));

    Command::new(base.path().join("opt/bin/jsonslug"))
        .env_remove("VIBEVM_SHELL_HOME")
        .arg("--version")
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "active instance does not provide jsonslug",
        ));
    vibe(base.path(), home.path())
        .args(["self", "ls"])
        .assert()
        .success()
        .stdout(predicates::str::is_match(r"branch:main#\d+ .*\[active\]").unwrap());
}

/// Write a minimal, dependency-free vibevm-shaped source tree (a cargo
/// workspace with tiny `vibe`, `vibe-index`, `vibe-app-proxy`, `vwt`, and `jsonslug` bins) under a git repo, so the
/// real `CargoBuilder` has something tiny and offline to compile.
fn write_tiny_source(dir: &Path) {
    write_source_fixture(dir, true);
}

fn write_source_fixture(dir: &Path, with_jsonslug: bool) {
    use std::fs;
    fs::create_dir_all(dir.join("crates").join("vibe-cli").join("src")).unwrap();
    fs::create_dir_all(dir.join("crates").join("vibe-cli").join("src").join("bin")).unwrap();
    fs::create_dir_all(dir.join("crates").join("vibe-index").join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates").join("vibe-cli").join("Cargo.toml"),
        "[package]\nname = \"vibe-cli\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
         [[bin]]\nname = \"vibe\"\npath = \"src/main.rs\"\n\n\
         [[bin]]\nname = \"vibe-app-proxy\"\npath = \"src/bin/vibe-app-proxy.rs\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates").join("vibe-index").join("Cargo.toml"),
        "[package]\nname = \"vibe-index\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
         [[bin]]\nname = \"vibe-index\"\npath = \"src/main.rs\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates")
            .join("vibe-index")
            .join("src")
            .join("main.rs"),
        "fn main() { println!(\"tiny vibe-index\"); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates")
            .join("vibe-cli")
            .join("src")
            .join("main.rs"),
        "fn main() { println!(\"tiny vibe\"); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates")
            .join("vibe-cli")
            .join("src")
            .join("bin")
            .join("vibe-app-proxy.rs"),
        "fn main() { println!(\"tiny vibe-app-proxy\"); }\n",
    )
    .unwrap();
    let wt = dir.join("crates/vibe-wt");
    fs::create_dir_all(wt.join("src")).unwrap();
    fs::write(wt.join("Cargo.toml"), "[package]\nname=\"vibe-wt\"\nversion=\"0.0.0\"\nedition=\"2021\"\n[[bin]]\nname=\"vwt\"\npath=\"src/main.rs\"\n").unwrap();
    fs::write(
        wt.join("src/main.rs"),
        "fn main(){println!(\"tiny vwt\");}\n",
    )
    .unwrap();
    if with_jsonslug {
        let slug = dir.join("crates/jsonslug");
        fs::create_dir_all(slug.join("src")).unwrap();
        fs::write(
            slug.join("Cargo.toml"),
            r#"[package]
name="jsonslug"
version="0.0.0"
edition="2021"
"#,
        )
        .unwrap();
        fs::write(
            slug.join("src/main.rs"),
            r#"fn main() {
    assert_eq!(std::env::args().nth(1).as_deref(), Some("--version"));
    println!("jsonslug {}", env!("CARGO_PKG_VERSION"));
}"#,
        )
        .unwrap();
    }
    // These workspace packages have no dependencies; this complete lock
    // keeps the real builder's production `cargo build --locked` contract.
    let mut lock = String::from("version = 4\n");
    for package in ["vibe-cli", "vibe-index", "vibe-wt"]
        .into_iter()
        .chain(with_jsonslug.then_some("jsonslug"))
    {
        lock.push_str(&format!(
            "\n[[package]]\nname = \"{package}\"\nversion = \"0.0.0\"\n"
        ));
    }
    fs::write(dir.join("Cargo.lock"), lock).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "-c",
            "user.email=t@example.com",
            "-c",
            "user.name=tester",
            "commit",
            "-qm",
            "init",
        ],
    );
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Sys::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?} failed");
}
