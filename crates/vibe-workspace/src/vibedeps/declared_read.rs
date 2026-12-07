//! The sole slot-record owner prepares data for lower installed-source reads.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");
use super::{
    CONVERTER_RECIPE, SLOT_RECORD_FILENAME, SlotFileDisposition, read_slot_record_bytes,
    sha256_bytes, slot_rel_path,
};
use crate::{WorkspaceError, install::ResolvedDep};
use std::path::Path;
use std::sync::Arc;
use vibe_core::manifest::{Manifest, SelectedSource, SourceInterpretation, SpecFormat};
use vibe_safefs::{Pinned, Project};
use vibe_spec::source_policy::observe_package_policy_in;
use vibe_spec::{InstalledSourceExpectation, PreparedInstalledSource, PreparedOutputRow};

fn drift_hint(path: &str, bytes: &[u8], expected_sha: &str) -> String {
    let diag = super::drift_diag::diagnose_digest_drift(path, bytes, expected_sha);
    super::drift_diag::format_drift_hint(path, diag.as_ref())
}

fn refused(path: &Path, reason: impl std::fmt::Display) -> WorkspaceError {
    WorkspaceError::SpecMaterialization {
        path: path.to_owned(),
        reason: format!(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW: {reason}; fix surface: selected slot, manifest, record and independent materialized input format"
        ),
    }
}

/// Prepare one selected slot through the supplied workspace capability. An
/// unrecorded legacy slot retains compatibility, not verified original identity.
pub(crate) fn prepare_declared_slot_read(
    project: &Project,
    slot: &Pinned,
    slot_relative: &str,
    selected: &ResolvedDep,
    expected_materialized_format: Option<SpecFormat>,
) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
    prepare_declared_slot_read_inner(
        project,
        slot,
        slot_relative,
        selected,
        expected_materialized_format,
        false,
    )
}

pub(crate) fn prepare_declared_slot_read_inner(
    project: &Project,
    slot: &Pinned,
    slot_relative: &str,
    selected: &ResolvedDep,
    expected_materialized_format: Option<SpecFormat>,
    boundary_verified: bool,
) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
    prepare(
        project,
        slot,
        slot_relative,
        Selection {
            kind: selected.kind,
            group: &selected.group,
            name: &selected.name,
            version: &selected.version,
            source_hash: selected.source_hash.as_ref(),
            manifest: Some(&selected.manifest),
            format: expected_materialized_format,
        },
        true,
        boundary_verified,
    )
}

/// Prepare query input using independent lock/configuration selection. Native
/// syntax is interpreted by the facts observer after all witnesses are captured.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-QUERY-READ",
    r = 1
)]
pub fn prepare_declared_query_read(
    project: &Project,
    slot: &Pinned,
    slot_relative: &str,
    expected: &InstalledSourceExpectation,
) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
    prepare_declared_query_read_inner(project, slot, slot_relative, expected, false)
}

pub(crate) fn prepare_declared_query_read_inner(
    project: &Project,
    slot: &Pinned,
    slot_relative: &str,
    expected: &InstalledSourceExpectation,
    boundary_verified: bool,
) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
    let version = expected
        .version
        .parse()
        .map_err(|e| refused(slot.path(), e))?;
    prepare(
        project,
        slot,
        slot_relative,
        Selection {
            kind: expected.kind,
            group: &expected.group,
            name: &expected.name,
            version: &version,
            source_hash: Some(&expected.source_hash),
            manifest: None,
            format: Some(expected.materialized_format),
        },
        false,
        boundary_verified,
    )
}

pub(crate) fn refused_policy_err(path: &Path, reason: impl std::fmt::Display) -> WorkspaceError {
    refused(path, reason)
}

