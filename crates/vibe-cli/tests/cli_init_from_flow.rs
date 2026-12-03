specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW");

use anyhow::Result;
use std::{fs, path::Path, process::Command};
use vibe_core::{Group, manifest::Manifest};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.demo/starter";
const FLOW: &str = "[package]\ngroup='org.demo'\nname='starter'\nkind='flow'\nversion='1.0.0'\n[[process]]\nname='desk'\npath='desk.toml'\n";
const DESK: &str = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\npatterns=['intent.md']\n";

fn fixture(root: &Path, bootstrap: &str) -> Result<()> {
    let source = root.join("registry/org.demo/starter/v1.0.0");
    fs::create_dir_all(&source)?;
    fs::write(source.join("vibe.toml"), format!("{FLOW}{bootstrap}"))?;
    fs::write(source.join("desk.toml"), DESK)?;
    fs::write(source.join("template"), b"starter")?;
    Ok(())
}

fn vibe(root: &Path, user: &UserScratch) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
    cmd.current_dir(root)
        .env("VIBE_SETTINGS", &user.settings)
        .env("VIBE_REGISTRY_CACHE", &user.cache)
        .env("VIBEVM_SEARCH_CACHE_DIR", &user.search_cache)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBEVM_INSTALL_ROOT");
    cmd
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST")]
fn init_from_flow_installs_default_and_preserves_scaffold_on_refusal() -> Result<()> {
    let slot = vibe_workspace::vibedeps::slot_rel_path(
        &Group::parse("org.demo")?,
        "starter",
        &semver::Version::new(1, 0, 0),
    );
    const FILES: &str = "files=[{source='template',target='starter.txt'}]";
    for (bootstrap, selector, failure) in [
        (format!("[bootstrap]\ndefault_process='desk'\n{FILES}"), Some("desk"), None),
        (format!("[bootstrap]\n{FILES}"), None, None),
        (String::new(), None, Some("flow bootstrap unavailable")),
        ("[bootstrap]\ndefault_process='desk'\nfiles=[{source='template',target='starter.txt'},{source='template',target='vibe.toml'}]".into(), Some("desk"), Some("target-exists: vibe.toml")),
    ] {
        let user = UserScratch::new();
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fixture(root, &bootstrap)?;
        let result = vibe(root, &user).args(["init", "demo", "--from-flow", PACKAGE, "--group", "org.app", "--offline", "--registry", "registry"]).output()?;
        assert_eq!(result.status.code(), Some(i32::from(failure.is_some())), "{result:?}");
        let demo = root.join("demo");
        let manifest = Manifest::read(demo.join("vibe.toml"))?;
        let installed = Manifest::read(demo.join(&slot).join("vibe.toml"))?;
        assert_eq!(manifest.requires.packages, [installed.as_package_ref()?]);
        let project = manifest.project.unwrap();
        assert_eq!(project.group.unwrap().as_str(), "org.app");
        assert_eq!(project.process.as_deref(), selector);
        assert!(demo.join("vibe.lock").is_file());
        assert!(demo.join(vibe_core::layout::current_boot_index()).is_file());
        if let Some(reason) = failure {
            assert_eq!(String::from_utf8_lossy(&result.stderr).matches(reason).count(), 1, "{result:?}");
            assert!(!demo.join("starter.txt").exists());
        } else {
            assert_eq!(fs::read(demo.join("starter.txt"))?, b"starter");
        }
        if selector == Some("desk") && failure.is_none() {
            for previous in [None, Some("keep")] {
                let other = root.join(previous.unwrap_or("unset"));
                fs::create_dir(&other)?;
                let selector = previous.map(|p| format!("process='{p}'\n")).unwrap_or_default();
                fs::write(other.join("vibe.toml"), format!("[project]\nname='other'\nversion='1.0.0'\n{selector}[requires.packages]\n'org.demo/starter'='=1.0.0'\n"))?;
                let out = vibe(root, &user).args(["install", "--offline", "--registry", "registry", "--assume-yes", "--path"]).arg(&other).output()?;
                assert!(out.status.success(), "{out:?}");
                let manifest = Manifest::read(other.join("vibe.toml"))?;
                assert_eq!(manifest.project.unwrap().process.as_deref(), previous);
                let flows = vibe_workspace::installed_flows::installed_flows(&vibe_safefs::Project::open(&other)?)?;
                assert_eq!(flows.len(), 1);
                assert_eq!(flows[0].coordinate, PACKAGE);
                assert_eq!(flows[0].manifest.processes[0].name, "desk");
                assert!(!other.join("starter.txt").exists());
            }
        }
    }
    Ok(())
}
