//! Ordered labels on a published change payload and its Markdown projection.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#SECTION-LABEL-LIST");

mod change_support;
mod common;

use change_support::{ChangeWorld, ID};
use std::fs;
use vibe_specdoc::{Conversion, Direction, convert, from_markdown, from_xml, unit_digest};

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#SECTION-LABEL-LIST")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#LABEL-REPEATABLE")]
fn specdoc5_cli_label_matrix() {
    let [empty, single, distinct, duplicate] = [
        (&[][..], "## R {#R kind=req}"),
        (&["a:b"][..], r#"## R {#R kind=req label="a:b"}"#),
        (
            &["a:b", "c:d"][..],
            r#"## R {#R kind=req label="a:b" label="c:d"}"#,
        ),
        (
            &["a:b", "a:b"][..],
            r#"## R {#R kind=req label="a:b" label="a:b"}"#,
        ),
    ]
    .map(|(labels, heading)| {
        let w = ChangeWorld::installed();
        w.new_change();
        let mut args = vec![
            "--json",
            "change",
            "op",
            "add",
            "--change",
            ID,
            "--target",
            "spec://org.consumer/demo/common/D#R",
            "--parent",
            "spec://org.consumer/demo/common/D",
            "--title",
            "R",
            "--kind",
            "req",
        ];
        for &label in labels {
            args.extend(["--label", label]);
        }
        let missing = w.vibe(&args);
        assert!(!missing.status.success());
        assert!(
            format!(
                "{}{}",
                String::from_utf8_lossy(&missing.stdout),
                String::from_utf8_lossy(&missing.stderr)
            )
            .contains("parent spec://org.consumer/demo/common/D is missing"),
            "{missing:?}"
        );
        let seed = w.vibe(&[
            "spec",
            "new",
            "common/D.xml",
            "--title",
            "Rules",
            "--id",
            "BASE",
            "--kind",
            "design",
        ]);
        assert!(seed.status.success(), "{seed:?}");
        let out = w.vibe(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let op = &report["operation"];
        let payload = w.change_dir(ID).join(op["payload"].as_str().unwrap());
        assert_eq!(
            payload.file_stem().unwrap().to_str().unwrap(),
            op["id"].as_str().unwrap()
        );

        let xml = fs::read_to_string(payload).unwrap();
        assert_eq!(
            xml.matches(" label=").count(),
            usize::from(!labels.is_empty())
        );
        if !labels.is_empty() {
            assert!(xml.contains(&format!(r#" label="{}""#, labels.join(" "))));
        }
        let doc = from_xml(&xml).unwrap();
        let [section] = doc.sections.as_slice() else {
            panic!("expected one payload section: {xml}")
        };
        assert_eq!(section.label, labels);
        let digest = unit_digest(section);

        let conversion = convert(&xml, Direction::ToMarkdown).unwrap();
        let Conversion::ByteStable { output } = conversion else {
            panic!("expected byte-stable conversion: {conversion:?}")
        };
        assert_eq!(output.lines().next(), Some(heading));
        let projected = from_markdown(&output).unwrap();
        assert_eq!(projected.sections, doc.sections);
        assert_eq!(unit_digest(&projected.sections[0]), digest);
        digest
    });
    assert_ne!(empty, single);
    assert_ne!(distinct, duplicate);
}