struct Selection<'a> {
    kind: vibe_core::PackageKind,
    group: &'a vibe_core::Group,
    name: &'a str,
    version: &'a semver::Version,
    source_hash: Option<&'a vibe_core::ContentHash>,
    manifest: Option<&'a Manifest>,
    format: Option<SpecFormat>,
}
fn prepare(
    project: &Project,
    slot: &Pinned,
    slot_relative: &str,
    selected: Selection<'_>,
    parse_native: bool,
    boundary_verified: bool,
) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
    let fail = |reason: String| refused(slot.path(), reason);
    vibe_core::manifest::declarant_path(Path::new(slot_relative))
        .map_err(|e| fail(e.reason().into()))?;
    if slot_relative != slot_rel_path(selected.group, selected.name, selected.version)
        || (!boundary_verified && project.root_path().join(slot_relative) != slot.path())
    {
        return Err(fail(
            "held slot differs from selected coordinate/version".into(),
        ));
    }
    let policy = observe_package_policy_in(project, slot).map_err(|e| fail(e.to_string()))?;
    policy
        .recheck_in(project, slot)
        .map_err(|e| fail(e.to_string()))?;
    let expected_package = selected
        .manifest
        .and_then(|manifest| manifest.package.as_ref());
    let observed_package = policy.package();
    let expected_declared = expected_package.is_some_and(|p| p.has_explicit_source_policy());
    let observed_declared = observed_package.is_some_and(|p| p.has_explicit_source_policy());
    if selected.manifest.is_some() && expected_declared != observed_declared {
        return Err(fail(
            "expected and observed declaration presence differ".into(),
        ));
    }
    if let Some(package) = observed_package
        && (package.kind != selected.kind
            || &package.group != selected.group
            || package.name.as_str() != selected.name
            || &package.version != selected.version)
    {
        return Err(fail(
            "observed package identity differs from independent selection".into(),
        ));
    }
    if observed_declared && selected.manifest.is_some() && policy.manifest() != selected.manifest {
        return Err(fail(
            "observed full manifest differs from independent selected intent".into(),
        ));
    }
    let record_bytes = project
        .read_source_bytes_in(slot, SLOT_RECORD_FILENAME)
        .map_err(|e| fail(e.to_string()))?;
    let Some(record_bytes) = record_bytes else {
        if expected_declared || observed_declared {
            return Err(fail("declared installed slot has no record".into()));
        }
        policy
            .recheck_in(project, slot)
            .map_err(|e| fail(e.to_string()))?;
        return Ok(None);
    };
    let record =
        read_slot_record_bytes(&slot.join(SLOT_RECORD_FILENAME), &record_bytes).map_err(&fail)?;
    // This coherence check MUST precede legacy downgrade: deleting declarations
    // cannot hide a record that still witnesses a different manifest.
    let manifest_bytes = policy
        .manifest_bytes()
        .ok_or_else(|| fail("recorded slot has no package manifest".into()))?;
    let manifest_row = record
        .files
        .iter()
        .find(|row| row.path == Manifest::FILENAME)
        .ok_or_else(|| fail("record omits package manifest witness".into()))?;
    if sha256_bytes(manifest_bytes) != manifest_row.sha256 {
        let hint = drift_hint(&manifest_row.path, manifest_bytes, &manifest_row.sha256);
        return Err(fail(format!(
            "recorded manifest digest differs from observed manifest (`{}`); {hint}",
            manifest_row.path
        )));
    }
    if let Some(expected) = selected.source_hash
        && &record.source_hash != expected
    {
        return Err(fail(
            "record source hash differs from independent selection".into(),
        ));
    }
    if !observed_declared {
        policy
            .recheck_in(project, slot)
            .map_err(|e| fail(e.to_string()))?;
        if project
            .read_source_bytes_in(slot, SLOT_RECORD_FILENAME)
            .map_err(|e| fail(e.to_string()))?
            .as_deref()
            != Some(record_bytes.as_slice())
        {
            return Err(fail("slot record changed during preparation".into()));
        }
        return Ok(None);
    }
    let source_hash = selected
        .source_hash
        .cloned()
        .ok_or_else(|| fail("declared slot requires independently selected source hash".into()))?;
    let materialized_format = selected.format.ok_or_else(|| {
        fail("declared slot requires independently selected materialized input format".into())
    })?;
    if record.spec_format != materialized_format {
        return Err(fail(
            "record materialized format differs from independent selection".into(),
        ));
    }
    if materialized_format != SpecFormat::Mixed
        && record.converter_recipe.as_deref() != Some(CONVERTER_RECIPE)
    {
        return Err(fail("unsupported declared converter recipe".into()));
    }
    let package =
        observed_package.ok_or_else(|| fail("declared package manifest is absent".into()))?;
    let node_rows = package.sources.as_deref().unwrap_or(&[]);
    let tree_manifests: Vec<String> = node_rows
        .iter()
        .filter_map(|row| row.dialect())
        .map(|source| {
            format!(
                "{}/LOWERED.toml",
                vibe_core::manifest::mount_directory(&source.mount)
            )
        })
        .collect();
    let mut rows = Vec::new();
    for output in &record.files {
        if vibe_core::manifest::in_mount_directory(node_rows, &output.path) {
            let manifest = tree_manifests.contains(&output.path);
            if output.disposition != Some(SlotFileDisposition::Converted)
                || output.source.is_none()
                || !(manifest || output.path.ends_with(".xml"))
            {
                return Err(fail(format!(
                    "invalid source/output disposition for `{}`",
                    output.source.as_deref().unwrap_or(&output.path)
                )));
            }
            let bytes = project
                .read_source_bytes_in(slot, &output.path)
                .map_err(|e| fail(e.to_string()))?
                .ok_or_else(|| fail(format!("recorded output `{}` is absent", output.path)))?;
            if sha256_bytes(&bytes) != output.sha256 {
                let hint = drift_hint(&output.path, &bytes, &output.sha256);
                return Err(fail(format!(
                    "recorded output digest changed for `{}`; {hint}",
                    output.path
                )));
            }
            let (interpretation, media, native_address) = if manifest {
                (None, "application/toml", None)
            } else {
                if parse_native {
                    vibe_spec::project_declared_native(
                        &bytes,
                        "application/xml",
                        SourceInterpretation::VibeSpec,
                    )
                    .map_err(&fail)?;
                }
                (
                    Some(SourceInterpretation::VibeSpec),
                    "application/xml",
                    Some(vibe_spec::canonical_doc_path(&output.path)),
                )
            };
            rows.push(PreparedOutputRow {
                source_path: output.path.clone(),
                output_path: output.path.clone(),
                interpretation,
                media: media.into(),
                sha256: output.sha256.clone(),
                native_address,
            });
            continue;
        }
        if materialized_format == SpecFormat::Mixed && output.source.is_some() {
            return Err(fail(format!(
                "invalid source/output disposition for `{}`",
                output.path
            )));
        }
        let source = if materialized_format == SpecFormat::Mixed {
            output.path.as_str()
        } else {
            output
                .source
                .as_deref()
                .ok_or_else(|| fail("transformed row lacks original path".into()))?
        };
        let descriptor = match package
            .select_source(source)
            .map_err(|e| fail(format!("invalid declared source: {e:?}")))?
        {
            SelectedSource::Descriptor { descriptor, .. } => Some(descriptor),
            SelectedSource::Unclassified { .. } => None,
            SelectedSource::NeedsInput { .. } => {
                return Err(fail(format!("ambiguous declared resource `{source}`")));
            }
        };
        let interpretation = descriptor.map(|d| d.interpretation());
        let native = matches!(
            interpretation,
            Some(SourceInterpretation::VibeSpec | SourceInterpretation::VibeDoc)
        );
        let mut media = descriptor
            .map(|d| d.media())
            .unwrap_or("application/octet-stream")
            .to_owned();
        if materialized_format != SpecFormat::Mixed {
            match output.disposition {
                Some(SlotFileDisposition::Copied) if output.path == source => {}
                Some(SlotFileDisposition::Converted) if native => {
                    let extension = match materialized_format {
                        SpecFormat::Xml => "xml",
                        SpecFormat::Markdown => "md",
                        SpecFormat::Mixed => unreachable!(),
                    };
                    if Path::new(source).with_extension(extension) != Path::new(&output.path) {
                        return Err(fail(format!(
                            "converted output `{}` does not match original path",
                            output.path
                        )));
                    }
                    media = if materialized_format == SpecFormat::Xml {
                        "application/xml"
                    } else {
                        "text/markdown"
                    }
                    .into();
                }
                _ => {
                    return Err(fail(format!(
                        "invalid source/output disposition for `{source}`"
                    )));
                }
            }
        }
        let bytes = project
            .read_source_bytes_in(slot, &output.path)
            .map_err(|e| fail(e.to_string()))?
            .ok_or_else(|| fail(format!("recorded output `{}` is absent", output.path)))?;
        if sha256_bytes(&bytes) != output.sha256 {
            let hint = drift_hint(&output.path, &bytes, &output.sha256);
            return Err(fail(format!(
                "recorded output digest changed for `{}`; {hint}",
                output.path
            )));
        }
        if let Some(interpretation) = interpretation.filter(|_| native && parse_native) {
            vibe_spec::project_declared_native(&bytes, &media, interpretation).map_err(&fail)?;
        }
        rows.push(PreparedOutputRow {
            source_path: source.into(),
            output_path: output.path.clone(),
            interpretation,
            media,
            sha256: output.sha256.clone(),
            native_address: native.then(|| vibe_spec::canonical_doc_path(source)),
        });
    }
    policy
        .recheck_in(project, slot)
        .map_err(|e| fail(e.to_string()))?;
    if project
        .read_source_bytes_in(slot, SLOT_RECORD_FILENAME)
        .map_err(|e| fail(e.to_string()))?
        .as_deref()
        != Some(record_bytes.as_slice())
    {
        return Err(fail("slot record changed during preparation".into()));
    }
    let binding = PreparedInstalledSource::from_host_checked(
        slot_relative.into(),
        InstalledSourceExpectation {
            kind: selected.kind,
            group: selected.group.clone(),
            name: selected.name.to_owned(),
            version: selected.version.to_string(),
            source_hash,
            materialized_format,
        },
        policy,
        SLOT_RECORD_FILENAME.into(),
        Arc::from(record_bytes),
        rows,
    )
    .map_err(|e| fail(e.to_string()))?;
    Ok(Some(binding))
}

