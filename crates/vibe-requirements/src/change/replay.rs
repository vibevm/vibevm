//! Read-only access to the local Git objects selected for change replay.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS");

mod git_tree;
mod layout;
#[cfg(test)]
mod layout_tests;
pub use super::check::check_against;
pub use git_tree::{GitBlob, GitTree};
pub use layout::{FrozenBaseline, baseline};

use super::ModelError;

/// Refusal to resolve a target, map its files, or read change inputs.
#[derive(Debug, thiserror::Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
pub enum ReplayError {
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF: replay-target-not-found: replay target {0} not found in this repository ; fix: name a locally available commit"
    )]
    MissingRef(String),
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS: invalid replay tree at {0} ; fix: use a commit with an unambiguous, portable regular file at the requested path"
    )]
    InvalidTree(String),
    #[error(
        "unsupported-construct: replay requires a native change: {0} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-COMMAND ; fix: name a native change)"
    )]
    UnsupportedDialect(String),
    #[error(
        "{}: {} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD ; fix: {})",
        .0.code, .0.message, .0.fix.as_deref().unwrap_or("use a supported dialect and edition for the change")
    )]
    Stopped(Box<vibe_dialect::Diagnostic>),
    #[error(transparent)]
    Model(#[from] ModelError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path, process::Command};

    pub(super) fn git(root: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    }

    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES"
    )]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
    fn replay_holds_closed_change_and_uncommitted_payload() {
        use crate::change::{
            BasePin, ModelError, OperationOutcome, dialect_change_cases as dialect,
            documents_cases::{ADDR, SESSION, project},
            evaluation::{EvaluationSource, evaluate},
            model::NATIVE_ENUMERATIONS,
        };
        use vibe_workspace::Workspace;
        let id = "chg-0123456789abcdef0123456789abcdef";
        let retired = "schema = 1\n";
        let pin = "absent";
        let delta = format!(
            "schema=1\n[[operation]]\nid='op-1'\nclass='add'\ntarget='{ADDR}#NEW'\nparent='{ADDR}#REQUIREMENTS'\nbase='{pin}'\npayload='payload/op-1.xml'\n"
        );
        let payload = "<spec xmlns=\"https://vibevm.org/spec/1\"><NEW title=\"New\" kind=\"req\" key=\"New\"><p>local-only</p></NEW></spec>";
        let fixture = project(&delta, &[("op-1.xml", payload)], SESSION);
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path().join("project");
        fs::rename(fixture.path(), &root).unwrap();
        let specs = root.join(vibe_core::layout::current_specs_root());
        let change = specs.join("changes").join(id);
        let closure = change.join("closure.toml");
        let session = specs.join("common/SESSION.xml");
        git(repo.path(), &["init", "-q", "-b", "main"]);
        git(
            repo.path(),
            &[
                "add",
                "project/vibe.toml",
                "project/vibevm/vibespecs/common",
            ],
        );
        git(
            repo.path(),
            &[
                "-c",
                "user.name=Replay",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "baseline",
            ],
        );
        let head = git(repo.path(), &["rev-parse", "HEAD"]);
        fs::write(&closure, retired).unwrap();
        for name in ["malformed", "chg-00000000000000000000000000000000"] {
            let dir = specs.join("changes").join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("change.toml"), "[").unwrap();
            fs::write(dir.join("closure.toml"), retired).unwrap();
        }
        let selected = Workspace::discover_selected(&root).unwrap();
        let run = |name, reference| evaluate(&selected, name, reference, "2026-12-03");
        let native = format!("native:{id}");
        let before = snapshot(repo.path());
        for name in [id, &native] {
            assert!(matches!(
                run(name, None),
                Err(ReplayError::Model(ModelError::NoChange { .. }))
            ));
        }
        let held = run(&native, Some("main")).unwrap();
        assert_eq!(snapshot(repo.path()), before);
        fs::write(
            change.join("payload/op-1.xml"),
            payload.replace("local-only", "newer"),
        )
        .unwrap();
        let EvaluationSource::Native(model) = held.source else {
            panic!("expected native input")
        };
        assert_eq!(model.operations[0].base, BasePin::Absent);
        assert_eq!(model.delta_text.as_deref(), Some(delta.as_str()));
        assert_eq!(model.payload[0].bytes, payload.as_bytes());
        assert_eq!(
            held.evaluation.plan.operations[0].outcome,
            OperationOutcome::Apply
        );
        assert!(
            vibe_specdoc::to_xml(&held.evaluation.documents["common/SESSION"])
                .contains("local-only")
        );
        assert_eq!(held.target_ref, "main");
        assert_eq!(held.target_oid, Some(head));
        let candidates = &held.native_candidates["common/SESSION"];
        assert_eq!(
            candidates,
            &[
                "project/vibevm/vibespecs/common/SESSION.md",
                "project/vibevm/vibespecs/common/SESSION.xml"
            ]
        );
        fs::remove_file(&closure).unwrap();
        fs::remove_file(&session).unwrap();
        let missing = run(id, None).unwrap();
        assert!(missing.baseline.documents.is_empty());
        assert_eq!(&missing.native_candidates["common/SESSION"], candidates);
        assert_eq!(
            missing.evaluation.plan.operations[0].outcome,
            OperationOutcome::Refused
        );
        fs::write(&session, SESSION).unwrap();
        let manifest = dialect::MANIFEST
            .replace("org.acme", "org.fixture")
            .replace("\"auth\"", "\"alpha\"");
        fs::write(root.join("vibe.toml"), manifest).unwrap();
        dialect::write(
            &root,
            &format!("openspec/changes/{id}/specs/session/spec.md"),
            dialect::REMEMBER,
        );
        dialect::write(&root, "openspec/specs/session/spec.md", dialect::SESSION);
        let selected = Workspace::discover_selected(&root).unwrap();
        let run = |name, reference| evaluate(&selected, name, reference, "2026-12-03");
        let other = format!("openspec:{id}");
        for closed in [false, true] {
            if closed {
                fs::write(&closure, retired).unwrap();
            }
            let before = snapshot(repo.path());
            assert!(matches!(
                run(id, Some("main")),
                Err(ReplayError::Model(ModelError::AmbiguousChange { .. }))
            ));
            assert!(matches!(
                run(&native, Some("main")).unwrap().source,
                EvaluationSource::Native(_)
            ));
            assert!(matches!(
                run(&other, Some("main")),
                Err(ReplayError::UnsupportedDialect(_))
            ));
            let dialect = run(&other, None).unwrap();
            assert!(matches!(dialect.source, EvaluationSource::Dialect { .. }));
            assert!(!dialect.evaluation.plan.operations.is_empty());
            if closed {
                assert!(matches!(
                    run(&native, None),
                    Err(ReplayError::Model(ModelError::NoChange { .. }))
                ));
                assert!(matches!(
                    run(id, None).unwrap().source,
                    EvaluationSource::Dialect { .. }
                ));
            } else {
                assert!(matches!(
                    run(&native, None).unwrap().source,
                    EvaluationSource::Native(_)
                ));
                assert!(matches!(
                    run(id, None),
                    Err(ReplayError::Model(ModelError::AmbiguousChange { .. }))
                ));
            }
            assert_eq!(snapshot(repo.path()), before);
        }
        fs::remove_file(&closure).unwrap();
        fs::create_dir(&closure).unwrap();
        assert!(matches!(
            run(id, None),
            Err(ReplayError::Model(ModelError::Unavailable(_)))
        ));
        fs::remove_file(change.join("change.toml")).unwrap();
        assert!(matches!(
            run(id, Some("main")),
            Err(ReplayError::UnsupportedDialect(_))
        ));
        dialect::write(&root, "specs/007-remember-me/spec.md", dialect::FEATURE);
        assert!(
            matches!(run("speckit:007-remember-me", None), Err(ReplayError::Stopped(diagnostic)) if diagnostic.code == vibe_dialect::diagnostic::UNSUPPORTED_TARGET_FORMAT)
        );
        assert_eq!(NATIVE_ENUMERATIONS.get(), 0);
    }

    fn snapshot(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut files = std::collections::BTreeMap::new();
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.insert(path.clone(), vec![]);
                files.extend(snapshot(&path));
            } else {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
        files
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
    fn replay_tree_is_frozen_at_resolution() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let prefix = "vibevm/vibespecs";
        let ledger = "vibevm/vibespecs/ledger.xml";
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.name", "Replay Fixture"]);
        git(root, &["config", "user.email", "fixture@example.invalid"]);
        fs::create_dir_all(root.join(prefix)).unwrap();
        fs::write(root.join(ledger), b"first").unwrap();
        fs::write(root.join("vibevm/vibespecs-sibling"), b"outside").unwrap();
        git(root, &["add", "."]);
        git(
            root,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "first"],
        );
        let first = git(root, &["rev-parse", "HEAD"]);
        let blob = git(root, &["rev-parse", &format!("HEAD:{ledger}")]);
        let index = || fs::read(root.join(".git/index")).unwrap();
        let first_index = index();
        let tree = GitTree::freeze(root, "main").unwrap();
        assert_eq!(first_index, index());

        fs::write(root.join(ledger), b"second").unwrap();
        git(root, &["add", "."]);
        git(
            root,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "second"],
        );
        let second = git(root, &["rev-parse", "HEAD"]);
        assert_ne!(first, second);
        let second_index = index();
        assert_eq!(tree.display_ref(), "main");
        assert_eq!(tree.oid(), first);
        let entries: Vec<_> = tree.entries_under(prefix).unwrap().collect();
        let entry = tree.entry(ledger).unwrap().unwrap();
        assert_eq!(entries, [(ledger, entry)]);
        assert_eq!(
            (entry.mode(), entry.object_type(), entry.oid()),
            ("100644", "blob", blob.as_str())
        );
        assert_eq!(tree.bytes(ledger).unwrap().as_deref(), Some(&b"first"[..]));
        fs::write(root.join("absent"), b"untracked").unwrap();
        assert_eq!(tree.bytes("absent").unwrap(), None);
        for reference in ["does-not-exist", &blob] {
            let err = GitTree::freeze(root, reference).unwrap_err();
            assert!(err.to_string().contains(&format!(
                "replay-target-not-found: replay target {reference} not found in this repository"
            )));
            assert!(matches!(err, ReplayError::MissingRef(r) if r == reference));
        }
        assert_eq!(index(), second_index);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), second);
        assert_eq!(fs::read(root.join(ledger)).unwrap(), b"second");
    }
}
