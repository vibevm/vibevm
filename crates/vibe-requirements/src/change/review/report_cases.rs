specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT");

use super::*;
use crate::change::{
    documents_cases::{ADDR, ID, SESSION, project as fixture},
    model::find_section,
};
use crate::coverage::provider::{MapObservation, MapState};
use std::{cell::Cell, collections::BTreeSet, fs, path::Path, process::Command};
use vibe_workspace::Workspace;

struct Map<'a> {
    root: &'a Path,
    calls: Cell<usize>,
    head: String,
}
impl TraceCoverageProvider for Map<'_> {
    fn snapshot(&self, root: &Path) -> Result<MapObservation, CoverageError> {
        assert_eq!(root, self.root);
        self.calls.set(self.calls.get() + 1);
        Ok(MapObservation {
            head: Some(self.head.clone()),
            state: MapState::Clean,
            addresses: Default::default(),
            items: vec![],
            edges: vec![],
        })
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn commit(repo: &Path) -> String {
    git(repo, &["add", "."]);
    git(
        repo,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "snapshot"],
    );
    git(repo, &["rev-parse", "HEAD"])
}

fn assert_keys(value: &impl Serialize, keys: &[&str]) {
    let wire = serde_json::to_string(value).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(parsed.as_object().unwrap().len(), keys.len());
    let mut remaining = wire.as_str();
    for key in keys {
        assert!(parsed.get(key).is_some(), "{key}");
        remaining = remaining.split_once(&format!("\"{key}\":")).unwrap().1;
    }
}

