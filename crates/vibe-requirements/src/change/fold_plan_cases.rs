//! Fold order, freshness and target decisions before any documents are changed.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS");
use super::documents_cases::{ADDR, ID, SESSION, load, project};
use super::freshness_cases::{ADD_LOGOUT, REPLACE_15};
use super::*;
use vibe_dialect::Severity;

fn plan(delta: &str, payloads: &[(&str, &str)], allow_unpinned: bool) -> FoldPlan {
    let (model, docs) = load(&project(delta, payloads, SESSION));
    plan_fold(&model, &docs, allow_unpinned).plan
}
fn digest(id: &str) -> String {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    vibe_specdoc::unit_digest(super::model::find_section(&doc.sections, id).unwrap())
}
fn op(id: &str, class: &str, target: &str, fields: &str) -> String {
    format!("\n[[operation]]\nid='{id}'\nclass='{class}'\ntarget='{ADDR}#{target}'\n{fields}\n")
}
fn delta(ops: &[String]) -> String {
    format!("schema=1\n{}", ops.concat())
}
fn parent(id: &str) -> String {
    format!("parent='{ADDR}#{id}'")
}
fn remember_me() -> String {
    ADD_LOGOUT
        .replace("LOGOUT", "REMEMBER-ME")
        .replace("Logout", "Remember me")
}
fn row<'a>(plan: &'a FoldPlan, id: &str) -> &'a PlannedOperation {
    plan.operations.iter().find(|row| row.id == id).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-ORDER")]
fn fold_orders_operations_by_class_then_id() {
    let delta = delta(&[
        op(
            "op-a",
            "add",
            "REMEMBER-ME",
            &format!("{}\npayload='payload/op-a.xml'", parent("REQUIREMENTS")),
        ),
        op(
            "op-b",
            "move",
            "SESSION-ENDS-WHEN-IDLE",
            &parent("LEGACY-GRACE"),
        ),
        op(
            "op-c",
            "retext",
            "LEGACY-GRACE",
            "payload='payload/op-c.xml'",
        ),
        op(
            "op-d",
            "replace",
            "IDLE-TIMEOUT",
            "payload='payload/op-d.xml'",
        ),
        op("op-e", "remove", "GONE", ""),
        op("op-f", "rename", "LOGOUT", "to_key='EXPLICIT-LOGOUT'"),
    ]);
    let p = plan(
        &delta,
        &[
            ("op-a.xml", &remember_me()),
            ("op-c.xml", &ADD_LOGOUT.replace("LOGOUT", "LEGACY-GRACE")),
            ("op-d.xml", REPLACE_15),
        ],
        true,
    );
    assert_eq!(
        p.operations
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["op-f", "op-e", "op-c", "op-d", "op-b", "op-a"]
    );
    assert_eq!(p.protocol, "vibe-fold-plan/1");
    assert_eq!(p.change, ID);
    for r in &p.operations {
        assert_eq!(
            (r.outcome, r.code),
            (
                if r.id == "op-e" {
                    OperationOutcome::AlreadyApplied
                } else {
                    OperationOutcome::Apply
                },
                None
            )
        );
    }
    assert_eq!(p.diagnostics.len(), 1);
    let diag = &p.diagnostics[0];
    assert_eq!(diag.severity, Severity::Info);
    assert_eq!(diag.code, "already-applied");
    assert_eq!(diag.address, Some(format!("{ADDR}#GONE")));
    assert_eq!(
        row(&p, "op-f").renamed_to,
        Some(format!("{ADDR}#EXPLICIT-LOGOUT"))
    );
    let json = serde_json::to_value(&p.operations[0]).unwrap();
    let mut keys: Vec<_> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "base",
            "class",
            "code",
            "current",
            "freshness",
            "id",
            "outcome",
            "parent",
            "planned",
            "renamed_to",
            "target"
        ]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-FRESHNESS-GATE")]
