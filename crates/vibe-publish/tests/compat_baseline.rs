//! Local baseline selection across registries, the machine store and installed slots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND");

use anyhow::Result;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};
use vibe_core::{
    Group,
    manifest::{CURRENT_SCHEMA_VERSION, Lockfile, SpecFormat},
};
use vibe_publish::compat::{Release, inventory, local_baseline};
use vibe_registry::templates::{self, Posture, TemplateLayer};
use vibe_workspace::vibedeps;

fn package(dir: &Path, group: &str, version: &str, anchor: &str) -> Result<()> {
    fs::create_dir_all(dir.join("spec"))?;
    fs::write(
        dir.join("vibe.toml"),
        format!("[package]\ngroup='{group}'\nname='auth'\nversion='{version}'\nkind='flow'\n"),
    )?;
    fs::write(
        dir.join("spec/D.md"),
        format!("# D {{#root}}\n\n## Section {{#{anchor}}}\n"),
    )?;
    Ok(())
}

fn snapshot() -> Result<BTreeMap<PathBuf, Option<Vec<u8>>>> {
    let mut entries = BTreeMap::new();
    for entry in walkdir::WalkDir::new(".") {
        let entry = entry?;
        let path = entry.into_path();
        let bytes = path.is_file().then(|| fs::read(&path)).transpose()?;
        entries.insert(path, bytes);
    }
    Ok(entries)
}

