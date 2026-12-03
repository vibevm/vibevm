specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP");

#[allow(dead_code)] // Only init_package and registry are needed for this fixture.
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{init_package, registry};

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP")]
fn starter_collision_preserves_bytes() -> anyhow::Result<()> {
    const PACKAGE: &str = "org.vibevm.world/vibesdd";
    const TARGET: &str = "vibevm/vibespecs/principles.xml";
    let (_tmp, user, root, init) = init_package(&registry());
    assert!(init.status.success(), "init: {init:?}");
    let starter = root.join(TARGET);
    let template = fs::read_to_string(&starter)?;
    let edited = template.replace(">Principles</title>", ">Consumer-owned principles</title>");
    assert_ne!(edited, template);
    fs::write(&starter, edited)?;
    let saved = fs::read(&starter)?;

    for (flags, exit, outcome) in [
        (&["--plan-only"][..], 0, "planned"),
        (&[][..], 1, "refused"),
    ] {
        let out = user
            .vibe()
            .current_dir(&root)
            .args(["--json", "flow", "bootstrap", PACKAGE])
            .args(flags)
            .output()?;
        assert_eq!(out.status.code(), Some(exit), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout)?;
        let mut expected = json!({
            "protocol": "vibe-flow-bootstrap/1", "package": PACKAGE, "outcome": outcome,
            "files": [{"source": "bootstrap/principles.xml", "target": TARGET, "state": "exists"}]
        });
        if outcome == "refused" {
            expected["code"] = json!("target-exists");
        }
        assert_eq!(report, expected);
        assert_eq!(fs::read(&starter)?, saved, "bootstrap {outcome}");
    }

    let staging = tempfile::tempdir()?;
    let staged = staging.path().join("demo").join(TARGET);
    fs::create_dir_all(staged.parent().unwrap())?;
    fs::write(&staged, &saved)?;
    let init = user
        .vibe()
        .current_dir(staging.path())
        .args([
            "--offline",
            "init",
            "demo",
            "--group",
            "org.fixture",
            "--from-flow",
            "org.vibevm.world/vibesdd@=1.0.14",
            "--registry",
        ])
        .arg(registry())
        .output()?;
    assert_eq!(init.status.code(), Some(1), "{init:?}");
    assert!(
        String::from_utf8_lossy(&init.stderr).contains(&format!("target-exists: {TARGET}")),
        "{init:?}"
    );
    assert_eq!(fs::read(staged)?, saved, "init --from-flow");
    Ok(())
}
