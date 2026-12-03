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
const SRC: &str = "vibevm/vibespecs/D.xml";
const WRAPPED: &str = r##"<spec xmlns="https://vibevm.org/spec/1"><title>D</title>
<Live title="Heir"><table><tr><td>wrapped
cell</td></tr></table></Live>
<section title="Outer"><section id="Old" title="Old"><status stage="spec" state="void" ref="#Heir"/></section></section>
<Former title="Former" status="impl/void" ref="spec://org.other/pkg/T#X"/>
<SectionFact title="Fact" fact="true" status="spec/void" ref="#Ignored"/>
<Gone title="Gone" status="spec/void"/>
</spec>"##;

#[test]
fn projections_are_not_spec_documents() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let recipe = "---\nname: build\n---\n# Build\n@status:spec/done\n@status:impl/work\n";
    assert!(vibe_specdoc::from_markdown(recipe).is_err());
    put(
        root,
        "vibe.toml",
        "[package]\ngroup='org.acme'\nname='recipes'\nversion='1.0.0'\nkind='flow'\n[[skill]]\nname='build'\npath='vibevm/vibespecs/custom/build'\n",
    );
    for path in [
        "skills/inspect/SKILL.md",
        "skills/inspect/references/details.md",
        "agents/review.md",
        "custom/build/SKILL.md",
    ] {
        put(root, &format!("vibevm/vibespecs/{path}"), recipe);
    }
    let mut tree = super::super::build_tree(root)?;
    enrich_boot(root, &mut tree)?;
    put(root, "vibevm/vibespecs/custom/builder/D.md", recipe);
    assert!(enrich_boot(root, &mut tree).is_err());
    Ok(())
}

#[test]
fn legacy_xml_recovers_section_successors_only() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    // Even without legacy status attributes, the wrapped cell is not SpecDoc.
    let table = WRAPPED.split_once("<section").unwrap().0.to_owned() + "</spec>";
    assert!(vibe_specdoc::from_xml(&table).is_err());
    put(root, "vibe.toml", HOST);
    put(root, SRC, WRAPPED);
    let mut tree = super::super::build_tree(root)?;
    enrich_boot(root, &mut tree)?;
    let document = "spec://org.acme/auth/D";
    let expected = [
        ("Former", "spec://org.other/pkg/T#X"),
        ("Old", "spec://org.acme/auth/D#Heir"),
    ]
    .map(|(old, heir)| RenamedAnchor {
        old_uri: format!("{document}#{old}"),
        heir_uri: heir.into(),
        document: document.into(),
    });
    assert_eq!(tree.boot.renamed_anchors, expected);
    put(
        root,
        "vibe.toml",
        &format!("{HOST}[[project.sources]]\n{DECL}"),
    );
    assert!(enrich_boot(root, &mut tree).is_err());
    Ok(())
}

#[test]
fn malformed_xml_retains_strict_error_in_both_source_modes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for manifest in [
        HOST.to_owned(),
        format!("{HOST}[[project.sources]]\n{DECL}"),
    ] {
        put(root, "vibe.toml", &manifest);
        let mut tree = super::super::build_tree(root)?;
        for malformed in [
            "<broken",
            "<other>",
            "<spec><a></spec>",
            "<a/><b/>",
            "<spec bad=oops/>",
            "<1bad/>",
        ] {
            put(root, SRC, malformed);
            let strict = vibe_specdoc::from_xml(malformed).unwrap_err();
            let err = enrich_boot(root, &mut tree).unwrap_err();
            assert_eq!(err.to_string(), format!("parsing {SRC}"));
            assert_eq!(err.root_cause().to_string(), strict.to_string());
        }
    }
    Ok(())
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
    let lowered_record = format!(
        "schema=1\nrecipe='openspec/2.2#1'\nconverter_recipe='published'\nsource_directory='upstream'\n[[document]]\npath='base'\nspace='baseline'\nsource='specs/base/spec.md'\nsource_sha256='{hash}'\noutput_sha256='{hash}'\n"
    );
    put(&mount, LOWERED_MANIFEST_FILE, &lowered_record);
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
    let wrapped_hash = format!("sha256:{}", sha256_bytes(WRAPPED.as_bytes()));
    put(&mount, "base.xml", WRAPPED);
    put(
        &mount,
        LOWERED_MANIFEST_FILE,
        &lowered_record.replace(&hash, &wrapped_hash),
    );
    let err = enrich_boot(root, &mut tree).unwrap_err();
    assert_eq!(
        err.root_cause().to_string(),
        vibe_specdoc::from_xml(WRAPPED).unwrap_err().to_string()
    );
    put(root, src, "<broken");
    assert!(enrich_boot(root, &mut tree).is_err());
    Ok(())
}
