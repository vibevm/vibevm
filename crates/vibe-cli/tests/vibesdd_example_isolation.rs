specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP");

#[allow(dead_code)] // Only the package initializer and registry are shared here.
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::Value;
use std::{fs, path::Path};
use support::{init_package, registry};
use vibe_core::{Group, layout::current_specs_root};
use vibe_test_support::UserScratch;
use vibe_workspace::vibedeps::slot_abs_path;
use walkdir::WalkDir;

fn run(user: &UserScratch, root: &Path, args: &[&str]) -> Vec<u8> {
    let out = user.vibe().current_dir(root).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    out.stdout
}

fn addresses(user: &UserScratch, root: &Path, api: &str, field: &str, prefix: &str) -> Vec<String> {
    let args = ["--json", api, "--limit", "256", "--address-prefix", prefix];
    let report: Value = serde_json::from_slice(&run(user, root, &args)).unwrap();
    assert_eq!(report["truncated"], false, "{args:?}: {report}");
    report[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["address"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP")]
fn sample_is_outside_scanned_roots() {
    const EXAMPLE: &str = "examples/sample.xml";
    const CONSUMER: &str = "spec://org.fixture/demo/";
    const APIS: [(&str, &str); 2] = [("units", "units"), ("requirements", "rows")];
    let (_tmp, user, root, init) = init_package(&registry());
    assert!(init.status.success(), "init: {init:?}");
    let sample = fs::read(
        registry()
            .join("org.vibevm.world/vibesdd/v1.0.14")
            .join(EXAMPLE),
    )
    .unwrap();
    let slot = slot_abs_path(
        &root,
        &Group::parse("org.vibevm.world").unwrap(),
        "vibesdd",
        &"1.0.14".parse().unwrap(),
    );
    assert_eq!(fs::read(slot.join(EXAMPLE)).unwrap(), sample);
    for entry in WalkDir::new(root.join(current_specs_root())) {
        let entry = entry.unwrap();
        if entry.file_type().is_file() {
            assert_ne!(
                fs::read(entry.path()).unwrap(),
                sample,
                "sample copied to {:?}",
                entry.path()
            );
        }
    }
    for (api, field) in APIS {
        for prefix in ["spec://org.vibevm.world/vibesdd/", CONSUMER] {
            let found = addresses(&user, &root, api, field, prefix);
            assert!(
                !found.iter().any(|a| a.ends_with("#SAMPLE-ONLY")),
                "{api} {prefix}: {found:?}"
            );
        }
    }

    let control = tempfile::tempdir().unwrap();
    fs::write(
        control.path().join("vibe.toml"),
        "[project]\ngroup = \"org.fixture\"\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    run(
        &user,
        control.path(),
        &["spec", "new", "sample.xml", "--title", "Sample"],
    );
    fs::write(
        control.path().join(current_specs_root()).join("sample.xml"),
        sample,
    )
    .unwrap();
    for (api, field) in APIS {
        let found = addresses(&user, control.path(), api, field, CONSUMER);
        assert!(
            found
                .iter()
                .any(|a| a == "spec://org.fixture/demo/sample#SAMPLE-ONLY"),
            "{api}: {found:?}"
        );
    }
}
