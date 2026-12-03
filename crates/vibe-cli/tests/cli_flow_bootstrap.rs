specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");

use anyhow::Result;
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
};
use vibe_test_support::UserScratch;

const PKG: &str = "org.demo/starter";

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT")]
fn flow_bootstrap_reports_plan_collision_and_apply() -> Result<()> {
    let scratch = UserScratch::new();
    let root = tempfile::tempdir()?;
    let project = root.path().join("project");
    let registry = root.path().join("registry");
    let package = registry.join("org.demo/starter/v1.0.0");
    fs::create_dir(&project)?;
    fs::create_dir_all(&package)?;
    let manifest = project.join("vibe.toml");
    fs::write(
        &manifest,
        "[project]\ngroup='org.demo'\nname='consumer'\nversion='1.0.0'\nprocess='keep'\n",
    )?;
    fs::write(
        package.join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='starter'\nversion='1.0.0'\nkind='flow'\n[[process]]\nname='desk'\npath='desk.toml'\n[bootstrap]\nfiles=[{source='s',target='x'},{source='t',target='y'}]\n",
    )?;
    fs::write(package.join("desk.toml"), "[process]\nname='desk'\n")?;
    fs::write(package.join("s"), b"one")?;
    fs::write(package.join("t"), b"two")?;
    let vibe = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(&project)
            .env("VIBE_SETTINGS", &scratch.settings)
            .env("VIBE_REGISTRY_CACHE", &scratch.cache)
            .env("VIBEVM_SEARCH_CACHE_DIR", &scratch.search_cache)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBEVM_INSTALL_ROOT");
        cmd
    };
    let install = vibe()
        .args([
            "install",
            "org.demo/starter@=1.0.0",
            "--assume-yes",
            "--registry",
        ])
        .arg(&registry)
        .output()?;
    assert!(install.status.success(), "{install:?}");
    let before = fs::read(&manifest)?;
    let installed: toml::Value = toml::from_str(std::str::from_utf8(&before)?)?;
    assert_eq!(installed["project"]["process"].as_str(), Some("keep"));
    let x = project.join("x");
    let y = project.join("y");
    fs::write(&x, b"old")?;
    let run = |package: &str, flags: &[&str]| -> Result<Output> {
        let out = vibe()
            .args(["flow", "bootstrap", package])
            .args(flags)
            .output()?;
        assert_eq!(fs::read(&manifest)?, before);
        Ok(out)
    };
    let check_json = |out: Output, outcome: &str, states: [&str; 2]| -> Result<()> {
        let refused = outcome == "refused";
        assert_eq!(out.status.code(), Some(i32::from(refused)), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let doc = std::str::from_utf8(&out.stdout)?;
        let mut expected = json!({"protocol":"vibe-flow-bootstrap/1","package":PKG,"outcome":outcome,"files":[
            {"source":"s","target":"x","state":states[0]}, {"source":"t","target":"y","state":states[1]}]});
        if refused {
            expected["code"] = json!("target-exists");
            assert_eq!(doc.matches("target-exists").count(), 1);
            assert!(doc.find("\"code\"") > doc.find("\"files\""));
        }
        assert_eq!(serde_json::from_str::<Value>(doc)?, expected);
        Ok(())
    };
    check_json(
        run(PKG, &["--plan-only", "--json"])?,
        "planned",
        ["exists", "create"],
    )?;
    assert_eq!(fs::read(&x)?, b"old");
    assert!(!y.exists());
    let plan = run(PKG, &["--plan-only", "--path", "."])?;
    assert!(plan.status.success() && plan.stderr.is_empty(), "{plan:?}");
    assert_eq!(
        String::from_utf8(plan.stdout)?,
        format!("exists x\ncreate y\nflow-bootstrap: package={PKG} outcome=planned files=2\n")
    );
    check_json(run(PKG, &["--json"])?, "refused", ["exists", "create"])?;
    let refusal = run(PKG, &[])?;
    assert_eq!(refusal.status.code(), Some(1));
    assert!(refusal.stdout.is_empty());
    assert_eq!(refusal.stderr, b"target-exists: x\n");
    assert_eq!(fs::read(&x)?, b"old");
    assert!(!y.exists());
    fs::remove_file(&x)?;
    check_json(run(PKG, &["--json"])?, "applied", ["create", "create"])?;
    assert_eq!(fs::read(&x)?, b"one");
    assert_eq!(fs::read(&y)?, b"two");
    let refusal = run(PKG, &[])?;
    assert_eq!(refusal.stderr, b"target-exists: x, y\n");
    fs::remove_file(&x)?;
    fs::remove_file(&y)?;
    let applied = run(PKG, &[])?;
    assert!(
        applied.status.success() && applied.stderr.is_empty(),
        "{applied:?}"
    );
    assert_eq!(
        String::from_utf8(applied.stdout)?,
        format!("create x\ncreate y\nflow-bootstrap: package={PKG} outcome=applied files=2\n")
    );
    let slot = project.join(vibe_workspace::vibedeps::slot_rel_path(
        &vibe_core::Group::parse("org.demo")?,
        "starter",
        &semver::Version::new(1, 0, 0),
    ));
    fs::remove_file(slot.join("t"))?;
    for (pkg, error) in [
        (
            "org.demo/absent",
            "flow bootstrap unavailable: org.demo/absent",
        ),
        (PKG, "bootstrap source missing: t"),
    ] {
        let out = run(pkg, &["--json"])?;
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(String::from_utf8(out.stderr)?, format!("{error}\n"));
    }
    Ok(())
}