fn refused(result: Result<Release>) {
    assert_eq!(
        result.unwrap_err().to_string(),
        "replay-target-not-found: previous release unavailable"
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND")]
fn local_baseline_selection() -> Result<()> {
    // Set cwd and settings only in the child; no process-global test mutations.
    if std::env::var_os("VIBE_BASELINE_TEST_CHILD").is_none() {
        let tmp = tempfile::tempdir()?;
        let result = Command::new(std::env::current_exe()?)
            .args(["--exact", "local_baseline_selection", "--nocapture"])
            .current_dir(tmp.path())
            .env("VIBE_BASELINE_TEST_CHILD", "1")
            .env("HOME", tmp.path())
            .env("USERPROFILE", tmp.path())
            .env("VIBE_SETTINGS", tmp.path().join("settings"))
            .output()?;
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        return Ok(());
    }
    let workspace = std::env::current_dir()?;
    let roots = [
        PathBuf::from("missing-registry"),
        PathBuf::from("registry"),
        PathBuf::from("second"),
    ];
    let v19 = Path::new("registry/org.acme/auth/v1.9.0");
    let v110 = Path::new("registry/org.acme/auth/v1.10.0");
    let v2 = Path::new("registry/org.acme/auth/v2.0.0");
    let other = Path::new("registry/org.other/auth/v1.11.0");
    package(v19, "org.acme", "1.9.0", "Nine")?;
    package(v110, "org.acme", "1.10.0", "Ten")?;
    package(v2, "org.acme", "2.0.0", "Candidate")?;
    package(other, "org.other", "1.11.0", "Other")?;
    let candidate = inventory(v2)?;
    let previous = inventory(v110)?;
    assert_ne!(previous.anchors, candidate.anchors);
    let find = |against| local_baseline(&candidate, against, &roots, &workspace);
    let settings = workspace.join("settings");
    templates::install(Arc::new(TemplateLayer::http(
        &settings,
        Duration::from_secs(900),
        Posture::Offline,
    )));
    let template = Path::new("registry/org.acme/auth/v0.1.0");
    fs::create_dir_all(template)?;
    fs::write(
        template.join("vibe.toml"),
        "[package]\nname='auth'\ngroup='org.acme'\nkind='app'\nversion='0.1.0'\ntemplate=true\n[application]\nid='auth'\n[template.versions]\nkind='list'\n[[template.versions.item]]\nversion='1.99.0'\n",
    )?;
    let before = snapshot()?;
    assert_eq!(find(None)?, previous);
    assert_eq!(find(Some("1.9.0"))?, inventory(v19)?);
    assert_eq!(find(Some("registry/org.acme/auth/v1.10.0"))?, previous);
    assert_eq!(
        find(Some("registry/org.acme/auth/v1.9.0/vibe.toml"))?,
        inventory(v19)?
    );
    for value in [
        "1.99.0",
        "1.8.0",
        "registry/org.other/auth/v1.11.0",
        "missing/path",
    ] {
        refused(find(Some(value)));
    }
    refused(local_baseline(&candidate, None, &[], &workspace));
    assert!(!Path::new("registry/org.acme/auth/v1.99.0").exists());
    assert_eq!(before, snapshot()?);

    let cached = settings.join("cache/org.acme/auth/v1.10.0");
    package(&cached, "org.acme", "1.10.0", "Cached")?;
    package(
        Path::new("second/org.acme/auth/v1.10.0"),
        "org.acme",
        "1.10.0",
        "Second",
    )?;
    let before = snapshot()?;
    assert_eq!(find(None)?, previous);
    assert_eq!(
        local_baseline(&candidate, None, &[], &workspace)?,
        inventory(&cached)?
    );
    assert_eq!(before, snapshot()?);
    // The highest advertisement wins even if its payload is broken: neither a
    // lower version nor a duplicate in the next source can replace it.
    package(v110, "org.acme", "1.9.0", "WrongVersion")?;
    refused(find(None));
    refused(find(Some("1.10.0")));
    package(v110, "org.acme", "1.10.0", "Ten")?;
    fs::write(v110.join("spec/D.md"), [0xff])?;
    refused(find(None));
    assert_eq!(find(Some("1.9.0"))?, inventory(v19)?);
    installed_only(&workspace, &candidate)
}

fn installed_only(workspace: &Path, candidate: &Release) -> Result<()> {
    let src = workspace.join("install-input");
    package(&src, "org.acme", "1.20.0", "Installed")?;
    let manifest = src.join("vibe.toml");
    let declared = fs::read_to_string(&manifest)?
        + "[[package.sources]]\nfile='spec/D.md'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n";
    fs::write(manifest, declared)?;
    let expected = inventory(&src)?;
    let hash = vibe_registry::compute_content_hash(&src)?;
    let group = Group::parse("org.acme")?;
    fs::write(
        "vibe.toml",
        "[project]\nname='host'\nversion='1.0.0'\nspec_format='xml'\n",
    )?;
    let lock = format!(
        "[meta]\ngenerated_by='vibe'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version={CURRENT_SCHEMA_VERSION}\n[[package]]\nkind='flow'\nname='auth'\ngroup='org.acme'\nversion='1.20.0'\nsource_url='file:///absent'\ncontent_hash='{hash}'\n"
    );
    fs::write(Lockfile::FILENAME, &lock)?;
    vibedeps::materialise_with_spec_format(
        workspace,
        &group,
        "auth",
        &expected.version,
        &src,
        vibedeps::CopyMode::Copy,
        SpecFormat::Xml,
        &vibe_core::ContentHash::parse(&hash)?,
    )?;
    let slot = vibedeps::slot_abs_path(workspace, &group, "auth", &expected.version);
    fs::remove_dir_all(&src)?;
    let before = snapshot()?;
    assert_eq!(local_baseline(candidate, None, &[], workspace)?, expected);
    assert_eq!(
        local_baseline(candidate, Some("1.20.0"), &[], workspace)?,
        expected
    );
    assert_eq!(
        local_baseline(candidate, Some(slot.to_str().unwrap()), &[], workspace)?,
        expected
    );
    assert_eq!(before, snapshot()?);
    fs::write(
        Lockfile::FILENAME,
        lock.replace(&hash, &format!("sha256:{}", "a".repeat(64))),
    )?;
    refused(local_baseline(candidate, None, &[], workspace));
    Ok(())
}
