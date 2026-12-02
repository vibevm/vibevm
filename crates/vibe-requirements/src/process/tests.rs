//! Status fixtures observe only the selected change and its file names.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES");
use super::*;
use std::{fs, path::Path};
const OPENSPEC_ROW: &str = "[[project.sources]]\ndirectory = \"openspec\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"openspec\"\nedition = \"2.2\"\nmount = \"openspec\"\n";
const SPECKIT_ROW: &str = "[[project.sources]]\ndirectory = \".\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"speckit\"\nedition = \"1.4\"\nmount = \"speckit\"\n";
const CHANGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const NATIVE_ID: &str = "chg-0123456789abcdef0123456789abcdef";

fn project(rows: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        &format!(
            "[project]\ngroup = \"org.fixture\"\nname = \"alpha\"\nversion = \"1.0.0\"\n{rows}"
        ),
    );
    root
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn native(rel: &str) -> String {
    vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(rel))
}

#[test]
fn an_openspec_change_follows_spec_driven() {
    let root = project(OPENSPEC_ROW);
    write(
        root.path(),
        "openspec/changes/remember-me/proposal.md",
        "# Remember me\n",
    );
    write(
        root.path(),
        "openspec/changes/remember-me/specs/session/spec.md",
        "## ADDED Requirements\n",
    );
    let status = process_status(root.path(), "remember-me").unwrap();
    assert_eq!(
        serde_json::to_string(&status).unwrap(),
        r#"{"protocol":"vibe-process-status/1","change":"remember-me","directory":"openspec/changes/remember-me","dialect":"openspec","edition":"2.2","mount":"openspec","process":"spec-driven","artifacts":[{"id":"proposal","state":"done","skipped":false,"files":["proposal.md"],"missing":[]},{"id":"specs","state":"done","skipped":false,"files":["specs/session/spec.md"],"missing":[]},{"id":"design","state":"ready","skipped":false,"files":[],"missing":[]},{"id":"tasks","state":"waiting","skipped":false,"files":[],"missing":["design"]}]}"#
    );
    assert_eq!(
        render_text(&status),
        r#"process-status: change=remember-me process=spec-driven dialect=openspec artifacts=4
proposal state=done files=1
specs state=done files=1
design state=ready files=0
tasks state=waiting files=0 needs=design
"#
    );
}

fn assert_row(
    row: &ArtifactStatus,
    id: &str,
    state: ArtifactState,
    files: &[&str],
    missing: &[&str],
) {
    assert_eq!(row.id, id);
    assert_eq!(row.state, state);
    assert_eq!(row.files, files);
    assert_eq!(row.missing, missing);
}

#[test]
fn a_native_change_reads_only_its_manifest() {
    use ArtifactState::*;
    let root = project("");
    let rel = native(&format!("changes/{NATIVE_ID}"));
    write(root.path(), &format!("{rel}/change.toml"), CHANGE);
    write(root.path(), &format!("{rel}/intent.md"), "# Intent\n");
    let status = process_status(root.path(), NATIVE_ID).unwrap();
    assert_eq!(
        (
            status.dialect.as_str(),
            status.process.as_ref(),
            status.edition,
            status.mount
        ),
        ("native", "native", None, None)
    );
    assert_eq!(status.directory, rel);
    let [intent, acceptance, delta, work] = &status.artifacts[..] else {
        panic!("expected four native artifacts")
    };
    assert_row(intent, "intent", Done, &["intent.md"], &[]);
    assert_row(acceptance, "acceptance", Ready, &[], &[]);
    assert_row(delta, "delta", Waiting, &[], &["acceptance"]);
    assert_row(work, "work", Waiting, &[], &["acceptance"]);
    write(root.path(), &format!("{rel}/delta.toml"), "schema = 1\n");
    let status = process_status(root.path(), NATIVE_ID).unwrap();
    assert_row(&status.artifacts[2], "delta", Done, &["delta.toml"], &[]);
    write(root.path(), &format!("{rel}/change.toml"), "not toml\n");
    assert!(matches!(
        process_status(root.path(), NATIVE_ID),
        Err(ProcessError::Change(_))
    ));
    write(root.path(), &format!("{rel}/closure.toml"), "");
    assert!(matches!(
        process_status(root.path(), NATIVE_ID),
        Err(ProcessError::NoChange { .. })
    ));
}

