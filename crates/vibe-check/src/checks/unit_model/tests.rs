//! The unit_model cell (PROP-078 ##UNIT-MODEL-CHECK).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK");

use super::UnitModelCheck;
use crate::test_support::opts;
use crate::{Check, CheckId, CheckReport, Severity, all_checks};
use std::fs;
use std::path::Path;

fn project() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    )
    .unwrap();
    project
}

fn run(root: &Path) -> CheckReport {
    let mut report = CheckReport::default();
    UnitModelCheck.run(root, &opts(), &mut report);
    report
}

#[test]
fn bad_units_are_errors_in_unit_then_condition_order() {
    let project = project();
    let common = vibe_core::layout::current_specs_root().join("common");
    let dir = project.path().join(&common);
    fs::create_dir_all(&dir).unwrap();
    for (name, body) in [
        ("GOOD.xml", GOOD),
        ("BAD.xml", BAD),
        ("BROKEN.xml", "<spec>"),
        ("NOTES.md", "# Notes\n"),
    ] {
        fs::write(dir.join(name), body).unwrap();
    }
    let lane = project
        .path()
        .join(vibe_core::layout::current_boot_static_xml());
    fs::create_dir_all(lane.parent().unwrap()).unwrap();
    fs::write(lane, LOOSE).unwrap();
    assert_bad_findings(project.path(), &common.join("BAD.xml"));
}

fn assert_bad_findings(root: &Path, expected_path: &Path) {
    let report = run(root);
    let messages: Vec<_> = report
        .findings
        .iter()
        .map(|finding| {
            assert_eq!(finding.check, CheckId::UnitModel);
            assert_eq!(finding.severity, Severity::Error);
            assert_eq!(finding.path.as_deref(), Some(expected_path));
            assert_eq!(finding.line, None);
            assert_eq!(finding.fix, None);
            finding.message.as_str()
        })
        .collect();
    assert_eq!(
        messages,
        [
            "unit `Loose` has kind `scenario`, but the section that contains it is not a unit of kind `req`",
            "unit `Loose` has a `refines` relation whose ref `spec://org.example/demo#Rule` is not a spec:// address with an anchor",
            "unit `Inner` has kind `principle` and lies inside the `scenario` unit `Nested`; a scenario contains no kinded unit",
            "unit `Inner` has kind `principle` and lies inside the `req` unit `Rule`; a principle is not part of a requirement",
            "units `Rule` and `Twin` are siblings and have the same key `Rule`",
        ]
    );
}

#[test]
fn specdoc5_model_check_twins() {
    use vibe_core::layout;
    const LOOSE_MD: &str = "## Loose {#Loose kind=scenario}";
    let md = vibe_specdoc::to_markdown(&vibe_specdoc::from_xml(BAD).unwrap());
    let common = layout::current_specs_root().join("common");
    for (name, body) in [("BAD.xml", BAD), ("BAD.md", md.as_str())] {
        let project = project();
        let root = project.path();
        let bad = common.join(name);
        for (path, text) in [
            (bad.clone(), body),
            (common.join("BROKEN.md"), "## Bad {#B kind=typo}"),
            (layout::current_vibedeps_root().join(name), body),
            (layout::current_boot_static_md(), LOOSE_MD),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        assert_bad_findings(root, &bad);
    }
    let project = project();
    let root = project.path();
    let bad = common.join("BAD.md");
    fs::create_dir_all(root.join(&common)).unwrap();
    fs::write(root.join(&bad), md).unwrap();
    for sibling in ["ordinary.md", "unselected.md"] {
        fs::write(root.join(&common).join(sibling), LOOSE_MD).unwrap();
    }
    let host = "[project]\ngroup='org.example'\nname='demo'\nversion='0.0.1'\n";
    let prefix = vibe_core::machine_json_path(&common);
    let manifest = root.join("vibe.toml");
    fs::write(&manifest, format!("{host}\n[[project.sources]]\nfile='{prefix}/BAD.md'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n\n[[project.sources]]\nfile='{prefix}/ordinary.md'\nmedia='text/markdown'\ninterpretation='commonmark'\nrole='documentation'\nloading='scan'\n")).unwrap();
    assert_bad_findings(root, &bad);
    fs::write(manifest, format!("{host}sources=[]\n")).unwrap();
    assert!(run(root).findings.is_empty());
}

#[test]
fn a_project_without_xml_specs_is_silent() {
    assert!(run(project().path()).findings.is_empty());
}

const GOOD: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Rule title=\"Rule\" kind=\"req\" key=\"Rule\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/BAD#Rule\"/>\n",
    "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Kept\"/>\n",
    "  </Rule>\n",
    "  <Least title=\"Least\" kind=\"principle\"/>\n",
    "</spec>\n",
);

const BAD: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Loose title=\"Loose\" kind=\"scenario\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo#Rule\"/>\n",
    "    <p>A scenario at the top level.</p>\n",
    "  </Loose>\n",
    "  <Rule title=\"Rule\" kind=\"req\" key=\"Rule\">\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/GOOD#Rule\"/>\n",
    "    <Nested title=\"Nested\" kind=\"scenario\">\n",
    "      <Inner title=\"Inner\" kind=\"principle\">\n",
    "        <p>A principle inside a scenario inside a requirement.</p>\n",
    "      </Inner>\n",
    "    </Nested>\n",
    "  </Rule>\n",
    "  <Twin title=\"Twin\" kind=\"req\" key=\"Rule\"/>\n",
    "</spec>\n",
);

const LOOSE: &str =
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <S title=\"S\" kind=\"scenario\"/>\n</spec>\n";

#[test]
fn the_cell_is_registered_under_its_wire_name() {
    assert_eq!(CheckId::UnitModel.as_str(), "unit_model");
    assert_eq!(UnitModelCheck.id(), CheckId::UnitModel);
    assert!(CheckId::all().contains(&CheckId::UnitModel));
    assert!(
        all_checks()
            .iter()
            .any(|check| check.id() == CheckId::UnitModel)
    );
}
