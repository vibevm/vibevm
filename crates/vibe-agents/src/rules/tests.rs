#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#rules"
);
use super::*;
use serde_json::json;
fn bundle(version: u32, id: &str) -> serde_json::Value {
    json!({"version":version,"engineVersion":1,"files":[{"id":"codex","profile":{"screenSource":"live"},"engineVersion":1,"anchors":[],"rules":[{"id":id,"region":"screen","state":"hold","regex":"ready","withoutClock":"skip"},{"id":"second","region":"screen","state":"idle","literal":"ready"}]}]})
}
#[test]
fn local_layers() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join(".vibe/agents/rules");
    fs::create_dir_all(&repo).unwrap();
    let user = d.path().join("user.json");
    fs::write(&user, bundle(2, "user").to_string()).unwrap();
    let file = repo.join("extra.toml");
    fs::write(&file, toml::to_string(&bundle(3, "project")).unwrap()).unwrap();
    let mut c = Catalog::default();
    let mut v = View {
        screen: Some("ready"),
        clock: true,
        ..Default::default()
    };
    let a = c.reload(&[&user, &repo]).unwrap();
    assert_eq!(a.source, "override");
    assert_eq!(a.version, 3);
    assert_eq!(
        c.evaluate(Some(Tier1Agent::Codex), &v).unwrap().rule_id,
        "project"
    );
    assert!(c.evaluate(Some(Tier1Agent::Claude), &v).is_none());
    v.clock = false;
    assert_eq!(
        c.evaluate(Some(Tier1Agent::Codex), &v).unwrap().rule_id,
        "second"
    );
    fs::write(file, "broken").unwrap();
    assert_eq!(c.reload(&[&user, &repo]).unwrap().version, 2);
    assert_eq!(c.warnings.len(), 1);
    assert_eq!(c.reload(&[]).unwrap().source, "bundled")
}
#[test]
fn rejects_entire_bundle() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("bad.json");
    let mut c = Catalog::default();
    let mut b = bundle(2, "one");
    let f = b["files"][0].clone();
    b["files"].as_array_mut().unwrap().push(f);
    for s in [b.to_string(), "{broken".into(), "x".repeat(262145)] {
        fs::write(&file, s).unwrap();
        assert!(c.reload(&[&file]).is_none());
        assert_eq!(c.warnings.len(), 1)
    }
    for pat in [
        "(a+)+$",
        "(?<=ready)> ",
        r"(\w+)\1",
        r"\k<name>",
        "(a|b)*",
        "(a?){2}",
        "[",
    ] {
        let mut b = bundle(2, "one");
        b["files"][0]["rules"][0]["regex"] = json!(pat);
        fs::write(&file, b.to_string()).unwrap();
        assert!(read(&file).is_err(), "{pat}")
    }
}
#[test]
fn manifest() {
    let c = Catalog::default();
    let mut v = View {
        screen: Some("■ Compacting conversation history...\n>\n────"),
        ..Default::default()
    };
    assert_eq!(
        c.evaluate(None, &v).unwrap().rule_id,
        "compaction_in_progress"
    );
    v.screen = Some(">\n────");
    v.recorded_work = true;
    assert!(c.evaluate(None, &v).is_none());
    v.recorded_work = false;
    v.screen = None;
    v.text = Some(">\nPermission required");
    assert!(c.evaluate(None, &v).is_none());
    v.text = Some("Permission required\n>");
    let verdict = c.evaluate(None, &v).unwrap();
    assert!(!verdict.hold && verdict.requires_quiet);
    assert_eq!(verdict.confidence, crate::Confidence::Low);
    v.text = Some("esc для прерывания\n>");
    assert!(c.evaluate(None, &v).unwrap().hold);
    let long = format!("esc to interrupt\n{}>", "other\n".repeat(12));
    v.text = Some(&long);
    assert!(!c.evaluate(None, &v).unwrap().hold)
}
#[test]
fn refusals() {
    for x in [
        "bash: claude: Kommando nicht gefunden",
        "fish: Unknown command: claude",
        "'claude' is not recognized",
        "claude: permission denied",
        "cmd: claude: command not found",
    ] {
        assert_eq!(
            idle_turn(0, 120000, &["claude"], x, None),
            IdleVerdict::Failed(x.into())
        );
        assert_eq!(
            idle_turn(0, 120000, &["other"], x, None),
            IdleVerdict::Completed
        )
    }
}
