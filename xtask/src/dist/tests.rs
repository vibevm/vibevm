use super::build::select_binaries;
use std::fs;

#[test]
fn vibemux_component() {
    let temp = tempfile::tempdir().unwrap();
    let artifact = |name: &str, kind: &str| {
        let path = temp.path().join(name);
        fs::write(&path, name).unwrap();
        serde_json::json!({"reason":"compiler-artifact", "target":{"name":name,"kind":[kind]}, "executable":path}).to_string()
    };
    let mut lines: Vec<_> = [
        "vibe",
        "vibe-index",
        "vibe-app-proxy",
        "vwt",
        "vibe-installer",
        "jsonslug-extra",
    ]
    .iter()
    .map(|name| artifact(name, "bin"))
    .collect();
    lines.push(artifact("jsonslug", "example"));
    assert!(
        select_binaries(lines.join("\n").as_bytes())
            .unwrap_err()
            .to_string()
            .contains("no compiler-artifact for `jsonslug`")
    );
    lines.push(artifact("jsonslug", "bin"));
    lines.push(artifact("vibemux", "example"));
    assert!(
        select_binaries(lines.join("\n").as_bytes())
            .unwrap_err()
            .to_string()
            .contains("no compiler-artifact for `vibemux`")
    );
    lines.push(artifact("vibemux", "bin"));
    let selected = select_binaries(lines.join("\n").as_bytes()).unwrap();
    assert_eq!(selected.len(), 7);
    for name in [
        "vibe",
        "vibe-index",
        "vibe-app-proxy",
        "vwt",
        "vibe-installer",
        "jsonslug",
        "vibemux",
    ] {
        assert_eq!(selected[name], temp.path().join(name));
    }
}
