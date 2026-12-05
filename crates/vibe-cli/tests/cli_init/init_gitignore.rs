//! The two ignore files `vibe init` writes keep another agent's skills
//! visible to git, and an existing ignore file is never rewritten
//! (PROP-085 §4).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT");

use std::fs;

use super::common::UserScratch;

/// The root `.gitignore` of a new project is the template, byte for byte.
const ROOT_GITIGNORE: &str = include_str!("../../templates/root-gitignore");

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-ROOT")]
fn init_writes_a_root_gitignore_that_keeps_vibe_skills_visible() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    user.init_project(dir.path());

    let written = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert_eq!(written, ROOT_GITIGNORE);
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines[1], "/.vibe/*", "{written}");
    assert_eq!(lines[2], "!/.vibe/skills/", "{written}");
    assert!(!lines.contains(&"/.vibe/"), "{written}");
    assert!(
        lines.contains(
            &"# These are redundant while /.vibe/* stands above, but they survive a future edit"
        ),
        "{written}"
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#INIT-GITIGNORE-INNER")]
fn init_writes_the_vibe_gitignore_with_the_skills_exception() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    user.init_project(dir.path());

    assert_eq!(
        fs::read(dir.path().join(".vibe/.gitignore")).unwrap(),
        b"*\n!skills/\n!skills/**\n"
    );
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE"
)]
fn init_only_appends_missing_local_settings_and_boot_lock_rules_to_existing_root_ignore() {
    let user = UserScratch::new();

    // Both files exist and the root already covers local settings and boot locks.
    let kept = tempfile::tempdir().unwrap();
    let root_before = "/.vibe/\n/.vibe/settings.local.toml\n.vibe-boot-*\n";
    fs::write(kept.path().join(".gitignore"), root_before).unwrap();
    fs::create_dir_all(kept.path().join(".vibe")).unwrap();
    fs::write(kept.path().join(".vibe/.gitignore"), "*\n").unwrap();
    user.init_project(kept.path());
    assert_eq!(
        fs::read_to_string(kept.path().join(".gitignore")).unwrap(),
        root_before
    );
    assert_eq!(
        fs::read(kept.path().join(".vibe/.gitignore")).unwrap(),
        b"*\n"
    );

    // The local-settings section comes first, then the recursive boot rule.
    let appended = tempfile::tempdir().unwrap();
    fs::write(appended.path().join(".gitignore"), "/.vibe/\n").unwrap();
    user.init_project(appended.path());
    assert_eq!(
        fs::read_to_string(appended.path().join(".gitignore")).unwrap(),
        concat!(
            "/.vibe/\n",
            "\n# vibevm personal settings (L3 — never committed; PROP-040 §9 #gitignore-autogen)\n",
            "/.vibe/settings.local.toml\n",
            "/.vibe/*.local.toml\n",
            "**/.vibe-boot-*\n",
        )
    );
}
