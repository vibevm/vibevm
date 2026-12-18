//! Native changes observe the physical source behind a logical document key.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");

use serde_json::{Value, json};
use std::{fs, path::Path, process::Output};
use vibe_test_support::UserScratch;

const MANIFEST: &str = "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n";
const ID: &str = "payments";
const TARGET: &str = "spec://local.demo/demo/common/PROP-021#PAY";

fn run(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    user.vibe().current_dir(root).args(args).output().unwrap()
}

fn report(output: Output, success: bool) -> Value {
    assert_eq!(
        output.status.code(),
        Some(i32::from(!success)),
        "{output:?}"
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn delta(target: &str) -> String {
    format!("schema = 1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{target}'\n")
}

fn row(path: &str, media: &str) -> String {
    format!(
        "[[project.sources]]\nfile='{path}'\nmedia='{media}'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n"
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn foundation_numbered_observation() {
    for (ext, declared) in [("xml", false), ("md", true)] {
        let user = UserScratch::new();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let manifest = root.join("vibe.toml");
        let relative = format!("common/PROP-021-pay.{ext}");
        let physical = format!("vibevm/vibespecs/{relative}");
        let file = root.join(&physical);
        let selected = if declared {
            row(&physical, "text/markdown")
        } else {
            String::new()
        };
        fs::write(&manifest, format!("{MANIFEST}{selected}")).unwrap();
        let vibe = |args: &[&str]| run(&user, root, args);
        let created = report(
            vibe(&[
                "--json", "spec", "new", &relative, "--title", "Payments", "--id", "PAY", "--kind",
                "design",
            ]),
            true,
        );
        assert_eq!(created["address"], TARGET.split_once('#').unwrap().0);
        let change = vibe(&["change", "new", "--title", "Payments", "--id", ID]);
        assert!(change.status.success(), "{change:?}");
        let path = root
            .join("vibevm/vibespecs/changes")
            .join(ID)
            .join("delta.toml");
        fs::write(&path, delta(TARGET)).unwrap();
        let pristine = report(vibe(&["--json", "change", "check", ID]), false);
        for (name, body) in [
            ("intent.md", "Remove the old payment rule."),
            ("acceptance.md", "- [ ] Confirm PAY is absent."),
        ] {
            assert!(
                pristine
                    .to_string()
                    .contains(&format!("untouched {name} scaffold"))
            );
            fs::write(path.with_file_name(name), body).unwrap();
        }
        let alias = file.with_file_name(format!("PROP-021-other.{ext}"));
        if declared {
            // An unselected physical alias must not participate in this observation.
            fs::write(&alias, [0xff]).unwrap();
        }
        let digest = || {
            let bytes = fs::read_to_string(&file).unwrap();
            let doc = if ext == "xml" {
                vibe_specdoc::from_xml(&bytes)
            } else {
                vibe_specdoc::from_markdown(&bytes)
            }
            .unwrap();
            assert_eq!(doc.sections[0].id.as_deref(), Some("PAY"));
            vibe_specdoc::unit_digest(&doc.sections[0])
        };
        let check = |success| {
            report(vibe(&["--json", "change", "check", ID]), success)["changes"][0]["freshness"]
                .clone()
        };
        let pin = || vibe(&["--json", "change", "pin", ID]);
        let initial = digest();
        let pinned = report(pin(), true);
        assert_eq!(pinned["operations"][0]["after"], initial);
        assert_eq!(pinned["diagnostics"], json!([]));
        assert_eq!(check(true), "fresh");
        fs::write(
            &file,
            fs::read_to_string(&file)
                .unwrap()
                .replace("Payments", "Transfers"),
        )
        .unwrap();
        let revised = digest();
        assert_ne!(initial, revised);
        assert_eq!(check(false), "stale");
        let refresh = report(vibe(&["--json", "change", "pin", ID, "--refresh"]), true);
        assert_eq!(
            refresh["operations"][0],
            json!({"id":"op-1", "before":initial, "after":revised})
        );
        assert_eq!(check(true), "fresh");

        fs::write(&path, delta(&TARGET.replace("021", "022"))).unwrap();
        let absent = report(pin(), true);
        assert_eq!(absent["operations"][0]["after"], Value::Null);
        assert_eq!(absent["diagnostics"][0]["code"], "target-missing");

        fs::write(&path, delta(TARGET)).unwrap();
        fs::copy(&file, &alias).unwrap();
        if declared {
            let other = physical.replace("-pay.", "-other.");
            fs::write(
                &manifest,
                format!("{MANIFEST}{selected}{}", row(&other, "text/markdown")),
            )
            .unwrap();
        }
        let assert_refused = || {
            let refused = pin();
            assert_eq!(refused.status.code(), Some(1), "{refused:?}");
            assert_eq!(fs::read_to_string(&path).unwrap(), delta(TARGET));
            assert!(!path.with_extension("lock").exists());
        };
        assert_refused();
        fs::remove_file(&alias).unwrap();
        fs::write(&manifest, format!("{MANIFEST}{selected}")).unwrap();
        let saved = fs::read(&file).unwrap();
        fs::write(&file, [0xff]).unwrap();
        assert_refused();
        if declared {
            fs::remove_file(&file).unwrap();
            assert_refused(); // A promised file disappearing is not a missing logical target.
            fs::write(&file, &saved).unwrap();
            fs::write(&manifest, format!("{MANIFEST}sources=[]\n")).unwrap();
            assert_refused();
            fs::write(&manifest, format!("{MANIFEST}{selected}")).unwrap();
        }
        fs::write(&file, saved).unwrap();
        fs::write(root.join(vibe_core::layout::SLOT_RECORD_FILENAME), "").unwrap();
        assert_refused();
    }
}
