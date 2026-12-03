//! Status fixtures observe only the selected change and its file names.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES");
use super::*;
use std::{fs, path::Path};
const OPENSPEC_ROW: &str = "[[project.sources]]\ndirectory = \"openspec\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"openspec\"\nedition = \"2.2\"\nmount = \"openspec\"\n";
const SPECKIT_ROW: &str = "[[project.sources]]\ndirectory = \".\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"speckit\"\nedition = \"1.4\"\nmount = \"speckit\"\n";
pub(super) const CHANGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
pub(super) const NATIVE_ID: &str = "chg-0123456789abcdef0123456789abcdef";

pub(super) fn project(rows: &str) -> tempfile::TempDir {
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

pub(super) fn native(rel: &str) -> String {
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

const NATIVE_FLOW: &str =
    "schema=1\nname=\"native\"\n[[artifact]]\nid=\"log\"\npatterns=[\"log.md\"]\n";

fn install_flows(root: &Path, names: &[&str]) {
    let mut lock = String::from(
        "[meta]\nschema_version=7\ngenerated_by='fixture'\ngenerated_at='1970-01-01T00:00:00Z'\n",
    );
    for name in names {
        let identity = format!("kind='flow'\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\n");
        lock.push_str(&format!(
            "[[package]]\n{identity}source_url='file:///fixture'\ncontent_hash='sha256:aa'\n"
        ));
        write(
            root,
            &format!("vibevm/vibedeps/org.demo.{name}/1.0.0/vibe.toml"),
            &format!("[package]\n{identity}[[process]]\nname='native'\npath='flows/guide.toml'\n"),
        );
    }
    write(root, "vibe.lock", &lock);
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
fn process_resolution_observes_tiers_and_never_falls_through() {
    use vibe_dialect::diagnostic::{PROCESS_CYCLE, PROCESS_UNKNOWN};
    for (wanted, names) in [
        ("desk.toml", vec!["Desk.toml"]),
        ("café", vec!["cafe\u{301}"]),
        ("desk.toml", vec!["desk.toml", "Desk.toml"]),
    ] {
        let names = names.into_iter().map(String::from).collect::<Vec<_>>();
        assert!(selection::exact_child(&names, wanted).is_err());
    }
    let tmp = project("");
    let root = tmp.path();
    let manifest = native(&format!("changes/{NATIVE_ID}/change.toml"));
    let file = "vibevm/vibespecs/processes/native.toml";
    let status = || process_status(root, NATIVE_ID);
    write(root, &manifest, CHANGE);
    write(root, file, "invalid toml!");
    write(root, "vibe.lock", "invalid lock!");
    assert_eq!(status().unwrap().artifacts.len(), 4);
    let explicit = |name| write(root, &manifest, &format!("{CHANGE}\nprocess='{name}'\n"));
    explicit("native");
    assert!(matches!(status(), Err(ProcessError::Definition(_))));
    write(root, file, NATIVE_FLOW);
    let log_path = root.join(&manifest).with_file_name("log.md");
    fs::write(&log_path, [0xff]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&log_path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let artifacts = status().unwrap().artifacts;
    assert_eq!(artifacts.len(), 1);
    assert_row(&artifacts[0], "log", ArtifactState::Done, &["log.md"], &[]);

    write(root, file, &format!("{NATIVE_FLOW}needs=['log']\n"));
    let cycle = status().unwrap_err();
    assert!(
        matches!(&cycle, ProcessError::Definition(error) if error.code == PROCESS_CYCLE && error.field == "log")
    );
    let diagnostic = cycle.to_string();
    assert_eq!(diagnostic.split_once(':').unwrap().0, PROCESS_CYCLE);
    assert_eq!(diagnostic.matches("log").count(), 1);
    assert_eq!(diagnostic.matches("violates REQ").count(), 1);
    explicit("../native");
    assert!(
        matches!(status(), Err(ProcessError::Definition(error)) if error.code == "syntax" && error.field == "name")
    );
    explicit("native");

    let file = root.join(file);
    fs::remove_file(&file).unwrap();
    assert!(matches!(status(), Err(ProcessError::Project { .. }))); // invalid lock
    let package_file = "vibevm/vibedeps/org.demo.starter/1.0.0/flows/guide.toml";
    install_flows(root, &["starter"]);
    assert!(
        matches!(status(), Err(ProcessError::Project { reason }) if reason.contains("flows/guide.toml"))
    );
    write(
        root,
        package_file,
        &NATIVE_FLOW.replace("id=\"log\"", "id=\"guide\""),
    );
    assert_eq!(status().unwrap().artifacts[0].id, "guide");
    fs::create_dir(&file).unwrap();
    assert!(matches!(status(), Err(ProcessError::Project { .. })));
    fs::remove_dir(&file).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join(package_file), &file).unwrap();
        assert!(matches!(status(), Err(ProcessError::Project { .. })));
        fs::remove_file(&file).unwrap();
    }

    // Create only the alias spelling, so the oracle also works on folding filesystems.
    let parent = file.parent().unwrap();
    fs::remove_dir(parent).unwrap();
    let alias = parent.with_file_name("Processes");
    fs::create_dir(&alias).unwrap();
    assert!(
        matches!(status(), Err(ProcessError::Project { reason }) if reason.contains("aliases"))
    );
    fs::remove_dir(alias).unwrap();
    write(root, "vibevm/vibespecs/processes/Native.toml", NATIVE_FLOW);
    assert!(
        matches!(status(), Err(ProcessError::Project { reason }) if reason.contains("aliases"))
    );
    fs::remove_file(file.with_file_name("Native.toml")).unwrap();
    let guide = root.join(package_file);
    fs::remove_file(&guide).unwrap();
    let flows = guide.parent().unwrap();
    fs::remove_dir(flows).unwrap();
    let alias = flows.with_file_name("Flows");
    fs::create_dir(&alias).unwrap();
    assert!(
        matches!(status(), Err(ProcessError::Project { reason }) if reason.contains("aliases"))
    );
    fs::remove_dir(alias).unwrap();
    fs::create_dir(flows).unwrap();
    fs::write(guide.with_file_name("Guide.toml"), NATIVE_FLOW).unwrap();
    assert!(
        matches!(status(), Err(ProcessError::Project { reason }) if reason.contains("aliases"))
    );

    install_flows(root, &["starter", "another"]);
    let duplicate = status().unwrap_err();
    assert!(
        matches!(&duplicate, ProcessError::Unknown { change, name, matches } if change == NATIVE_ID && name == "native" && matches == &["org.demo/another", "org.demo/starter"])
    );
    let diagnostic = duplicate.to_string();
    assert_eq!(diagnostic.split_once(':').unwrap().0, PROCESS_UNKNOWN);
    assert_eq!(diagnostic.matches("violates REQ").count(), 1);
    assert!(diagnostic.contains("[\"org.demo/another\", \"org.demo/starter\"]"));
    fs::remove_file(root.join("vibe.lock")).unwrap();
    assert_eq!(status().unwrap().artifacts.len(), 4);
    explicit("core");
    assert!(
        matches!(status(), Err(ProcessError::Unknown { name, matches, .. }) if name == "core" && matches.is_empty())
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
fn process_resolution_observes_tiers_and_never_falls_through_for_openspec() {
    let tmp = project(&format!("process='spec-driven'\n{OPENSPEC_ROW}"));
    let root = tmp.path();
    let file = "vibevm/vibespecs/processes/spec-driven.toml";
    write(
        root,
        file,
        &NATIVE_FLOW
            .replace("native", "spec-driven")
            .replace("log", "specs"),
    );
    let metadata = "openspec/changes/quick/.openspec.yaml";
    write(root, metadata, "schema: spec-driven\nskip_specs: true\n");
    let status = process_status(root, "quick").unwrap();
    assert_row(
        &status.artifacts[0],
        "specs",
        ArtifactState::Ready,
        &[],
        &[],
    );
    assert!(!status.artifacts[0].skipped);
    write(root, metadata, "schema: other\n");
    assert!(matches!(
        process_status(root, "quick"),
        Err(ProcessError::UnsupportedSchema { .. })
    ));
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
    let project = Project::open(root.path()).unwrap();
    let held = project
        .dir(&["openspec", "changes", "test"], false)
        .unwrap();
    assert!(
        matching_files(&project, &held, &[pattern])
            .unwrap()
            .is_empty()
    );
}

const DESK: &str = r#"schema=1
name="desk"
[[artifact]]
id="task"
patterns=["tasks.md"]
needs=["design","specs"]
[[artifact]]
id="specs"
patterns=["specs/**/*.md"]
[[artifact]]
id="design"
patterns=["design.md"]
"#;
const DESK_PATH: &str = "vibevm/vibespecs/processes/desk.toml";

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
fn gate_files_distinguish_absence_and_refusal() {
    use vibe_dialect::process::gates::{GateDef, GateKind, GateStatus::*};
    let tmp = tempfile::tempdir().unwrap();
    let change = tmp.path().join("changes/sample");
    write(&change, "accept/b.md", "real body");
    write(&change, "accept/a.md", "# Heading");
    write(&change, "review/r.md", "ok");
    let project = Project::open(tmp.path()).unwrap();
    let dir = project.dir(&["changes", "sample"], false).unwrap();
    let definition = DESK.replace("specs/**/*.md", "accept/**/*.md");
    let process = vibe_dialect::process::authored::parse("desk", &definition, None).unwrap();
    let snapshot = artifacts(&project, &dir, &process, false).unwrap();
    let run = |kind| {
        let gate = GateDef {
            id: "check".into(),
            kind,
        };
        gate_files::file_gate(&project, &dir, &gate, &snapshot, &process)
    };
    let content = |id: &'static str| {
        run(GateKind::NonEmptyArtifact {
            artifact: id.into(),
        })
    };
    let review = |base: &str| {
        run(GateKind::ReviewRecorded {
            pattern: FilePattern::Tree {
                directory: base.into(),
                extension: "md".into(),
            },
        })
        .unwrap()
        .unwrap()
    };
    let checked = content("specs").unwrap().unwrap();
    assert_eq!(checked.status, Unsatisfied);
    assert_eq!(checked.detail, "artifact specs: accept/a.md");
    assert_eq!(content("design").unwrap().unwrap().status, NotApplicable);
    assert_eq!(review("review").detail, "matched: review/r.md");
    assert_eq!(review("review").status, Satisfied);
    assert_eq!(review("review/base").status, Unsatisfied);
    write(&change, "accept/c.md", "new");
    assert!(content("specs").is_err());
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-STATES")]
fn authored_forward_needs_use_complete_presence_snapshot() {
    use ArtifactState::*;
    let tmp = project(&format!("process='desk'\n{OPENSPEC_ROW}"));
    let root = tmp.path();
    let dir = root.join("openspec/changes/quick-fix");
    write(root, DESK_PATH, DESK);
    write(&dir, ".openspec.yaml", "skip_specs: true\n");
    write(&dir, "specs/.draft/hidden.md", "");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = root.join("elsewhere");
        write(&outside, "body.md", "");
        symlink(&outside, dir.join("specs/unrelated")).unwrap();
        symlink(outside.join("body.md"), dir.join("specs/match.md")).unwrap();
    }
    let rows = || {
        let status = process_status(root, "quick-fix").unwrap();
        assert_eq!(status.process, "desk");
        assert_eq!(status.artifacts.len(), 3);
        assert!(status.artifacts.iter().all(|row| !row.skipped));
        status.artifacts
    };
    let initial = rows();
    assert_row(&initial[0], "task", Waiting, &[], &["specs", "design"]);
    assert_row(&initial[1], "specs", Ready, &[], &[]);
    assert_row(&initial[2], "design", Ready, &[], &[]);
    write(&dir, "design.md", "");
    assert_row(&rows()[0], "task", Waiting, &[], &["specs"]);
    write(&dir, "specs/session/body.md", "");
    let ready = rows();
    assert_row(&ready[0], "task", Ready, &[], &[]);
    assert_row(&ready[1], "specs", Done, &["specs/session/body.md"], &[]);
    write(&dir, "tasks.md", "");
    fs::remove_file(dir.join("design.md")).unwrap();
    fs::remove_file(dir.join("specs/session/body.md")).unwrap();
    assert_row(&rows()[0], "task", Done, &["tasks.md"], &[]);
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS")]
fn authored_forward_needs_use_complete_presence_snapshot_for_native_roles() {
    let tmp = project("process='desk'\n");
    let root = tmp.path();
    let dir = root.join(native(&format!("changes/{NATIVE_ID}")));
    write(
        &dir,
        "change.toml",
        &CHANGE.replace("intent.md", "brief/custom.md"),
    );
    write(
        root,
        DESK_PATH,
        &DESK.replace("patterns=[\"tasks.md\"]", "role='intent'"),
    );
    write(&dir, "intent.md", "");
    let row = || process_status(root, NATIVE_ID).unwrap().artifacts.remove(0);
    assert_row(
        &row(),
        "task",
        ArtifactState::Waiting,
        &[],
        &["specs", "design"],
    );
    write(&dir, "brief/custom.md", "");
    assert_row(
        &row(),
        "task",
        ArtifactState::Done,
        &["brief/custom.md"],
        &[],
    );
}

#[cfg(unix)]
#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS")]
fn authored_forward_needs_use_complete_presence_snapshot_refuses_classifier_errors() {
    let tmp = project(&format!("process='desk'\n{OPENSPEC_ROW}"));
    let root = tmp.path();
    write(
        root,
        "openspec/changes/quick-fix/.openspec.yaml",
        "skip_specs: true\n",
    );
    // A valid literal too long for a filesystem component makes metadata fail even as root.
    let long = "a".repeat(8192);
    write(root, DESK_PATH, &DESK.replace("tasks.md", &long));
    assert!(
        matches!(process_status(root, "quick-fix"), Err(ProcessError::Project {reason}) if reason.contains("inspecting child") && reason.contains(&long))
    );
}
