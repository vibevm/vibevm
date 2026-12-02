//! `vibe dialect list` and `vibe dialect check` (PROP-081 #DIALECT-COMMANDS).

mod common;

use common::UserScratch;

#[test]
fn dialect_list_prints_the_registry() {
    let user = UserScratch::new();
    let output = user.vibe().args(["dialect", "list"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let expected: String = vibe_dialect::recipes()
        .iter()
        .map(|id| format!("{id}\n"))
        .collect();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    let json = user
        .vibe()
        .args(["dialect", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(0));
    let ids: Vec<String> = serde_json::from_slice(&json.stdout).unwrap();
    let names: Vec<String> = vibe_dialect::recipes()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(ids, names);
    let extra = user
        .vibe()
        .args(["dialect", "list", "extra"])
        .output()
        .unwrap();
    assert_eq!(extra.status.code(), Some(2));
}