fn stale_and_unpinned_operations_are_refused() {
    let base = format!("sha256:{}", "a".repeat(64));
    let delta = delta(&[
        op(
            "op-1",
            "replace",
            "IDLE-TIMEOUT",
            &format!("base='{base}'\npayload='payload/op-1.xml'"),
        ),
        op("op-2", "remove", "LEGACY-GRACE", ""),
    ]);
    let payloads = [("op-1.xml", REPLACE_15)];
    let p = plan(&delta, &payloads, false);
    let stale = row(&p, "op-1");
    assert_eq!(
        (stale.outcome, stale.code),
        (OperationOutcome::Refused, Some("stale-base"))
    );
    assert_eq!(stale.base.as_deref(), Some(base.as_str()));
    assert_eq!(stale.current, digest("IDLE-TIMEOUT"));
    let unpinned = row(&p, "op-2");
    assert_eq!(
        (unpinned.outcome, unpinned.code),
        (OperationOutcome::Refused, Some("unpinned-base"))
    );
    assert!(p.refused());
    assert_eq!(p.freshness, Freshness::Stale);
    assert_eq!(p.diagnostics.len(), 2);
    assert_eq!(p.diagnostics[0].code, "unpinned-base");
    assert_eq!(
        p.diagnostics[0].address,
        Some(format!("{ADDR}#LEGACY-GRACE"))
    );
    assert_eq!(p.diagnostics[1],vibe_dialect::Diagnostic{severity:Severity::Error,code:"stale-base",message:"the unit changed after this operation was pinned".into(),file:Some("vibevm/vibespecs/common/SESSION.xml".into()),start_line:None,end_line:None,address:Some(format!("{ADDR}#IDLE-TIMEOUT")),fix:Some("read the unit as it is now, correct the payload, then run vibe change pin --refresh".into())});
    let allowed = plan(&delta, &payloads, true);
    let r = row(&allowed, "op-2");
    assert_eq!((r.outcome, r.code), (OperationOutcome::Apply, None));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE")]
fn target_state_refusals_carry_their_codes() {
    let delta = delta(&[
        op(
            "op-1",
            "add",
            "LOGOUT",
            &format!("{}\npayload='payload/op-1.xml'", parent("REQUIREMENTS")),
        ),
        op("op-2", "replace", "NOWHERE", "payload='payload/op-2.xml'"),
        op("op-3", "rename", "LEGACY-GRACE", "to_key='9bad'"),
        op("op-4", "rename", "IDLE-TIMEOUT", "to_key='REQUIREMENTS'"),
        op("op-5", "move", "ACTIVE-SESSION-IS-KEPT", &parent("NOWHERE")),
        op(
            "op-6",
            "add",
            "REMEMBER-ME",
            &format!("{}\npayload='payload/op-6.xml'", parent("NOWHERE")),
        ),
    ]);
    let changed = ADD_LOGOUT.replace("on request", "immediately on request");
    let nowhere = REPLACE_15.replace("IDLE-TIMEOUT", "NOWHERE");
    let remember = remember_me();
    let mut payloads = [
        ("op-1.xml", changed.as_str()),
        ("op-2.xml", nowhere.as_str()),
        ("op-6.xml", remember.as_str()),
    ];
    let p = plan(&delta, &payloads, true);
    assert_eq!(p.operations.len(), 6);
    assert_eq!(p.diagnostics.len(), 6);
    for (r, diag) in p.operations.iter().zip(&p.diagnostics) {
        let code = match r.id.as_str() {
            "op-1" | "op-4" => "target-exists",
            "op-2" | "op-5" | "op-6" => "target-missing",
            "op-3" => "invalid-key",
            other => panic!("unexpected row {other}"),
        };
        assert_eq!((r.outcome, r.code), (OperationOutcome::Refused, Some(code)));
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(diag.code, code);
        assert_eq!(diag.address.as_ref(), Some(&r.target));
    }
    payloads[0].1 = ADD_LOGOUT;
    let identical = plan(&delta, &payloads, true);
    let added = row(&identical, "op-1");
    assert_eq!(
        (added.outcome, added.code),
        (OperationOutcome::AlreadyApplied, None)
    );
}
