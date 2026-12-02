//! End-to-end tests for read-only native fold plans.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");
mod overlay_support;
use overlay_support::*;

fn replace_delta(base: &str) -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"{base}\"\npayload = \"payload/op-1.xml\"\n"
    )
}

fn section_digest(xml: &str, id: &str) -> String {
    let doc = vibe_specdoc::from_xml(xml).unwrap();
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        if section.id.as_deref() == Some(id) {
            return vibe_specdoc::unit_digest(section);
        }
        pending.extend(&section.sections);
    }
    panic!("missing fixture section {id}");
}

fn session_digest(id: &str) -> String {
    section_digest(SESSION, id)
}

fn json_plan(o: &Overlay, flags: &[&str], code: i32) -> serde_json::Value {
    let mut args = vec!["--json", "change", "apply", ID, "--plan-only"];
    args.extend_from_slice(flags);
    let out = o.vibe(&args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
fn plan_only_prints_the_plan_and_writes_nothing() {
    let delta = replace_delta(&session_digest("IDLE-TIMEOUT"));
    let o = Overlay::new(&delta, &[("op-1.xml", REPLACE_15)]);
    let before = o.snapshot();
    let plan = json_plan(&o, &[], 0);
    assert_eq!(plan["protocol"], "vibe-fold-plan/1");
    assert_eq!(plan["freshness"], "fresh");
    let op = &plan["operations"][0];
    assert_eq!(op["outcome"], "apply");
    assert_eq!(op["planned"], section_digest(REPLACE_15, "IDLE-TIMEOUT"));
    assert_eq!(plan["would_drop"], serde_json::json!([]));
    assert_eq!(o.snapshot(), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
fn plan_only_reports_a_lost_update_and_exits_one() {
    let stale = format!("sha256:{}", "a".repeat(64));
    let o = Overlay::new(&replace_delta(&stale), &[("op-1.xml", REPLACE_15)]);
    let before = o.snapshot();
    let plan = json_plan(&o, &[], 1);
    let op = &plan["operations"][0];
    assert_eq!(op["outcome"], "refused");
    assert_eq!(op["code"], "stale-base");
    assert_eq!(op["base"], stale);
    assert_eq!(op["current"], o.digest("IDLE-TIMEOUT"));
    assert_eq!(plan["diagnostics"][0]["code"], "stale-base");
    let text = o.vibe(&["change", "apply", ID, "--plan-only"]);
    assert_eq!(text.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "change {ID}: freshness stale, 1 operation(s)\n  op-1 replace {ADDR}#IDLE-TIMEOUT refused stale-base\n"
        )
    );
    assert_eq!(o.snapshot(), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
fn unpinned_operations_need_allow_unpinned() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\n"
    );
    let o = Overlay::new(&delta, &[]);
    let before = o.snapshot();
    assert_eq!(
        json_plan(&o, &[], 1)["operations"][0]["code"],
        "unpinned-base"
    );
    assert_eq!(o.snapshot(), before);
    assert_eq!(
        json_plan(&o, &["--allow-unpinned"], 0)["operations"][0]["outcome"],
        "apply"
    );
    assert_eq!(o.snapshot(), before);
}
