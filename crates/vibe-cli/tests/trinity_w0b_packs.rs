//! End-to-end checks against packages installed from the checkout's offline registry.

use std::{fs, path::Path};
use vibe_test_support::UserScratch;

fn with_installed_packages(requirements: &str, check: impl FnOnce(&Path)) {
    let scratch = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        format!("[project]\ngroup = \"org.example\"\nname = \"consumer\"\nversion = \"1.0.0\"\n[requires.packages]\n{requirements}\n"),
    )
    .unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let result = scratch
        .vibe()
        .current_dir(project.path())
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    check(project.path());
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn assert_adapter_example(adapter: &str) {
    let (_, block) = adapter.split_once("```toml\n").expect("TOML plan example");
    let (example, _) = block.split_once("\n```").unwrap();
    let example: toml::Table = toml::from_str(example).unwrap();
    let node = &example["node"][0];
    for (field, paths) in [
        ("read_paths", &["src/input"][..]),
        ("write_paths", &["src/export", "tests/export"][..]),
    ] {
        let actual: Vec<_> = node[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        assert_eq!(actual, paths, "{field}");
    }
}

#[test]
fn w0b_role_routes_follow_the_installed_slot() {
    const SLOT: &str = "vibevm/vibedeps/org.vibevm.world.working-rules/1.0.15";
    for planning in [false, true] {
        let mut requirements = String::from(r#""flow:org.vibevm.world/working-rules" = "=1.0.15""#);
        if planning {
            requirements.push_str("\n\"flow:org.vibevm.world/multi-user-planning\" = \"=1.0.13\"");
        }
        with_installed_packages(&requirements, |root| {
            let index: toml::Table =
                toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
            let paths: Vec<_> = index["entry"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| Path::new(row["path"].as_str().unwrap()))
                .filter(|p| p.starts_with(SLOT))
                .collect();
            let boot = Path::new(SLOT).join("vibevm/vibespecs/boot");
            let mut expected = vec![boot.join("13-flow-working-rules.xml")];
            if planning {
                expected.push(boot.join("13a-planning-extension.xml"));
            }
            // No on-demand role page or mode card belongs among these entries.
            assert_eq!(paths, expected);
            let main = text(&root.join(paths[0]));
            let rules = format!("{SLOT}/rules/");
            assert!(main.contains(&format!("`{rules}`")));
            for (row, page) in [
                ("ROW-OPEN-LEAD-READS", "protocol.md"),
                ("ROW-OPEN-LEAD-READS", "decomposing.md"),
                ("ROW-BOUNDED-LEAD-READS", "lead-bounded.md"),
                ("ROW-EXECUTOR-READS", "worker.md"),
            ] {
                let (_, body) = main.split_once(&format!("<{row} ")).unwrap();
                let (body, _) = body.split_once(&format!("</{row}>")).unwrap();
                assert!(
                    body.contains(&format!("`{page}`")),
                    "{row} must route to {page}"
                );
                assert!(!text(&root.join(&rules).join(page)).trim().is_empty());
            }
            let adapter = format!("{rules}with-multi-user-planning.md");
            assert!(!main.contains("with-multi-user-planning.md"));
            if planning {
                let extension = text(&root.join(paths[1]));
                assert!(extension.contains(&format!("`{adapter}`")));
                assert_adapter_example(&text(&root.join(adapter)));
            }
        });
    }
}
