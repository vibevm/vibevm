//! Release inventory uses only public baseline sections.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use std::{collections::BTreeMap, fs, path::Path, sync::Arc};
use vibe_core::manifest::{CURRENT_SCHEMA_VERSION, Lockfile, SpecFormat};
use vibe_publish::compat::{
    AnchorState::{Live, Void},
    inventory, inventory_installed, inventory_legacy_slot,
};
use vibe_spec::{FileResolver, InstalledSourceExpectation, SelectedPackage, SelfCoordinate};
use vibe_specdoc::UnitKind;
use vibe_workspace::vibedeps::{self, SlotFile, SlotFileDisposition, SlotRecord, sha256_bytes};

const HEADER: &str = "[package]\nname='auth'\ngroup='org.acme'\nversion='1.2.0'\nkind='flow'\n";
const DECL: &str = "[[package.sources]]\nfile='spec/D.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n";
const D: &str = r##"<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title><Plain title="P"><p><F fact="true">Text</F></p></Plain><Old title="O"><status stage="impl" state="void" ref="#Plain"/></Old></spec>"##;
const MD: &str = "# D {#root}\n\n## P {#Plain}\n\n@fact:F Text\n\n## O {#Old}\n@status:impl/void ref=\"#Plain\"\n";
const REQ: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><Need title="N" kind="req"/></spec>"#;

fn put(root: &Path, path: &str, body: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, body).unwrap();
}

#[test]
fn doc_vocabulary_and_skill_content_have_distinct_inventory_boundaries() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let skill = "[[skill]]\nname='guide'\npath='spec/skills/guide'\n";
    put(root, "vibe.toml", &format!("{HEADER}{skill}"));
    put(
        root,
        "spec/skills/guide/SKILL.md",
        "---\nname: guide\n---\n",
    );
    put(root, "spec/skills/guidebook/R.xml", REQ);
    assert_eq!(inventory(root)?.anchors.len(), 1);
    let note = D.replace("<p>", "<note kind=\"tip\">Read this first.</note><p>");
    put(root, "spec/D.xml", &note);
    assert!(inventory(root).is_err());
    let header = HEADER.replace("kind='flow'", "kind='doc'");
    put(
        root,
        "vibe.toml",
        &format!(
            "{header}title='Guide'\nabstract='Using the package.'\n[[documents]]\npackage='org.acme/tool'\nversion='^1'\n{skill}"
        ),
    );
    assert_eq!(inventory(root)?.anchors.len(), 3);
    Ok(())
}

#[test]
fn native_public_sections() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    put(root, "vibe.toml", HEADER);
    put(root, "spec/R.xml", REQ);
    for path in [
        "spec/changes/open/D.xml",
        "spec/changes/closed/D.xml",
        "spec/archive/D.xml",
        "spec/boot/STATIC.xml",
        "spec/vibedeps/other/1.0.0/D.xml",
        "vibevm/vibedeps/other/1.0.0/spec/D.xml",
    ] {
        put(root, path, D);
    }
    let prefix = "spec://org.acme/auth";
    let plain = format!("{prefix}/D#Plain");
    let anchors = BTreeMap::from([
        (format!("{prefix}/D#Old"), Void(Some(plain.clone()))),
        (plain, Live(None)),
    ]);
    let mut baseline = anchors.clone();
    baseline.insert(format!("{prefix}/R#Need"), Live(Some(UnitKind::Req)));
    for (path, body) in [("spec/D.md", MD), ("spec/D.xml", D)] {
        put(root, path, body);
        let release = inventory(root)?;
        assert_eq!(release.coordinate, "org.acme/auth");
        assert_eq!(release.version, semver::Version::new(1, 2, 0));
        assert_eq!(release.anchors, baseline);
        fs::remove_file(root.join(path))?;
    }
    put(root, "spec/D.xml", D);
    put(root, "vibe.toml", &format!("{HEADER}sources=[]\n"));
    assert!(inventory(root)?.anchors.is_empty());
    put(root, "vibe.toml", &format!("{HEADER}{DECL}"));
    let original = inventory(root)?;
    assert_eq!(original.anchors, anchors);
    put(
        root,
        "spec/D.xml",
        &D.replace("<Old title=", "<Plain title=")
            .replace("</Old>", "</Plain>"),
    );
    assert!(inventory(root).is_err());
    put(root, "spec/D.xml", "<broken");
    assert!(inventory(root).is_err());
    drop(dir);
    installed(original)
}

