#![deny(unsafe_code)]
use super::*;

#[test]
fn forge_checkout_bot_authors_replace_lower_layers() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    std::fs::create_dir(root.join(".vibe")).unwrap();
    let mut env = crate::WtEnv::empty();
    env.vibe_settings = Some(root.into());
    let authors = [("global", false), ("shared", false), ("private", false)];
    for (file, bot) in [
        ("settings.toml", "global"),
        (".vibe/settings.toml", "shared"),
        (".vibe/settings.local.toml", "private"),
    ] {
        std::fs::write(
            root.join(file),
            format!("[agents.git]\npr_bot_author_overrides=[\"{bot}\"]"),
        )
        .unwrap();
        let prefs = super::super::preferences::GitPreferences::for_checkout(&env, root).unwrap();
        let reviewers = prefs.reviewers(&authors);
        assert_eq!(reviewers.len(), 2);
        assert!(!reviewers.contains(&bot));
    }
}

fn checked_git(root: &Path, args: &[&str]) {
    assert!(
        std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .status()
            .unwrap()
            .success()
    )
}

#[test]
fn forge_linked_reviewer_policy() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    for args in [
        "init -q",
        "-c user.name=Test -c user.email=test@example.org commit -qm base --allow-empty",
        "worktree add -q -b second linked",
    ] {
        checked_git(root, &args.split_whitespace().collect::<Vec<_>>());
    }
    let linked = root.join("linked");
    for (dir, bot) in [(root, "main"), (linked.as_path(), "second")] {
        std::fs::create_dir(dir.join(".vibe")).unwrap();
        std::fs::write(
            dir.join(".vibe/settings.local.toml"),
            format!("agents.git.pr_bot_author_overrides=['{bot}']"),
        )
        .unwrap();
    }
    let repo = crate::git::RepoContext::discover(&linked).unwrap();
    let prefs = reviewer_preferences(&crate::WtEnv::empty(), &repo).unwrap();
    let authors = [("main", false), ("second", false)];
    assert_eq!(prefs.reviewers(&authors), ["main"]);
}

#[test]
fn forge_target_tracks_config_and_fork() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let git = |args: &[&str]| checked_git(root, args);
    git(&["init", "-q"]);
    let repo = crate::git::RepoContext::discover(root).unwrap();
    let mut env = crate::WtEnv::empty();
    env.vibe_settings = Some(root.into());
    let resolve = || target(&repo, root, &env).unwrap();
    git(&["remote", "add", "origin", "git@github.com:me/r.git"]);
    let (p, _, before) = resolve();
    assert_eq!(p.slug(), "me/r");
    git(&["config", "test.change", "1"]);
    assert_ne!(before, resolve().2);
    for (url, expected) in [
        ("https://unknown.example/org/r", "me/r"),
        ("https://codeberg.org/org/r", "me/r"),
        ("http://github.com/org/r", "me/r"),
        ("https://github.com/org/r", "org/r"),
        ("https://github.com/new/r", "new/r"),
    ] {
        git(&["config", "remote.upstream.url", url]);
        let (p, source, _) = resolve();
        assert_eq!(p.slug(), expected);
        assert_eq!(source, "me/r");
    }
    git(&["config", "--unset", "remote.upstream.url"]);
    git(&["config", "remote.origin.url", "http://github.com/me/r"]);
    assert!(target(&repo, root, &env).is_err());
}