#[cfg(test)]
mod lowered_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod drift_diag_tests {
    use super::*;
    use crate::vibedeps::{SlotFile, SlotRecord, write_slot_record};
    use std::fs;
    use vibe_core::{ContentHash, Group, PackageKind};

    const MANIFEST_BODY: &str = "[package]\nname = \"demo\"\ngroup = \"org.example\"\nkind = \"flow\"\nversion = \"1.0.0\"\n\n[[package.sources]]\nfile = \"vibevm/vibespecs/guide.md\"\nmedia = \"text/markdown\"\ninterpretation = \"vibe-spec\"\nrole = \"spec\"\nloading = \"scan\"\n\n";
    const GUIDE_ORIG: &[u8] = b"# Guide\nline one\nline two\n\n";

    fn build_slot() -> (
        tempfile::TempDir,
        Project,
        Pinned,
        String,
        InstalledSourceExpectation,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let project = Project::open(tmp.path()).unwrap();
        let group = Group::parse("org.example").unwrap();
        let version = "1.0.0".parse().unwrap();
        let relative = slot_rel_path(&group, "demo", &version);
        fs::create_dir_all(tmp.path().join(&relative).join("vibevm/vibespecs")).unwrap();
        let slot = project
            .dir(&relative.split('/').collect::<Vec<_>>(), false)
            .unwrap();
        fs::write(slot.join("vibe.toml"), MANIFEST_BODY).unwrap();
        fs::write(slot.join("vibevm/vibespecs/guide.md"), GUIDE_ORIG).unwrap();
        let source_hash = ContentHash::parse(&format!("sha256:{}", "b".repeat(64))).unwrap();
        let record = SlotRecord {
            schema: 1,
            source_hash: source_hash.clone(),
            spec_format: SpecFormat::Mixed,
            converter_recipe: None,
            derived_hash: None,
            overlay_hash: None,
            files: vec![
                SlotFile {
                    path: "vibe.toml".into(),
                    sha256: sha256_bytes(MANIFEST_BODY.as_bytes()),
                    source: None,
                    disposition: None,
                },
                SlotFile {
                    path: "vibevm/vibespecs/guide.md".into(),
                    sha256: sha256_bytes(GUIDE_ORIG),
                    source: None,
                    disposition: None,
                },
            ],
        };
        write_slot_record(slot.path(), &record).unwrap();
        let expected = InstalledSourceExpectation {
            kind: PackageKind::Flow,
            group,
            name: "demo".into(),
            version: "1.0.0".into(),
            source_hash,
            materialized_format: SpecFormat::Mixed,
        };
        (tmp, project, slot, relative, expected)
    }

