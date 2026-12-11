//! Exercise process onboarding through the binary against the local package registry.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO");

use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use vibe_core::manifest::{Lockfile, Manifest};

struct Consumer {
    _temp: TempDir,
    user: vibe_test_support::UserScratch,
    root: PathBuf,
}

impl Consumer {
    fn new() -> Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("consumer");
        fs::create_dir(&root)?;
        Ok(Self {
            _temp: temp,
            user: vibe_test_support::UserScratch::new(),
            root,
        })
    }

    fn run(&self, args: &[&str], registry: bool) -> Result<Vec<u8>> {
        let mut cmd = self.user.vibe();
        cmd.current_dir(&self.root)
            .args(args)
            .args(["--unattended", "--offline"]);
        if registry {
            cmd.arg("--registry")
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks"));
        }
        if args.starts_with(&["workflow", "diagnose"]) {
            // Measure the committed host without reading personal specmap sources.
            for key in ["HOME", "USERPROFILE", "VIBE_SETTINGS"] {
                cmd.env_remove(key);
            }
        }
        let out = cmd.output()?;
        anyhow::ensure!(
            out.status.success(),
            "{args:?}: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(out.stdout)
    }

    fn init(&self, mode: &str, flow: &str) -> Result<()> {
        self.run(&["init", "--process-mode", mode], true)?;
        let manifest: toml::Value =
            toml::from_str(&fs::read_to_string(self.root.join("vibe.toml"))?)?;
        let packages = manifest["requires"]["packages"].as_table().unwrap();
        assert_eq!(packages.len(), 2);
        for name in [flow, "bounded"] {
            assert!(packages.contains_key(&format!("flow:org.vibevm.sdd/{name}")));
        }
        Ok(())
    }

    fn check_skills(&self, flow: &str) -> Result<()> {
        let lock = Lockfile::read(self.root.join("vibe.lock"))?;
        let mut count = 0;
        for pkg in lock.packages.iter().filter(|pkg| {
            pkg.group.as_str() == "org.vibevm.sdd" && (pkg.name == flow || pkg.name == "bounded")
        }) {
            let slot = vibe_workspace::vibedeps::slot_rel_path(&pkg.group, &pkg.name, &pkg.version);
            let installed = Manifest::read(self.root.join(&slot).join("vibe.toml"))?;
            for skill in installed.skills {
                for agent in [".agents", ".claude"] {
                    let target = self
                        .root
                        .join(agent)
                        .join("skills")
                        .join(&skill.name)
                        .join("SKILL.md");
                    assert!(target.is_file(), "{} missing", target.display());
                }
                count += 1;
            }
        }
        assert!(count > 0);
        Ok(())
    }
}

#[test]
fn vibe_init_with_registry_seeds_vibesdd_and_install_bootstraps_and_projects_skills() -> Result<()>
{
    let c = Consumer::new()?;
    c.run(&["init"], true)?;
    let manifest = Manifest::read(c.root.join("vibe.toml"))?;
    assert_eq!(
        manifest.project.unwrap().process.as_deref(),
        Some("vibesdd")
    );
    assert_eq!(manifest.requires.packages.len(), 2);
    c.run(&["install"], true)?;
    c.check_skills("vibesdd")?;
    let lock = Lockfile::read(c.root.join("vibe.lock"))?;
    let pkg = lock
        .packages
        .iter()
        .find(|p| p.group.as_str() == "org.vibevm.sdd" && p.name == "vibesdd")
        .unwrap();
    let slot = c.root.join(vibe_workspace::vibedeps::slot_rel_path(
        &pkg.group,
        &pkg.name,
        &pkg.version,
    ));
    let bootstrap = Manifest::read(slot.join("vibe.toml"))?.bootstrap.unwrap();
    for file in &bootstrap.files {
        assert_eq!(
            fs::read(c.root.join(&file.target))?,
            fs::read(slot.join(&file.source))?,
            "{}",
            file.target
        );
    }
    let principles = bootstrap
        .files
        .iter()
        .find(|f| f.target.ends_with("principles.xml"))
        .unwrap();
    let edited = c.root.join(&principles.target);
    fs::write(&edited, b"edited by the consumer")?;
    c.run(&["install"], true)?;
    assert_eq!(fs::read(&edited)?, b"edited by the consumer");
    fs::remove_file(&edited)?;
    c.run(&["install"], true)?;
    assert_eq!(fs::read(edited)?, fs::read(slot.join(&principles.source))?);
    Ok(())
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS"
)]
fn install_recovers_only_byte_identical_unreceipted_skills() -> Result<()> {
    let c = Consumer::new()?;
    c.run(&["init"], true)?;
    c.run(&["install"], true)?;
    let local = c.root.join(".vibe");
    fs::remove_dir_all(&local)?;
    c.run(&["install"], true)?;
    for name in ["package-skills.toml", "specmap-authority.json"] {
        assert!(local.join(name).is_file(), "{name}");
    }
    let skill = c.root.join(".agents/skills/vibe/SKILL.md");
    let original = fs::read(&skill)?;
    let mut altered = original.clone();
    altered[0] ^= 1;
    for extra in [false, true] {
        fs::remove_dir_all(&local)?;
        if extra {
            fs::write(&skill, &original)?;
            fs::write(skill.with_file_name("extra"), "keep")?;
        } else {
            fs::write(&skill, &altered)?;
        }
        let error = c.run(&["install"], true).unwrap_err().to_string();
        assert!(
            error.contains("refusing unowned project skill target"),
            "{error}"
        );
        assert_eq!(
            fs::read(&skill)?,
            if extra { &original } else { &altered }.as_slice()
        );
        if extra {
            assert_eq!(fs::read(skill.with_file_name("extra"))?, b"keep");
        }
    }
    Ok(())
}