#[test]
fn a_speckit_feature_and_openspec_metadata() {
    use ArtifactState::*;
    let kit = project(SPECKIT_ROW);
    write(
        kit.path(),
        "specs/007-remember-me/spec.md",
        "# Feature Specification: Remember me\n",
    );
    write(kit.path(), "specs/007-remember-me/plan.md", "# Plan\n");
    let kit = process_status(kit.path(), "007-remember-me").unwrap();
    assert_eq!(
        (
            kit.dialect.as_str(),
            kit.edition.as_deref(),
            kit.mount.as_deref(),
            kit.directory.as_str(),
            kit.process.as_ref()
        ),
        (
            "speckit",
            Some("1.4"),
            Some("speckit"),
            "specs/007-remember-me",
            "core"
        )
    );
    let [spec, plan, tasks] = &kit.artifacts[..] else {
        panic!("expected three artifacts")
    };
    assert_row(spec, "spec", Done, &["spec.md"], &[]);
    assert_row(plan, "plan", Done, &["plan.md"], &[]);
    assert_row(tasks, "tasks", Ready, &[], &[]);
    let root = project(OPENSPEC_ROW);
    write(root.path(), "openspec/changes/quick-fix/proposal.md", "x\n");
    write(
        root.path(),
        "openspec/changes/quick-fix/.openspec.yaml",
        "schema: spec-driven\nskip_specs: true\n",
    );
    write(
        root.path(),
        "openspec/changes/quick-fix/specs/.draft/spec.md",
        "x\n",
    );
    write(root.path(), "openspec/config.yaml", "schema: 'team-flow'\n");
    let quick = process_status(root.path(), "quick-fix").unwrap();
    assert_eq!(quick.artifacts[1].state, Done);
    assert!(quick.artifacts[1].skipped && quick.artifacts[1].files.is_empty());
    assert_row(&quick.artifacts[3], "tasks", Waiting, &[], &["design"]);
    write(root.path(), "openspec/changes/custom/proposal.md", "x\n");
    write(
        root.path(),
        "openspec/changes/custom/.openspec.yaml",
        "schema: \"my-flow\"\n",
    );
    let custom = process_status(root.path(), "custom").unwrap_err();
    assert!(matches!(custom, ProcessError::UnsupportedSchema { .. }));
    assert!(custom.to_string().starts_with("unsupported-construct: change `custom` uses the OpenSpec schema `my-flow`; only `spec-driven` has a standard process"));
    write(root.path(), "openspec/changes/team/proposal.md", "x\n");
    let team = process_status(root.path(), "team").unwrap_err();
    assert!(team.to_string().starts_with("unsupported-construct: change `team` uses the OpenSpec schema `team-flow`; only `spec-driven` has a standard process"));
}

#[test]
fn selection_refuses_unknown_and_ambiguous_ids() {
    let root = project(&format!("{OPENSPEC_ROW}{SPECKIT_ROW}"));
    write(
        root.path(),
        &native("changes/remember-me/change.toml"),
        "not toml\n",
    );
    write(
        root.path(),
        "openspec/changes/remember-me/proposal.md",
        "x\n",
    );
    write(root.path(), "specs/remember-me/spec.md", "x\n");
    write(
        root.path(),
        "openspec/changes/archive/2026-01-01-old/proposal.md",
        "x\n",
    );
    let ambiguous = process_status(root.path(), "remember-me").unwrap_err();
    assert!(ambiguous.to_string().starts_with("change `remember-me` is ambiguous: native, openspec, speckit; write `native:remember-me` or `<mount>:remember-me`"));
    assert_eq!(
        process_status(root.path(), "openspec:remember-me")
            .unwrap()
            .process,
        "spec-driven"
    );
    assert_eq!(
        process_status(root.path(), "speckit:remember-me")
            .unwrap()
            .process,
        "core"
    );
    assert!(matches!(
        process_status(root.path(), "native:remember-me"),
        Err(ProcessError::Change(_))
    ));
    for id in ["nope", "archive", "../x"] {
        let err = process_status(root.path(), id).unwrap_err();
        assert!(matches!(&err, ProcessError::NoChange {id:given} if given==id));
        assert!(
            err.to_string()
                .starts_with(&format!("no change `{id}` in this project"))
        );
    }
}

#[cfg(unix)]
#[test]
fn artifact_patterns_ignore_hidden_entries_and_symbolic_links() {
    use std::os::unix::fs::symlink;
    let root = project(OPENSPEC_ROW);
    let dir = root.path().join("openspec/changes/test");
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "file.md", "x");
    write(&dir, "specs/.draft/spec.md", "x");
    write(&dir, "specs/z.md", "x");
    write(&dir, "specs/a.md", "x");
    symlink(outside.path().join("file.md"), dir.join("proposal.md")).unwrap();
    symlink(outside.path(), dir.join("specs/linked")).unwrap();
    symlink(outside.path().join("file.md"), dir.join("specs/linked.md")).unwrap();
    let status = process_status(root.path(), "test").unwrap();
    assert_row(
        &status.artifacts[0],
        "proposal",
        ArtifactState::Ready,
        &[],
        &[],
    );
    assert_row(
        &status.artifacts[1],
        "specs",
        ArtifactState::Done,
        &["specs/a.md", "specs/z.md"],
        &[],
    );
    let pattern = FilePattern::Literal("specs/linked/file.md".into());
    assert!(matching_files(&dir, &[pattern]).unwrap().is_empty());
}