    #[test]
    fn reproducer_trailing_newline_strip_and_crlf_emit_smart_prop072_diagnostics() {
        let (_tmp, project, slot, relative, expected) = build_slot();
        prepare_declared_query_read(&project, &slot, &relative, &expected).unwrap();
        let expect_err = |needles: &[&str]| {
            let err = prepare_declared_query_read(&project, &slot, &relative, &expected)
                .unwrap_err()
                .to_string();
            for needle in needles {
                assert!(err.contains(needle), "missing `{needle}` in: {err}");
            }
        };

        // 1. pre-commit end-of-file-fixer collapses \n\n -> \n.
        fs::write(
            slot.join("vibevm/vibespecs/guide.md"),
            b"# Guide\nline one\nline two\n",
        )
        .unwrap();
        expect_err(&[
            "vibevm/vibespecs/guide.md",
            "trailing newline stripped",
            "pre-commit",
            "vibe reinstall",
            ".pre-commit-config.yaml",
        ]);

        // 2. git core.autocrlf converts LF -> CRLF.
        fs::write(
            slot.join("vibevm/vibespecs/guide.md"),
            b"# Guide\r\nline one\r\nline two\r\n\r\n",
        )
        .unwrap();
        expect_err(&[
            "vibevm/vibespecs/guide.md",
            "CRLF/LF line-ending conversion",
            "core.autocrlf",
            "vibe reinstall",
            ".pre-commit-config.yaml",
        ]);

        // 3. Manifest itself has trailing blank line stripped (\n\n -> \n).
        fs::write(slot.join("vibevm/vibespecs/guide.md"), GUIDE_ORIG).unwrap();
        fs::write(
            slot.join("vibe.toml"),
            MANIFEST_BODY.strip_suffix('\n').unwrap(),
        )
        .unwrap();
        expect_err(&[
            "vibe.toml",
            "trailing newline stripped",
            "vibe reinstall",
            ".pre-commit-config.yaml",
        ]);
    }
}
