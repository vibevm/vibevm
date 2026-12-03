//! Exercise the adapter with the real vibe binary and a disposable consumer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
#[path = "../src/commands/workflow/upgrade_preview.rs"]
mod upgrade_preview;
use anyhow::Result;
use serde_json::json;
use std::{fs, path::Path};
use upgrade_preview::{Preview, inventory};

const MANIFEST: &str = r#"package = {group="org.example",name="consumer",version="0.1.0",kind="tool",authors=["Fixture"],license="UPL-1.0",description="fixture",keywords=["fixture"]}
skill = [{name="demo", path="skills/demo", include=["SKILL.md","references/**"]}]
"#;
const URI: &str = "spec://org.example/consumer/selection";
const MD: &str = concat!(
    "@fact:Code live @requires:implementation,verification <status stage=\"impl\" state=\"done\" action=\"rework\" actionstage=\"test\" audience=\"dev\"/>\n\n",
    "@fact:Plan plan @requires:plan @status:spec/done\n\n",
    "@fact:External issue @requires:external <status stage=\"spec\" state=\"done\" ref=\"ticket:1\"/>\n\n",
    "@fact:Old retired @status:spec/void\n\n",
);

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
fn upgrade_preview_binds_bytes_and_skill_projection() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(root.join("vibe.toml"), MANIFEST)?;
    fs::write(root.join("historical.md"), "not selected\n")?;
    let project = vibe_safefs::Project::open(root)?;
    let preview = Preview {
        project: &project,
        binary: Path::new(env!("CARGO_BIN_EXE_vibe")),
    };
    let md = vibe_specdoc::to_markdown(&vibe_specdoc::from_markdown(MD)?);
    fs::write(root.join("selection.md"), &md)?;
    let expected = inventory(URI, &md, false)?;
    assert_eq!(expected.len(), 4);
    let rows = json!({
        "Code": {"status":"impl/done","requires":"implementation,verification","action":"rework","actionstage":"test","audience":["dev"],"ref":null,"terminal":"pending"},
        "Plan": {"status":"spec/done","requires":"plan","action":null,"actionstage":null,"audience":null,"ref":null,"terminal":"terminal"},
        "External": {"status":"spec/done","requires":"external","action":null,"actionstage":null,"audience":null,"ref":"ticket:1","terminal":"pending"},
        "Old": {"status":"spec/void","requires":null,"action":null,"actionstage":null,"audience":null,"ref":null,"terminal":"unclassified"}
    });
    for (id, row) in rows.as_object().unwrap() {
        assert_eq!(expected[&format!("{URI}#{id}")], *row);
    }
    for (file, to) in [("selection.md", "xml"), ("selection.xml", "markdown")] {
        let p = preview.conversion(file, to)?;
        let xml = to == "markdown";
        assert!(!p.byte_loss);
        assert_eq!(p.reverse, p.original);
        for (text, kind) in [(&p.original, xml), (&p.output, !xml), (&p.reverse, xml)] {
            assert_eq!(inventory(URI, text, kind)?, expected);
        }
        assert_eq!(p.facts, expected);
        let target = root.join(&p.target);
        fs::write(&target, "occupied")?;
        assert!(preview.apply_conversion(&p, true).is_err());
        assert_eq!(fs::read(&target)?, b"occupied");
        fs::remove_file(&target)?;
        for (old, new) in [
            ("implementation,verification", "verification,implementation"),
            ("rework", "drift"),
            ("test", "doc"),
            ("dev", "agent"),
            ("ticket:1", "ticket:2"),
            ("Code", "Lost"),
            ("spec/void", "spec/done"),
        ] {
            let mut altered = preview.conversion(file, to)?;
            altered.output = altered.output.replace(old, new);
            assert_ne!(altered.output, p.output);
            assert!(preview.apply_conversion(&altered, true).is_err());
            assert!(!target.exists());
        }
        fs::write(
            root.join(file),
            p.original
                .replace("implementation,verification", "verification,implementation"),
        )?;
        assert!(preview.conversion(file, to).is_err());
        fs::write(root.join(file), &p.original)?;
        preview.apply_conversion(&p, false)?;
        assert_eq!(
            inventory(URI, &fs::read_to_string(&target)?, !xml)?,
            expected
        );
        assert_eq!(fs::read(&target)?, p.output.as_bytes());
        assert!(!root.join(file).exists());
    }
    fs::write(root.join("selection.md"), md.replace('\n', "\r\n"))?;
    let loss = preview.conversion("selection.md", "xml")?;
    assert!(loss.byte_loss && loss.reverse != loss.original);
    assert!(preview.apply_conversion(&loss, false).is_err());
    preview.apply_conversion(&loss, true)?;
    fs::write(
        root.join("bad.xml"),
        r#"<spec xmlns="https://vibevm.org/spec/1"><section id="bad id" title="Bad"/></spec>"#,
    )?;
    let error = preview.conversion("bad.xml", "markdown").unwrap_err();
    assert!(error.to_string().contains("IR-divergent"), "{error}");
    assert!(!root.join("bad.md").exists());
    assert!(preview.conversion("", "xml").is_err());
    fs::create_dir(root.join("directory.md"))?;
    assert!(preview.conversion("directory.md", "xml").is_err());
    assert_eq!(fs::read(root.join("historical.md"))?, b"not selected\n");

    let src = root.join("skills/demo");
    fs::create_dir_all(src.join("references"))?;
    fs::write(src.join("SKILL.md"), "selected")?;
    fs::write(src.join("references/guide.md"), "guide")?;
    fs::write(src.join("private.txt"), "excluded")?;
    for name in ["", "all"] {
        assert!(preview.skill(name, "claude").is_err());
    }
    for agent in ["", "all", "cursor", "user", "both"] {
        assert!(preview.skill("demo", agent).is_err());
    }
    let skill = preview.skill("demo", "claude")?;
    assert_eq!(skill.report["status"], "would-create");
    let dest = root.join(&skill.destination);
    assert!(!dest.exists());
    fs::write(src.join("SKILL.md"), "stale")?;
    assert!(preview.apply_skill(&skill).is_err());
    assert!(!dest.exists());
    fs::write(src.join("SKILL.md"), "selected")?;
    assert_eq!(preview.apply_skill(&skill)?["status"], "created");
    assert_eq!(fs::read(dest.join("SKILL.md"))?, b"selected");
    assert_eq!(fs::read(dest.join("references/guide.md"))?, b"guide");
    assert!(!dest.join("private.txt").exists());
    assert!(!root.join(".cursor").exists());
    let again = preview.skill("demo", "claude")?;
    assert_eq!(preview.apply_skill(&again)?["status"], "unchanged");
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir()?;
        std::os::unix::fs::symlink(outside.path(), root.join(".agents"))?;
        assert!(preview.skill("demo", "codex").is_err());
        assert!(fs::read_dir(outside.path())?.next().is_none());
    }
    Ok(())
}
