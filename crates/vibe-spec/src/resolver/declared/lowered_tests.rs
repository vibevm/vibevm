//! Lowered rows of a declared slot (PROP-081 #SLOT-LOWERED-READ).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERED-READ");

use super::*;
use crate::source_policy::observe_package_policy_in;
use crate::{FsSectionSource, SectionSource};
use sha2::{Digest, Sha256};
use std::fs;

const MANIFEST: &str = "[package]\nname='native'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n[[package.sources]]\nfile='vibevm/vibespecs/start.md'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n[[package.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\n";
const START: &[u8] =
    b"<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Hello</title><p>body</p></spec>";
const LOWERED: &[u8] = b"<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Session</title><p>lowered body</p></spec>";
const TREE: &[u8] = b"schema = 1\n";
const RELATIVE: &str = "vibevm/vibedeps/org.example.native/1.0.0";

fn row(
    path: &str,
    interpretation: Option<SourceInterpretation>,
    media: &str,
    bytes: &[u8],
    native: Option<&str>,
) -> PreparedOutputRow {
    PreparedOutputRow {
        source_path: path.into(),
        output_path: path.into(),
        interpretation,
        media: media.into(),
        sha256: format!("{:x}", Sha256::digest(bytes)),
        native_address: native.map(Into::into),
    }
}

fn good_rows() -> Vec<PreparedOutputRow> {
    vec![
        row(
            "vibevm/vibespecs/start.md",
            Some(SourceInterpretation::VibeSpec),
            "application/xml",
            START,
            Some("start"),
        ),
        row(
            "vibevm/vibespecs/openspec/LOWERED.toml",
            None,
            "application/toml",
            TREE,
            None,
        ),
        row(
            "vibevm/vibespecs/openspec/session.xml",
            Some(SourceInterpretation::VibeSpec),
            "application/xml",
            LOWERED,
            Some("openspec/session"),
        ),
    ]
}

/// The slot on disk, its project and its held root.
fn slot() -> (tempfile::TempDir, Arc<Project>, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::open(tmp.path()).unwrap());
    let root = tmp.path().join(RELATIVE);
    fs::create_dir_all(root.join("vibevm/vibespecs/openspec")).unwrap();
    fs::write(root.join("vibe.toml"), MANIFEST).unwrap();
    fs::write(root.join("record.bytes"), "opaque host validated metadata").unwrap();
    fs::write(root.join("vibevm/vibespecs/start.md"), START).unwrap();
    fs::write(root.join("vibevm/vibespecs/openspec/LOWERED.toml"), TREE).unwrap();
    fs::write(root.join("vibevm/vibespecs/openspec/session.xml"), LOWERED).unwrap();
    (tmp, project, root)
}

fn bind(
    project: &Project,
    rows: Vec<PreparedOutputRow>,
) -> Result<PreparedInstalledSource, ResolveError> {
    let held = project
        .dir(&RELATIVE.split('/').collect::<Vec<_>>(), false)
        .unwrap();
    let policy = observe_package_policy_in(project, &held).unwrap();
    PreparedInstalledSource::from_host_checked(
        RELATIVE.into(),
        InstalledSourceExpectation {
            kind: PackageKind::Flow,
            group: Group::parse("org.example").unwrap(),
            name: "native".into(),
            version: "1.0.0".into(),
            source_hash: ContentHash::parse(&format!("sha256:{}", "a".repeat(64))).unwrap(),
            materialized_format: SpecFormat::Mixed,
        },
        policy,
        "record.bytes".into(),
        Arc::from(b"opaque host validated metadata".as_slice()),
        rows,
    )
}

#[test]
fn lowered_rows_bind_and_resolve_at_their_address() {
    let (tmp, project, root) = slot();
    let binding = bind(&project, good_rows()).unwrap();
    let selected = BTreeMap::from([(
        ("org.example".into(), "native".into()),
        SelectedPackage::new("1.0.0", &root),
    )]);
    let resolver = FileResolver::with_selected_world(
        tmp.path(),
        tmp.path(),
        selected,
        SelfCoordinate::new(Some("org.example".into()), "host".into()),
    )
    .with_installed_source_bindings(project, vec![binding], None)
    .unwrap();
    let source = FsSectionSource::new(resolver);
    let address =
        SpecAddress::parse("spec://org.example/native@1.0.0/openspec/session#root").unwrap();
    assert!(source.section_text(&address).unwrap().contains("Session"));
}

#[test]
fn any_other_row_inside_a_mount_directory_is_refused() {
    let (_tmp, project, _root) = slot();
    let cases: [fn(&mut [PreparedOutputRow]); 5] = [
        |rows| rows[2].interpretation = None,
        |rows| rows[2].native_address = Some("other".into()),
        |rows| rows[2].source_path = "openspec/specs/session/spec.md".into(),
        |rows| rows[1].media = "application/octet-stream".into(),
        |rows| rows[1].interpretation = Some(SourceInterpretation::VibeSpec),
    ];
    for (index, change) in cases.iter().enumerate() {
        let mut rows = good_rows();
        change(&mut rows);
        assert!(bind(&project, rows).is_err(), "case {index}");
    }
}
