#![deny(unsafe_code)]
//! Build script: derive the language pin for the vvm tool checks from the
//! workspace manifest instead of hard-coding it (tool-design-lessons S6 —
//! related knowledge follows the single-constant rule).
//!
//! `CARGO_PKG_RUST_VERSION` is the inherited `[workspace.package]
//! rust-version` (this crate sets `rust-version.workspace = true`), so the
//! workspace manifest is the single source; this script only normalises the
//! cargo form (`X.Y` allowed) to the full `X.Y.Z` semver the tool table
//! compares against.

fn main() {
    println!("cargo:rerun-if-env-changed=VIBE_BUILD_COMMIT");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    let commit = std::env::var("VIBE_BUILD_COMMIT")
        .ok()
        .filter(|s| !s.trim().is_empty() && s.lines().count() == 1)
        .or_else(git_commit)
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=VIBE_BUILD_COMMIT={}", commit.trim());
    let raw = std::env::var("CARGO_PKG_RUST_VERSION")
        .expect("CARGO_PKG_RUST_VERSION is set by cargo for every build script");
    let msrv = match raw.matches('.').count() {
        0 => format!("{raw}.0.0"),
        1 => format!("{raw}.0"),
        _ => raw.clone(),
    };
    println!("cargo:rustc-env=VIBE_MSRV={msrv}");
    // Re-run when the inherited value changes (cargo tracks the env var
    // itself, but the manifest is the human-visible trigger).
    println!("cargo:rerun-if-changed=../../Cargo.toml");
}

fn git_commit() -> Option<String> {
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git").args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        let value = String::from_utf8(output.stdout).ok()?;
        (!value.trim().is_empty()).then(|| value.trim().to_owned())
    };
    // Linked worktrees have a .git file; commits advance the branch ref, not HEAD.
    let branch = git(&["symbolic-ref", "-q", "HEAD"]);
    for name in [Some("HEAD"), branch.as_deref()].into_iter().flatten() {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    git(&["rev-parse", "--short=12", "HEAD"])
}
