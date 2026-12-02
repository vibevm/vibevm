//! Offline describe and plan for the configured OpenCode catalog slot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-069#APP-CONFIGURATION-JOURNEY");
mod common;

use common::app_registry::{AppRegistry, json};
use serde_json::{Value, json};
use std::fs;

const PACKAGE: &str = "org.vibevm.opencode/opencode@=2.4.3";
const MANIFEST: &str =
    include_str!("../../../vibevm/vibepacks/org.vibevm.opencode/opencode/v2.4.3/vibe.toml");
const FLAGS: &[&str] = &["--json", "--offline", "--unattended"];

#[test]
fn opencode_build_choice_is_described_with_labels_and_selected_by_the_plan() {
    let r = AppRegistry::new();
    let slot = r.registry().join("org.vibevm.opencode/opencode/v2.4.3");
    fs::create_dir_all(&slot).unwrap();
    fs::write(slot.join("vibe.toml"), MANIFEST).unwrap();

    let refusal = r.app(&["app", "describe"], PACKAGE, FLAGS);
    assert_eq!(refusal.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&refusal.stderr);
    assert!(
        stderr
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .any(|error| error["code"] == "configuration_unsupported"),
        "{stderr}"
    );

    let mut flags = FLAGS.to_vec();
    flags.push("--configuration");
    let description = json(&r.app(&["app", "describe"], PACKAGE, &flags));
    let options = description["options"].as_array().unwrap();
    assert_eq!(options.len(), 12);
    for (platform, id, alt, label, std_desc, alt_desc, standard_bytes, alt_bytes) in [
        (
            "linux",
            "linux-x64",
            "musl",
            "Musl build",
            "For systems using glibc.",
            "For systems using musl libc.",
            130429864,
            129861028,
        ),
        (
            "macos",
            "macos-x64",
            "baseline",
            "Baseline build",
            "For Intel Macs with AVX2.",
            "For Intel Macs without AVX2.",
            115157388,
            115157394,
        ),
        (
            "windows",
            "windows-x64",
            "baseline",
            "Baseline build",
            "For x64 processors with AVX2.",
            "For x64 processors without AVX2.",
            132301057,
            132301056,
        ),
    ] {
        let option = options.iter().find(|o| o["id"] == id).unwrap();
        let config = &option["configuration"];
        let groups = config["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        let group = &groups[0];
        assert_eq!(group["id"], "build");
        assert_eq!(group["name"], "Build");
        assert_eq!(
            group["description"],
            "Choose the OpenCode binary for this system."
        );
        assert_eq!(group["mode"], "choice");
        assert_eq!(group["cardinality"], "zero-or-one");
        assert_eq!(group["members"], json!(["standard", alt]));
        assert_eq!(group["defaults"], json!(["standard"]));
        for (member, name, desc) in [
            ("standard", "Standard build", std_desc),
            (alt, label, alt_desc),
        ] {
            let feature = config["features"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == member)
                .unwrap();
            assert_eq!(feature["name"], name);
            assert_eq!(feature["description"], desc);
        }
        let input = r.root.path().join("input.json");
        fs::write(&input, serde_json::to_vec(&json!({"protocol":"vibe-configuration-input/1","input":{"intent":{"policy":"require-selection","defaultFeatures":false,"features":[],"selections":{"build":{"intent":"exact","members":[alt]}},"parameters":{}},"disabledFeatures":[]}})).unwrap()).unwrap();
        for (choose_alt, bytes, actions) in [
            (false, standard_bytes, ["run", "skip"]),
            (true, alt_bytes, ["skip", "run"]),
        ] {
            let mut args = flags.clone();
            args.extend(["--platform", platform, "--arch", "x86_64"]);
            if choose_alt {
                args.extend(["--configuration-input", input.to_str().unwrap()]);
            }
            let plan = json(&r.app(&["app", "plan"], PACKAGE, &args));
            assert_eq!(plan["option"], id);
            assert_eq!(plan["configuration"]["questions"], json!([]));
            assert_eq!(plan["configuration"]["problems"], json!([]));
            assert_eq!(plan["execution"]["downloadBytes"], bytes);
            assert_eq!(plan["execution"]["unknownSizes"], 0);
            let steps = plan["execution"]["steps"].as_array().unwrap();
            assert_eq!(steps.len(), 2);
            for ((step, action), step_id) in steps
                .iter()
                .zip(actions)
                .zip(["opencode".into(), format!("opencode-{alt}")])
            {
                assert_eq!(step["id"], step_id);
                assert_eq!(step["kind"], "archive");
                assert_eq!(step["action"], action);
            }
        }
    }
}