#[test]
fn vibe_init_openspec_and_speckit_with_registry_seed_and_project_skills() -> Result<()> {
    for (mode, flow) in [("openspec", "vibeopenspec"), ("speckit", "vibespeckit")] {
        let c = Consumer::new()?;
        c.init(mode, flow)?;
        c.run(&["install"], true)?;
        c.check_skills(flow)?;
    }
    Ok(())
}

#[test]
fn vibe_init_no_sdd_flow_or_classic_or_no_default_registry_skips_seeding() -> Result<()> {
    for (args, registry) in [
        (vec!["init", "--no-sdd-flow"], true),
        (vec!["init", "--process-mode", "classic"], true),
        (vec!["init"], false),
        (vec!["init", "--no-registry"], true),
    ] {
        let c = Consumer::new()?;
        c.run(&args, registry)?;
        let manifest = Manifest::read(c.root.join("vibe.toml"))?;
        assert!(manifest.requires.packages.is_empty());
    }
    Ok(())
}

#[test]
fn diagnose_reaches_l7_after_zero_config_init_and_install() -> Result<()> {
    let c = Consumer::new()?;
    c.run(&["init"], true)?;
    // L7 measures a committed consumer with a resolved host edge, not just an installed slot.
    fs::create_dir_all(c.root.join("src"))?;
    fs::write(
        c.root.join("Cargo.toml"),
        "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )?;
    fs::create_dir_all(c.root.join("spec"))?;
    fs::write(
        c.root.join("specmap.toml"),
        "namespace='local.consumer/consumer'\nscan_roots=['.']\nspec_roots=['spec']\n",
    )?;
    fs::write(
        c.root.join("spec/Consumer.xml"),
        r#"<spec xmlns="https://vibevm.org/spec/1"><section id="Ready" title="Ready" kind="req"><p>Ready to use.</p></section></spec>"#,
    )?;
    fs::write(
        c.root.join("src/lib.rs"),
        "#[spec(informs = \"spec://local.consumer/consumer/Consumer#Ready\")]\nfn ready() {}\n",
    )?;
    c.run(&["install"], true)?;
    for args in [
        vec!["init", "-q"],
        vec!["add", "-f", "."],
        vec![
            "-c",
            "user.name=Consumer",
            "-c",
            "user.email=consumer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "record adoption",
        ],
    ] {
        let output = std::process::Command::new("git")
            .current_dir(&c.root)
            .args(args)
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "git: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let report: serde_json::Value = serde_json::from_slice(
        &c.run(&["workflow", "diagnose", "--domain", ".", "--json"], false)?,
    )?;
    let row = &report["domains"][0];
    assert_eq!(row["level"], "L7", "missing: {}", row["missing"]);
    Ok(())
}
