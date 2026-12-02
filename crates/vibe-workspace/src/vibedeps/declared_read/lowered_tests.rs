//! A declared slot's lowered rows (PROP-081 #SLOT-LOWERED-READ).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERED-READ");

use std::fs;
use std::path::{Path, PathBuf};

use vibe_core::manifest::{SourceInterpretation, SpecFormat};
use vibe_core::{ContentHash, Group, PackageKind};
use vibe_safefs::Project;
use vibe_spec::{InstalledSourceExpectation, PreparedInstalledSource, PreparedOutputRow};

use crate::WorkspaceError;
use crate::vibedeps::{
    CopyMode, SlotFile, SlotFileDisposition, materialise_with_spec_format,
    prepare_declared_query_read, read_slot_record, sha256_bytes, slot_rel_path, write_slot_record,
};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const MANIFEST: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n";

const NATIVE: &str = "vibevm/vibespecs/common/A.xml";

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A materialised slot of the fixture package and the expectation of its query read.
struct Slot {
    workspace: tempfile::TempDir,
    relative: String,
    expected: InstalledSourceExpectation,
}

impl Slot {
    fn new(format: SpecFormat) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        write(source.path(), "vibe.toml", MANIFEST.as_bytes());
        write(
            source.path(),
            "openspec/specs/session/spec.md",
            SPEC.as_bytes(),
        );
        write(
            source.path(),
            NATIVE,
            b"<spec xmlns=\"https://vibevm.org/spec/1\"/>\n",
        );
        let group = Group::parse("org.acme").unwrap();
        let version: semver::Version = "1.0.0".parse().unwrap();
        let hash = ContentHash::parse(&format!("sha256:{}", "a".repeat(64))).unwrap();
        materialise_with_spec_format(
            workspace.path(),
            &group,
            "session-policy",
            &version,
            source.path(),
            CopyMode::Copy,
            format,
            &hash,
        )
        .unwrap();
        let relative = slot_rel_path(&group, "session-policy", &version);
        let expected = InstalledSourceExpectation {
            kind: PackageKind::Flow,
            group,
            name: "session-policy".into(),
            version: "1.0.0".into(),
            source_hash: hash,
            materialized_format: format,
        };
        Slot {
            workspace,
            relative,
            expected,
        }
    }

    fn root(&self) -> PathBuf {
        self.workspace.path().join(&self.relative)
    }

    fn read(&self) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
        let project = Project::open(self.workspace.path()).unwrap();
        let held = project
            .dir(&self.relative.split('/').collect::<Vec<_>>(), false)
            .unwrap();
        prepare_declared_query_read(&project, &held, &self.relative, &self.expected)
    }

    fn rows(&self) -> Vec<PreparedOutputRow> {
        self.read().unwrap().unwrap().outputs().to_vec()
    }

    /// Rewrite the slot record after `change`, keeping its rows sorted.
    fn edit_record(&self, change: impl FnOnce(&mut Vec<SlotFile>)) {
        let mut record = read_slot_record(&self.root()).unwrap();
        change(&mut record.files);
        record.files.sort_by(|a, b| a.path.cmp(&b.path));
        write_slot_record(&self.root(), &record).unwrap();
    }
}

fn assert_lowered(rows: &[PreparedOutputRow]) {
    let document = rows
        .iter()
        .find(|row| row.output_path == "vibevm/vibespecs/openspec/session.xml")
        .unwrap();
    assert_eq!(document.source_path, document.output_path);
    assert_eq!(
        document.interpretation,
        Some(SourceInterpretation::VibeSpec)
    );
    assert_eq!(document.media, "application/xml");
    assert_eq!(document.native_address.as_deref(), Some("openspec/session"));
    let tree = rows
        .iter()
        .find(|row| row.output_path == "vibevm/vibespecs/openspec/LOWERED.toml")
        .unwrap();
    assert_eq!(tree.source_path, tree.output_path);
    assert_eq!(tree.interpretation, None);
    assert_eq!(tree.media, "application/toml");
    assert_eq!(tree.native_address, None);
    let dialect_file = rows
        .iter()
        .find(|row| row.source_path == "openspec/specs/session/spec.md")
        .unwrap();
    assert_eq!(dialect_file.interpretation, None);
    assert_eq!(dialect_file.native_address, None);
}

#[test]
fn a_mixed_declared_slot_binds_its_lowered_rows() {
    assert_lowered(&Slot::new(SpecFormat::Mixed).rows());
}

#[test]
fn an_xml_declared_slot_binds_its_lowered_rows() {
    assert_lowered(&Slot::new(SpecFormat::Xml).rows());
}

#[test]
fn other_rows_inside_a_mount_directory_and_mixed_rows_with_a_source_are_refused() {
    let carried = "vibevm/vibespecs/openspec/notes.md";
    let slot = Slot::new(SpecFormat::Mixed);
    write(&slot.root(), carried, b"carried\n");
    slot.edit_record(|files| {
        files.push(SlotFile {
            path: carried.into(),
            sha256: sha256_bytes(b"carried\n"),
            source: None,
            disposition: None,
        })
    });
    let error = slot.read().unwrap_err().to_string();
    assert!(
        error.contains(&format!(
            "invalid source/output disposition for `{carried}`"
        )),
        "{error}"
    );

    let slot = Slot::new(SpecFormat::Mixed);
    slot.edit_record(|files| {
        for file in files.iter_mut().filter(|file| file.path == NATIVE) {
            file.source = Some(NATIVE.into());
            file.disposition = Some(SlotFileDisposition::Converted);
        }
    });
    let error = slot.read().unwrap_err().to_string();
    assert!(
        error.contains(&format!("invalid source/output disposition for `{NATIVE}`")),
        "{error}"
    );
}
