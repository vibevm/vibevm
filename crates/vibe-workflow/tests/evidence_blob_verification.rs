//! End-to-end verification of in-process Git blob hashing, SHA-256 repos, and XML facts fast path.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");

use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use vibe_workflow::diagnose::{DomainRow, diagnose};

const VIBE_TOML: &str = r#"[project]
name = "pilot"
group = "org.example"
version = "1.0.0"
"#;

const SPECMAP_TOML: &str = r#"namespace = "org.example/pilot"
scan_roots = ["crates/x"]
spec_roots = ["vibevm/vibespecs"]
"#;

const SPEC_XML: &str = r#"<spec xmlns="https://vibevm.org/spec/1">
  <section id="Rule" title="Rule" kind="req">
    <p><SelfCarried fact="true" status="spec/done" requires="specification">First</SelfCarried></p>
  </section>
</spec>"#;

const SRC_RS: &str = "#[spec(informs = \"spec://org.example/pilot/D#Rule\")]\nfn f() {}\n";

fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn git_out(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .args(args)
        .output()
        .unwrap()
}

fn git(root: &Path, args: &[&str]) -> String {
    let o = git_out(root, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim_end().into()
}

fn write_authority_and_commit(root: &Path) {
    let inputs = ["vibe.toml", "vibe.lock", "specmap.toml"].map(|p| {
        serde_json::json!({
            "root": root,
            "path": p,
            "sha256": fs::read(root.join(p)).ok().map(|b| format!("{:x}", Sha256::digest(b))),
        })
    });
    put(
        root,
        ".vibe/specmap-authority.json",
        serde_json::json!({
            "schema": 1,
            "selected_node": ".",
            "workspace_root": root,
            "self_coordinate": "org.example/pilot",
            "self_namespace": "org.example/pilot",
            "node_roots": {},
            "dependencies": [],
            "inputs": inputs,
        })
        .to_string(),
    );
    git(root, &["add", "."]);
    let tree = git(root, &["write-tree"]);
    let id = git(root, &["commit-tree", &tree, "-m", "fixture"]);
    git(root, &["update-ref", "HEAD", &id]);
}

fn setup_committed_consumer(root: &Path, init_args: &[&str]) -> bool {
    let init = git_out(root, init_args);
    if !init.status.success() {
        return false;
    }
    put(root, "vibe.toml", VIBE_TOML);
    put(root, "specmap.toml", SPECMAP_TOML);
    put(root, "vibevm/vibespecs/D.xml", SPEC_XML);
    put(root, "crates/x/src/lib.rs", SRC_RS);
    write_authority_and_commit(root);
    true
}

fn unresolved_edges(row: &DomainRow) -> (Option<u64>, Option<u64>) {
    let m = &row.health[0];
    assert_eq!(m.scope, "unresolved-host-edges");
    (m.count, m.denominator)
}

fn metric(row: &DomainRow, name: &str) -> (Option<u64>, Option<u64>) {
    let m = row
        .health
        .iter()
        .find(|m| m.scope == name)
        .unwrap_or_else(|| panic!("missing metric {name} in {row:#?}"));
    (m.count, m.denominator)
}

fn run_isolated(name: &str, f: impl FnOnce()) {
    if std::env::var_os("DIAGNOSE_ISOLATED").is_none() {
        let o = Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact"])
            .env("DIAGNOSE_ISOLATED", "1")
            .env_remove("HOME")
            .env_remove("USERPROFILE")
            .env_remove("VIBE_SETTINGS")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        return;
    }
    f();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn health_verifies_committed_blobs_and_rejects_dirty_working_tree() {
    run_isolated(
        "health_verifies_committed_blobs_and_rejects_dirty_working_tree",
        || {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            assert!(setup_committed_consumer(root, &["init", "-q"]));

            let clean = diagnose(root).unwrap();
            assert_eq!(clean.domains.len(), 1);
            assert_eq!(unresolved_edges(&clean.domains[0]), (Some(0), Some(1)));

            // Mutate a tracked file without committing: health must become None.
            put(
                root,
                "crates/x/src/lib.rs",
                "#[spec(informs = \"spec://org.example/pilot/D#Rule\")]\nfn f() { let _ = 1; }\n",
            );
            let dirty = diagnose(root).unwrap();
            assert_eq!(dirty.domains.len(), 1);
            assert_eq!(unresolved_edges(&dirty.domains[0]), (None, None));
        },
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn xml_facts_fast_path_preserves_counts_on_attributeless_and_attributed_tags() {
    run_isolated(
        "xml_facts_fast_path_preserves_counts_on_attributeless_and_attributed_tags",
        || {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            put(root, "vibe.toml", VIBE_TOML);
            put(
                root,
                "vibevm/vibespecs/Fast.xml",
                r#"<spec xmlns="https://vibevm.org/spec/1">
  <section id="S1" title="S1" kind="req">
    <p>Prose with bare tags<br/></p>
    <ul>
      <li><F1 fact="true" status="impl/done" requires="specification">First</F1></li>
      <li><fact id="F2" status="spec/done" requires="specification"/></li>
      <li><F3 fact="true" status="spec/void" requires="implementation"/></li>
    </ul>
  </section>
</spec>"#,
            );

            let diag = diagnose(root).unwrap();
            assert_eq!(diag.domains.len(), 1);
            let row = &diag.domains[0];
            assert_eq!(row.level, "L5", "{row:#?}");
            assert_eq!(metric(row, "classified"), (Some(2), Some(3)));
            assert_eq!(metric(row, "void"), (Some(1), Some(3)));
            assert_eq!(metric(row, "invalid-requires-on-void"), (Some(1), Some(3)));
        },
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn health_verifies_sha256_git_repo_when_git_supports_it() {
    run_isolated(
        "health_verifies_sha256_git_repo_when_git_supports_it",
        || {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            if !setup_committed_consumer(root, &["init", "-q", "--object-format=sha256"]) {
                return;
            }

            let head = git(root, &["rev-parse", "HEAD"]);
            assert_eq!(head.len(), 64, "expected SHA-256 object format commit OID");

            let diag = diagnose(root).unwrap();
            assert_eq!(diag.domains.len(), 1);
            assert_eq!(unresolved_edges(&diag.domains[0]), (Some(0), Some(1)));
        },
    );
}
