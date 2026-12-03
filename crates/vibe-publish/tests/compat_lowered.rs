//! Published lowered documents belong to the baseline only by manifest membership.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use std::{collections::BTreeMap, fs, path::Path};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest, ManifestDocument, Space};
use vibe_publish::compat::{AnchorState, inventory};
use vibe_specdoc::UnitKind;
use vibe_workspace::vibedeps::sha256_bytes;

const PACKAGE: &str = "[package]\nname='auth'\ngroup='org.acme'\nversion='1.0.0'\nkind='flow'\n\n[[package.sources]]\ndirectory='upstream'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\n";
const XML: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Session</title><Idle title="Idle" kind="req"/><Gone title="Gone"><status stage="spec" state="void"/></Gone></spec>"#;
const PROSE: &str = "Original upstream text\n";

fn paths(root: &Path) -> Vec<std::path::PathBuf> {
    walkdir::WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .map(|entry| entry.unwrap().into_path())
        .collect()
}

#[test]
fn lowered_baseline_only() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mount = root.join(vibe_core::manifest::mount_directory("openspec"));
    let upstream = root.join("upstream/specs/session/spec.md");
    fs::create_dir_all(upstream.parent().unwrap())?;
    fs::write(&upstream, PROSE)?;
    fs::write(root.join("vibe.toml"), PACKAGE)?;
    let mut tree = LoweredManifest {
        schema: 1,
        recipe: "openspec/2.2#1".into(),
        converter_recipe: vibe_specdoc::CONVERTER_RECIPE.into(),
        source_directory: "upstream".into(),
        documents: Vec::new(),
    };
    for (path, space, change) in [
        ("draft", Space::Change, Some("draft")),
        ("former", Space::Closed, Some("former")),
        ("session", Space::Baseline, None),
    ] {
        fs::create_dir_all(&mount)?;
        fs::write(mount.join(format!("{path}.xml")), XML)?;
        tree.documents.push(ManifestDocument {
            path: path.into(),
            space,
            change: change.map(str::to_owned),
            source: "specs/session/spec.md".into(),
            source_sha256: format!("sha256:{}", sha256_bytes(PROSE.as_bytes())),
            output_sha256: format!("sha256:{}", sha256_bytes(XML.as_bytes())),
            units: Vec::new(),
        });
    }
    let manifest = mount.join(LOWERED_MANIFEST_FILE);
    fs::write(&manifest, tree.to_toml())?;
    fs::write(mount.join("unlisted.xml"), XML)?;
    let before = paths(root);
    let expected = BTreeMap::from([
        (
            "spec://org.acme/auth/openspec/session#Gone".into(),
            AnchorState::Void(None),
        ),
        (
            "spec://org.acme/auth/openspec/session#Idle".into(),
            AnchorState::Live(Some(UnitKind::Req)),
        ),
    ]);
    assert_eq!(inventory(root)?.anchors, expected);
    fs::write(upstream, "Changed after publication\n")?;
    assert_eq!(inventory(root)?.anchors, expected);
    assert_eq!(paths(root), before);

    let xml = mount.join("session.xml");
    fs::write(&xml, XML.replace("Idle", "Other"))?;
    assert!(inventory(root).is_err());
    fs::remove_file(&xml)?;
    assert!(inventory(root).is_err());
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir()?;
        let copy = outside.path().join("session.xml");
        fs::write(&copy, XML)?;
        std::os::unix::fs::symlink(copy, &xml)?;
        assert!(inventory(root).is_err());
        fs::remove_file(&xml)?;
    }
    fs::write(&xml, XML)?;
    for bad in ["../escape", "DRAFT", "draft"] {
        let mut invalid = tree.clone();
        invalid.documents[1].path = bad.into();
        invalid.documents.sort_by(|a, b| a.path.cmp(&b.path));
        fs::write(&manifest, invalid.to_toml())?;
        assert!(inventory(root).is_err(), "accepted {bad}");
    }
    fs::remove_file(manifest)?;
    assert!(inventory(root).is_err());
    Ok(())
}
