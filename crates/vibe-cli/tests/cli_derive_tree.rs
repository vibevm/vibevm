//! Tracked copies are visible in the human tree but not in its JSON contract.

#[allow(dead_code)]
#[path = "cli_derive/support.rs"]
mod support;

#[test]
fn tree_names_derived_copies() {
    let fixture = support::Fixture::installed();
    let before = fixture.json(&["tree"]);
    fixture.json(&["derive", "org.fixture/style:templates", "--to", "local/t"]);

    let out = fixture.vibe(&["tree", "--plain"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("org.fixture/style [derived: local/t]"),
        "{text}"
    );

    let tree = fixture.json(&["tree"]);
    assert!(!tree.to_string().contains("derived"));
    assert_eq!(tree["packages"], before["packages"]);
}
