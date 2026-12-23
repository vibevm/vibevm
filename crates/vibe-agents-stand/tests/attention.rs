#![deny(unsafe_code)]
use vibe_agents::*;
use vibe_agents_stand::verify::replay;
use vibe_agents_stand::{DEFAULT_DIR, load};
#[test]
fn synthetic_attention() {
    for (name, script) in load(DEFAULT_DIR).unwrap() {
        let mut events = vec!["start"];
        let suffix: &[&str] = match name.as_str() {
            "edit-loop" => &["changed", "stop"],
            "ask-user" | "ask-user-multi" => &["answer", "resume", "stop"],
            "permission-approve" | "permission-deny" | "permission-session" | "plan-reject"
            | "sandbox-escalation" => &["permission", "resume", "stop"],
            "plan-approve" => &["permission", "resume", "changed", "stop"],
            "overloaded" | "auth-fail" | "context-full" | "stream-cut" | "bad-tool-args" => {
                &["failure"]
            }
            "interrupt" => &["interrupt"],
            "interrupt-in-prompt" => &["permission", "interrupt"],
            "stall" => &["stale"],
            "exit" => &["exit"],
            _ => &["stop"],
        };
        events.extend_from_slice(suffix);
        for cli in Tier1Agent::ALL {
            assert_eq!(replay(cli, &events), script.expected, "{name}")
        }
    }
}
#[test]
fn disputed_cancel() {
    assert_eq!(
        replay(
            Tier1Agent::Qwen,
            &["start", "permission", "cancel", "interrupt"]
        ),
        "WAUF"
    )
}
// Optional input: normalized evidence only, never raw provider output.
#[test]
fn observed() {
    let Some(path) = std::env::var_os("STAND_OBSERVATIONS") else {
        return;
    };
    let rows = std::fs::read_to_string(path).unwrap();
    for line in rows.lines() {
        let mut fields = line.split_whitespace();
        let label = fields.next().unwrap();
        let provider = Tier1Agent::from_app(fields.next().unwrap()).unwrap();
        let events: Vec<_> = fields.collect();
        println!("OBS {label} {}", replay(provider, &events))
    }
}
