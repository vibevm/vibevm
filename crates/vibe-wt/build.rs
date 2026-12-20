#![deny(unsafe_code)]
fn main() {
    println!("cargo:rerun-if-env-changed=VIBE_BUILD_COMMIT");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    let commit = std::env::var("VIBE_BUILD_COMMIT")
        .ok()
        .filter(|s| !s.trim().is_empty() && s.lines().count() == 1)
        .or_else(git_commit)
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=VIBE_BUILD_COMMIT={}", commit.trim());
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
