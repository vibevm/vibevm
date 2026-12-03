//! Successor inventory across original, lowered and materialized inputs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS");
use super::*;
use std::fs;
use vibe_core::manifest::{CURRENT_SCHEMA_VERSION, SpecFormat};
use vibedeps::{SlotFile, SlotFileDisposition::*, SlotRecord, sha256_bytes};

const D: &str = r##"<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title><Z title="Z"><status stage="impl" state="void" ref="#B"/></Z><A title="A"><status stage="spec" state="void" ref="spec://org.other/pkg/T#X"/></A><Gone title="Gone"><status stage="spec" state="void"/></Gone></spec>"##;
const HOST: &str =
    "[project]\nname='auth'\ngroup='org.acme'\nversion='1.0.0'\nspec_format='markdown'\n";
const DECL: &str = "file='vibevm/vibespecs/D.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n";
const LOWER: &str = "[[project.sources]]\ndirectory='upstream'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='mirror'\n";
fn put(root: &Path, path: &str, body: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, body).unwrap();
}
fn expected(doc: &str) -> Vec<RenamedAnchor> {
    let doc = format!("spec://{doc}");
    [
        ("A", "spec://org.other/pkg/T#X".into()),
        ("Z", format!("{doc}#B")),
    ]
    .into_iter()
    .map(|(id, heir_uri)| RenamedAnchor {
        old_uri: format!("{doc}#{id}"),
        heir_uri,
        document: doc.clone(),
    })
    .collect()
}
#[test]
fn successor_rows_cross_coordinates() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    put(root, "vibe.toml", HOST);
    let src = "vibevm/vibespecs/D.xml";
    put(root, src, D);
    put(root, "vibevm/vibespecs/boot/STATIC.xml", D);
    put(
        root,
        "vibevm/vibespecs/boot/INDEX.md",
        &format!("static='STATIC.xml'\n# {D}\n"),
    );
    let mut tree = super::super::build_tree(root)?;
    assert!(tree.boot.renamed_anchors.is_empty());
    enrich_boot(root, &mut tree)?;
    assert_eq!(tree.boot.renamed_anchors, expected("org.acme/auth/D"));
    put(root, "vibe.toml", &format!("{HOST}sources=[]\n"));
    enrich_boot(root, &mut tree)?;
    assert!(tree.boot.renamed_anchors.is_empty());
    put(
        root,
        "vibe.toml",
        &format!("{HOST}[[project.sources]]\n{DECL}{LOWER}"),
    );
    put(root, "vibevm/vibespecs/decoy.xml", "<broken");
    let mount = root.join(mount_directory("mirror"));
    let hash = format!("sha256:{}", sha256_bytes(D.as_bytes()));
    let record = format!(
        "schema=1\nrecipe='openspec/2.2#1'\nconverter_recipe='published'\nsource_directory='upstream'\n[[document]]\npath='base'\nspace='baseline'\nsource='specs/base/spec.md'\nsource_sha256='{hash}'\noutput_sha256='{hash}'\n"
    );
    put(&mount, LOWERED_MANIFEST_FILE, &record);
    put(&mount, "base.xml", D);
    put(&mount, "neighbor.xml", "<broken");
    put(
        root,
        "vibe.lock",
        &format!(
            "[meta]\ngenerated_by='vibe'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version={CURRENT_SCHEMA_VERSION}\n[[package]]\nkind='flow'\nname='rules'\ngroup='org.dep'\nversion='1.0.0'\nsource_url='file:///absent'\ncontent_hash='{hash}'\n"
        ),
    );
    let slot = root
        .join(layout::current_vibedeps_root())
        .join("org.dep.rules/1.0.0");
    let manifest = format!(
        "[package]\nname='rules'\ngroup='org.dep'\nversion='1.0.0'\nkind='flow'\n[[package.sources]]\n{DECL}"
    );
    let md = vibe_specdoc::to_markdown(&vibe_specdoc::from_xml(D)?);
    let output = "vibevm/vibespecs/D.md";
    put(&slot, output, &md);
    put(&slot, "vibe.toml", &manifest);
    put(&slot, "vibevm/vibespecs/neighbor.xml", D);
    let files = [
        ("vibe.toml", "vibe.toml", &manifest, Copied),
        (output, src, &md, Converted),
    ]
    .into_iter()
    .map(|(path, source, body, d)| SlotFile {
        path: path.into(),
        source: Some(source.into()),
        sha256: sha256_bytes(body.as_bytes()),
        disposition: Some(d),
    })
    .collect();
    let record = SlotRecord {
        schema: 1,
        source_hash: vibe_core::ContentHash::parse(&hash)?,
        spec_format: SpecFormat::Markdown,
        converter_recipe: Some(vibe_specdoc::CONVERTER_RECIPE.into()),
        derived_hash: Some(vibe_core::ContentHash::parse(&hash)?),
        overlay_hash: None,
        files,
    };
    vibedeps::write_slot_record(&slot, &record).map_err(anyhow::Error::msg)?;
    let mut tree = super::super::build_tree_bound(root, SpecFormat::Markdown)?;
    enrich_boot(root, &mut tree)?;
    assert_eq!(
        tree.boot.renamed_anchors,
        [
            "org.acme/auth/D",
            "org.acme/auth/mirror/base",
            "org.dep/rules/D"
        ]
        .into_iter()
        .flat_map(expected)
        .collect::<Vec<_>>()
    );
    put(root, src, "<broken");
    assert!(enrich_boot(root, &mut tree).is_err());
    Ok(())
}
