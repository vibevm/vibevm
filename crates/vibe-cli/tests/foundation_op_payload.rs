specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-ADD");
mod common;
use serde_json::Value;
use std::{fs, path::PathBuf};
use vibe_specdoc::{from_xml, unit_digest};
const DOC: &str = "spec://local.demo/demo/common/PROP-021";
const XML: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Rules</title><section id="A" title="Alpha" kind="req"><section id="CHILD" title="Child" kind="scenario"></section></section></spec>"#;
struct World(tempfile::TempDir, common::UserScratch);
impl World {
    fn new() -> Self {
        let w = Self(tempfile::tempdir().unwrap(), common::UserScratch::new());
        fs::write(
            w.path("vibe.toml"),
            "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n",
        )
        .unwrap();
        w.run("change new --title Rules --id rules", true);
        w
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
    fn run(&self, args: &str, ok: bool) -> Value {
        let output = self
            .1
            .vibe()
            .current_dir(self.0.path())
            .arg("--json")
            .args(args.split_whitespace())
            .output()
            .unwrap();
        assert_eq!(output.status.success(), ok, "{args}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap_or(Value::Null)
    }
    fn op(&self, verb: &str, flags: &str, ok: bool) -> Value {
        self.run(
            &format!("change op {verb} --change rules --target {DOC}#A {flags}"),
            ok,
        )
    }
    fn payload(&self, id: &str) -> PathBuf {
        self.path(&format!("vibevm/vibespecs/changes/rules/payload/{id}.xml"))
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-ADD")]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID"
)]
fn foundation_payload_classes_add() {
    let w = World::new();
    w.op("add", &format!("--parent {DOC} --title Alpha"), false);
    w.run(
        "spec new common/PROP-021-rules.xml --title Rules --id BASE --kind design",
        true,
    );
    let add = |args: &str| w.op("add", &format!("--parent {DOC} --title Alpha {args}"), true);
    for (flags, labels, digest) in [
        (
            "",
            "",
            "sha256:b5aca58bf1f65e90ae8fb4336a4c89d8e6ea11d0594c09b2df7dd0a5ec57f1bf",
        ),
        (
            "--label a:b",
            " label=\"a:b\"",
            "sha256:8ecf1bfbfa197e61815bb6fb40878d320ce7c4cc5ab4c5352f2e05c1bd308a86",
        ),
    ] {
        let r = add(flags);
        let id = r["operation"]["id"].as_str().unwrap();
        let expected = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <A title=\"Alpha\"{labels}>\n  </A>\n</spec>\n"
        );
        let saved = fs::read_to_string(w.payload(id)).unwrap();
        assert_eq!(saved, expected);
        assert_eq!(unit_digest(&from_xml(&saved).unwrap().sections[0]), digest);
    }
    add(&format!(
        "--op-id op-custom --label a:b --label c:d --label a:b --relates refines={DOC}#B --relates serves={DOC}#C"
    ));
    let raw = fs::read_to_string(w.payload("op-custom")).unwrap();
    assert_eq!(raw.matches(" label=").count(), 1);
    assert!(raw.contains("label=\"a:b c:d a:b\""));
    let s = &from_xml(&raw).unwrap().sections[0];
    assert_eq!(s.label, ["a:b", "c:d", "a:b"]);
    assert_eq!(
        s.relations
            .iter()
            .map(|r| format!("{}={}", r.verb, r.target))
            .collect::<Vec<_>>(),
        [format!("refines={DOC}#B"), format!("serves={DOC}#C")]
    );
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RETEXT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE")]
fn foundation_payload_classes_live() {
    for ext in ["xml", "md"] {
        let w = World::new();
        let path = format!("common/PROP-021-rules.{ext}");
        let path_on_disk = w.path(&format!("vibevm/vibespecs/{path}"));
        if ext == "md" {
            use std::io::Write;
            writeln!(fs::OpenOptions::new().append(true).open(w.path("vibe.toml")).unwrap(),"[[project.sources]]\nfile='vibevm/vibespecs/{path}'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'").unwrap();
        }
        w.run(
            &format!("spec new {path} --title Rules --id A --kind design"),
            true,
        );
        w.op("replace", "--from-current", true);
        let raw = fs::read_to_string(&path_on_disk).unwrap();
        let current = if ext == "xml" {
            from_xml(&raw)
        } else {
            vibe_specdoc::from_markdown(&raw)
        }
        .unwrap();
        let saved = |id| {
            from_xml(&fs::read_to_string(w.payload(id)).unwrap())
                .unwrap()
                .sections
                .remove(0)
        };
        assert_eq!(
            unit_digest(&current.sections[0]),
            unit_digest(&saved("op-001"))
        );
        if ext == "md" {
            continue;
        }
        fs::write(&path_on_disk, vibe_specdoc::to_xml(&from_xml(XML).unwrap())).unwrap();
        fs::write(w.path("body"), "one < two\r\n\r\nthree").unwrap();
        w.op("replace", "--from-current --body text", true);
        let mut original = from_xml(XML).unwrap().sections.remove(0);
        let replaced = saved("op-002");
        original.blocks = replaced.blocks.clone();
        assert_eq!(replaced, original);
        // Fold the retext in isolation against the unchanged live source.
        fs::remove_file(
            w.payload("op-001")
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("delta.toml"),
        )
        .unwrap();
        w.op("retext", "--body-file body --op-id op-retext", true);
        let retext = saved("op-retext");
        assert_eq!(retext.blocks.len(), 2);
        assert!(retext.title.is_empty() && retext.sections.is_empty());
        w.run("change pin rules", true);
        w.run("change apply rules", true);
        original.blocks = retext.blocks;
        assert_eq!(
            from_xml(&fs::read_to_string(path_on_disk).unwrap())
                .unwrap()
                .sections[0],
            original
        );
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE")]
fn foundation_payload_classes_file() {
    let w = World::new();
    let watched = common::leftovers::Watched::default().root("project", w.0.path());
    let refuse = |flags: &str| {
        let before = watched.snapshot();
        let r = w.op("replace", flags, false);
        assert_eq!(before, watched.snapshot());
        r
    };
    assert_eq!(
        refuse("--from-current")["diagnostics"][0]["code"],
        "target-missing"
    );
    fs::write(w.path("input"), XML).unwrap();
    w.op("replace", "--payload-file input", true);
    let bytes = fs::read(w.payload("op-001")).unwrap();
    let doc = from_xml(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert!(doc.title.is_none());
    assert_eq!(doc.sections, from_xml(XML).unwrap().sections);
    fs::write(w.payload("op-002"), bytes).unwrap();
    assert_eq!(
        refuse("--payload-file input")["diagnostics"][0]["code"],
        "target-exists"
    );
    fs::remove_file(w.payload("op-002")).unwrap();
    for flag in [
        "--from-current",
        "--title X",
        "--kind req",
        "--key K",
        "--label a:b",
        "--body text",
        "--body-file body",
    ] {
        refuse(&format!("--payload-file input {flag}"));
    }
    refuse("--body text --body-file body");
    for content in [
        "",
        "<p>extra</p><A title='a'/>",
        "<status stage='spec' state='done'/><A title='a'/>",
        "<A title='a'/><B title='b'/>",
        "<B title='b'/>",
        "<A title='a'><B kind='bad'/></A>",
    ] {
        fs::write(
            w.path("input"),
            format!("<spec xmlns='https://vibevm.org/spec/1'>{content}</spec>"),
        )
        .unwrap();
        refuse("--payload-file input");
    }
}
