//! Scope pruning, top-down source grading, and Cargo workspace folding in consumer diagnosis.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");

use std::{fs, path::Path};
use vibe_workflow::diagnose::diagnose;

const NATIVE_VIBE: &str = r#"[project]
name = "pilot"
group = "org.example"
version = "1.0.0"
"#;

const MINIMAL_SPEC: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><section id="R" title="R" kind="req"></section></spec>"#;

fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn skips_nested_git_worktrees_and_agent_dirs_without_slop_unsafe_path() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    put(p, "vibe.toml", NATIVE_VIBE);
    put(p, "vibevm/vibespecs/D.xml", MINIMAL_SPEC);

    // Ignored agent directory containing a nested worktree, manifests, and a symlink.
    put(p, ".claude/worktrees/wt1/.git", "gitdir: /nonexistent\n");
    put(p, ".claude/worktrees/wt1/vibe.toml", NATIVE_VIBE);
    put(
        p,
        ".claude/worktrees/wt1/Cargo.toml",
        "[package]\nname='wt1'\nversion='0.1.0'\n",
    );

    // Non-ignored directory containing a nested .git entry and Cargo.toml.
    put(p, "scratch-wt/.git", "gitdir: /nonexistent\n");
    put(
        p,
        "scratch-wt/Cargo.toml",
        "[package]\nname='scratch'\nversion='0.1.0'\n",
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(p.join("vibe.toml"), p.join(".claude/worktrees/wt1/link"))
            .unwrap();
        std::os::unix::fs::symlink(p.join("vibe.toml"), p.join("scratch-wt/link")).unwrap();
    }

    let diag = diagnose(p).unwrap();
    assert_eq!(diag.domains.len(), 1, "{:#?}", diag.domains);
    let root = &diag.domains[0];
    assert_eq!(root.domain, ".");
    assert_eq!(root.level, "L5", "{root:#?}");
    assert!(
        root.missing.is_empty(),
        "unexpected missing entries (possible symlink/unsafe-path poisoning): {:?}",
        root.missing
    );
    assert!(
        !root.missing.iter().any(|m| m.contains("WF-UNSAFE-PATH")),
        "WF-UNSAFE-PATH leaked into missing: {:?}",
        root.missing
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn source_level_top_down_skips_source_reads_when_l1_present_but_fails_closed_at_l0() {
    let with_readme = tempfile::tempdir().unwrap();
    put(with_readme.path(), "README.md", "# Demo\n");
    put(with_readme.path(), "src/bad.rs", [0xff]);

    let diag_l1 = diagnose(with_readme.path()).unwrap();
    assert_eq!(diag_l1.domains.len(), 1);
    let row_l1 = &diag_l1.domains[0];
    assert_eq!(row_l1.level, "L1", "{row_l1:#?}");
    assert!(
        row_l1.witnesses.iter().any(|w| w == "README.md"),
        "expected README.md in witnesses: {:?}",
        row_l1.witnesses
    );
    assert!(row_l1.missing.is_empty(), "{:?}", row_l1.missing);

    let only_bad = tempfile::tempdir().unwrap();
    put(only_bad.path(), "src/bad.rs", [0xff]);

    let diag_l0 = diagnose(only_bad.path()).unwrap();
    assert_eq!(diag_l0.domains.len(), 1);
    let row_l0 = &diag_l0.domains[0];
    assert_eq!(row_l0.level, "unknown", "{row_l0:#?}");
    assert!(
        !row_l0.missing.is_empty(),
        "expected non-empty missing for unreadable L0 source"
    );
    assert!(
        row_l0.missing.iter().any(|m| m == "src/bad.rs"),
        "expected src/bad.rs in missing: {:?}",
        row_l0.missing
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn cargo_workspace_members_fold_into_root_while_independent_domains_remain_separate() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();

    put(
        p,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/excluded\"]\n",
    );

    // Folded workspace member (only Cargo.toml trigger, no L1-L3 at root).
    put(
        p,
        "crates/a/Cargo.toml",
        "[package]\nname='a'\nversion='0.1.0'\n",
    );
    put(p, "crates/a/README.md", "# Crate A\n");

    // Independent member: also has native vibe.toml.
    put(
        p,
        "crates/with-vibe/Cargo.toml",
        "[package]\nname='with-vibe'\nversion='0.1.0'\n",
    );
    put(p, "crates/with-vibe/vibe.toml", NATIVE_VIBE);
    put(p, "crates/with-vibe/vibevm/vibespecs/D.xml", MINIMAL_SPEC);

    // Independent member: also has OpenSpec dialect (L4a).
    put(
        p,
        "crates/with-dialect/Cargo.toml",
        "[package]\nname='with-dialect'\nversion='0.1.0'\n",
    );
    put(p, "crates/with-dialect/openspec/spec.md", "# OpenSpec\n");

    // Independent member: also has Kiro dialect (L4c, exercises /.kiro/specs suffix stripping).
    put(
        p,
        "crates/with-kiro/Cargo.toml",
        "[package]\nname='with-kiro'\nversion='0.1.0'\n",
    );
    put(p, "crates/with-kiro/.kiro/specs/req.md", "# Kiro\n");

    // Excluded from workspace members.
    put(
        p,
        "crates/excluded/Cargo.toml",
        "[package]\nname='excluded'\nversion='0.1.0'\n",
    );
    put(p, "crates/excluded/src/lib.rs", "pub fn x() {}\n");

    // Standalone Cargo package outside workspace members.
    put(
        p,
        "standalone/Cargo.toml",
        "[package]\nname='standalone'\nversion='0.1.0'\n",
    );
    put(p, "standalone/src/lib.rs", "pub fn y() {}\n");

    let diag = diagnose(p).unwrap();
    let names: Vec<&str> = diag.domains.iter().map(|d| d.domain.as_str()).collect();
    assert!(
        !names.contains(&"crates/a"),
        "workspace member crates/a should fold into root: {names:?}"
    );
    assert_eq!(
        names,
        [
            ".",
            "crates/excluded",
            "crates/with-dialect",
            "crates/with-kiro",
            "crates/with-vibe",
            "standalone",
        ]
    );

    let by_name = |name: &str| {
        diag.domains
            .iter()
            .find(|d| d.domain == name)
            .unwrap_or_else(|| panic!("missing domain {name}"))
    };
    let root = by_name(".");
    assert_eq!(root.level, "L1", "{root:#?}");
    assert!(
        root.witnesses.iter().any(|w| w == "crates/a/README.md"),
        "expected folded member README in root witnesses: {:?}",
        root.witnesses
    );
    assert_eq!(by_name("crates/with-vibe").level, "L5");
    assert_eq!(by_name("crates/with-dialect").level, "L4a");
    assert_eq!(by_name("crates/with-kiro").level, "L4c");
    assert_eq!(by_name("crates/excluded").level, "L0a");
    assert_eq!(by_name("standalone").level, "L0a");
}