#[rustfmt::skip]
const REPORT_KEYS: &[&str] = &["protocol","change","target_ref","target_oid","aggregate_freshness","writable_preview","operations","affected_addresses","new_addresses","would_drop","open_questions","coverage","coverage_snapshot","diagnostics"];
#[rustfmt::skip]
const OP_KEYS: &[&str] = &["id","class","target","parent","old_parent","rename_target","freshness","outcome","code","base_pin","current_digest","planned_digest","diff_mode","pinned_base_status","before_text","after_text","pinned_base_text","unified_diff"];
const TODAY: &str = "2026-12-03";
fn op(n: u8, class: &str, target: &str, fields: &str) -> String {
    format!("[[operation]]\nid='op-{n}'\nclass='{class}'\ntarget='@#{target}'\n{fields}\n")
        .replace('@', ADDR)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT")]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS"
)]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD")]
fn review_report_projects_one_fold_and_joins_its_exact_sets() {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    let pin = |id| {
        format!(
            "base='{}'",
            unit_digest(find_section(&doc.sections, id).unwrap())
        )
    };
    let delta = String::from("schema=1\n")
        + &op(1, "rename", "LOGOUT", &(pin("LOGOUT") + "\nto_key='EXIT'"))
        + &op(
            2,
            "remove",
            "LEGACY-GRACE",
            &(pin("LEGACY-GRACE") + "\nheir='@#EXIT'"),
        )
        + &op(
            3,
            "move",
            "IDLE-TIMEOUT",
            &(pin("IDLE-TIMEOUT") + "\nparent='@'"),
        )
        + &op(
            4,
            "add",
            "NEW",
            "base='absent'\nparent='@#IDLE-TIMEOUT'\npayload='payload/op-4.xml'",
        )
        + &op(5, "move", "MISSING", "parent='@'")
        + &op(6, "remove", "GONE", "")
        + &op(
            7,
            "replace",
            "REQUIREMENTS",
            &(pin("REQUIREMENTS") + "\npayload='payload/op-7.xml'"),
        );
    let payload = r#"<spec xmlns="https://vibevm.org/spec/1"><NEW title="New" kind="req" key="New"><p>New.</p></NEW></spec>"#;
    let drops =
        r#"<spec xmlns="https://vibevm.org/spec/1"><REQUIREMENTS title="Requirements"/></spec>"#;
    let initial = fixture(
        &delta,
        &[("op-4.xml", payload), ("op-7.xml", drops)],
        SESSION,
    );
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    let node = repo.join("nested");
    fs::rename(initial.path(), &node).unwrap();
    let specs = node.join(vibe_core::layout::current_specs_root());
    let session = specs.join("common/SESSION.xml");
    fs::remove_file(&session).unwrap();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "Fixture"]);
    git(repo, &["config", "user.email", "test@example.invalid"]);
    let missing = commit(repo);
    fs::write(&session, SESSION).unwrap();
    let head = commit(repo);
    let index = fs::read(repo.join(".git/index")).unwrap();
    let selected = Workspace::discover_selected(&node).unwrap();
    let map = Map {
        root: &node,
        calls: Cell::new(0),
        head: head.clone(),
    };
    let id = format!("native:{ID}");
    let review =
        |reference, coverage| review_change(&selected, &id, reference, coverage, TODAY, &map);
    let held = evaluate(&selected, &id, Some("HEAD"), TODAY).unwrap();
    let fold = held.evaluation.clone();
    let report = project(&selected, held, true, &map).unwrap();
    assert_keys(&report, REPORT_KEYS);
    assert_eq!(report.protocol, "vibe-change-review/1");
    assert_eq!(report.change, ID);
    assert_eq!(report.target_ref, "HEAD");
    assert_eq!(report.target_oid, Some(head));
    assert_eq!(report.aggregate_freshness, fold.plan.freshness);
    assert_eq!(report.writable_preview, fold.writable_preview);
    assert!(!report.would_drop.is_empty());
    assert_eq!(report.would_drop, fold.plan.would_drop);
    assert_eq!(report.diagnostics, fold.plan.diagnostics);
    assert_eq!(report.affected_addresses, fold.affected_addresses);
    assert_eq!(report.new_addresses, fold.new_addresses);
    let expected: BTreeSet<_> = fold
        .affected_addresses
        .iter()
        .chain(&fold.new_addresses)
        .collect();
    let covered: Vec<_> = report
        .coverage
        .as_ref()
        .unwrap()
        .iter()
        .map(|r| &r.address)
        .collect();
    assert_eq!(covered, expected.into_iter().collect::<Vec<_>>());
    assert_eq!(
        report.coverage_snapshot.as_ref().unwrap().evidence_policy,
        "suppressed-replay"
    );
    assert_eq!(map.calls.get(), 1);
    assert_eq!(report.operations.len(), fold.plan.operations.len());
    for (row, planned) in report.operations.iter().zip(&fold.plan.operations) {
        assert_keys(row, OP_KEYS);
        assert_eq!(row.id, planned.id);
        assert_eq!(row.outcome, planned.outcome);
        assert_eq!(row.code.as_deref(), planned.code);
        assert_eq!(row.freshness, planned.freshness);
        let view = fold.operation_view(&row.id).unwrap();
        assert_eq!(row.before_text, view.before.as_ref().map(section_xml));
        assert_eq!(row.after_text, view.after.as_ref().map(section_xml));
        assert_eq!(row.current_digest, view.before.as_ref().map(unit_digest));
        assert_eq!(row.planned_digest, view.after.as_ref().map(unit_digest));
    }
    let row = |id| report.operations.iter().find(|r| r.id == id).unwrap();
    assert_eq!(row("op-1").rename_target.as_deref(), Some("EXIT"));
    assert!(
        row("op-1")
            .after_text
            .as_ref()
            .unwrap()
            .starts_with("<EXIT ")
    );
    let void = row("op-2").after_text.as_ref().unwrap();
    assert!(void.contains("state=\"void\"") && void.contains(&format!("{ADDR}#EXIT")));
    assert_eq!(row("op-3").old_parent, Some(format!("{ADDR}#REQUIREMENTS")));
    assert_eq!(row("op-3").parent.as_deref(), Some(ADDR));
    assert_eq!(row("op-3").unified_diff.as_deref(), Some(""));
    assert_eq!(row("op-4").diff_mode, "absent");
    assert!(row("op-4").after_text.is_some());
    assert_eq!(row("op-5").outcome, OperationOutcome::Refused);
    assert_eq!(row("op-5").unified_diff, None);
    assert_eq!(row("op-6").outcome, OperationOutcome::AlreadyApplied);
    assert_eq!(row("op-6").current_digest, None);
    let plain = serde_json::to_value(review(None, false).unwrap()).unwrap();
    assert!(plain["coverage"].is_null() && plain["coverage_snapshot"].is_null());
    let replay = review(Some(&missing), false).unwrap();
    let renamed = &replay.operations[0];
    assert_eq!(renamed.diff_mode, "absent");
    assert_eq!(renamed.pinned_base_status.as_deref(), Some("resolved-git"));
    assert_eq!(
        renamed.pinned_base_text,
        Some(section_xml(find_section(&doc.sections, "LOGOUT").unwrap()))
    );
    assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
    assert!(git(repo, &["status", "--porcelain"]).is_empty());
    fs::write(
        &session,
        vibe_specdoc::to_xml(&fold.documents["common/SESSION"]),
    )
    .unwrap();
    let again = review(None, false).unwrap();
    for row in &again.operations[..2] {
        assert_eq!(row.outcome, OperationOutcome::AlreadyApplied);
        assert_eq!(row.before_text, row.after_text);
        assert_eq!(
            row.after_text,
            report
                .operations
                .iter()
                .find(|r| r.id == row.id)
                .unwrap()
                .after_text
        );
    }
    let manifest = specs.join("changes").join(ID).join("change.toml");
    let malformed = fs::read_to_string(&manifest).unwrap() + "\n[[metadata.questions]]\nid='q-1'\n";
    fs::write(manifest, malformed).unwrap();
    assert!(matches!(
        review(None, true),
        Err(ReviewError::QuestionMetadata(_))
    ));
    assert_eq!(map.calls.get(), 1);
}