fn installed(original: vibe_publish::compat::Release) -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let project = Arc::new(vibe_safefs::Project::open(root)?);
    let hash = format!("sha256:{}", "a".repeat(64));
    let lock = Lockfile::parse_str(&format!(
        "[meta]\ngenerated_by='vibe'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version={CURRENT_SCHEMA_VERSION}\n[[package]]\nkind='flow'\nname='auth'\ngroup='org.acme'\nversion='1.2.0'\nsource_url='file:///absent'\ncontent_hash='{hash}'\n"
    ))?;
    let locked = &lock.packages[0];
    let rel = vibedeps::slot_rel_path(&locked.group, "auth", &locked.version);
    let slot = root.join(&rel);
    put(&slot, "vibe.toml", HEADER);
    put(&slot, "spec/D.md", MD);
    assert_eq!(inventory_legacy_slot(root, locked)?, original);
    let manifest = format!("{HEADER}{DECL}");
    put(&slot, "vibe.toml", &manifest);
    put(&slot, "spec/R.xml", REQ);
    let expected = InstalledSourceExpectation {
        group: locked.group.clone(),
        name: "auth".into(),
        version: "1.2.0".into(),
        kind: locked.kind,
        source_hash: locked.content_hash.clone(),
        materialized_format: SpecFormat::Markdown,
    };
    let record = SlotRecord {
        schema: 1,
        source_hash: locked.content_hash.clone(),
        spec_format: SpecFormat::Markdown,
        converter_recipe: Some(vibe_specdoc::CONVERTER_RECIPE.into()),
        derived_hash: Some(locked.content_hash.clone()),
        overlay_hash: None,
        files: vec![
            SlotFile {
                path: "spec/D.md".into(),
                source: Some("spec/D.xml".into()),
                sha256: sha256_bytes(MD.as_bytes()),
                disposition: Some(SlotFileDisposition::Converted),
            },
            SlotFile {
                path: "vibe.toml".into(),
                source: Some("vibe.toml".into()),
                sha256: sha256_bytes(manifest.as_bytes()),
                disposition: Some(SlotFileDisposition::Copied),
            },
        ],
    };
    vibedeps::write_slot_record(&slot, &record).map_err(anyhow::Error::msg)?;
    let held = project.dir(&rel.split('/').collect::<Vec<_>>(), false)?;
    let binding = vibedeps::prepare_declared_query_read(&project, &held, &rel, &expected)?.unwrap();
    let selected = BTreeMap::from([(
        ("org.acme".into(), "auth".into()),
        SelectedPackage::new("1.2.0", &slot),
    )]);
    let resolver = FileResolver::with_selected_world(
        root,
        root,
        selected,
        SelfCoordinate::new(None, "host".into()),
    );
    assert!(inventory_installed(&resolver, locked).is_err());
    assert!(inventory_legacy_slot(root, locked).is_err());
    let resolver = resolver.with_installed_source_bindings(project, vec![binding], None)?;
    assert_eq!(inventory_installed(&resolver, locked)?, original);
    let mut wrong = locked.clone();
    wrong.version.patch += 1;
    assert!(inventory_installed(&resolver, &wrong).is_err());
    put(&slot, "spec/D.md", "stale");
    assert!(inventory_installed(&resolver, locked).is_err());
    Ok(())
}
