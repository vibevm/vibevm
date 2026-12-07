//! The `slot_integrity = verify` spot-check (PROP-011 §2.3/§5.2): before
//! the §2.3 fast path trusts a present slot, validate its slot record and
//! recorded payload against the `content_hash` the resolution carries — the lockfile pin on the
//! fresh-lock path, the fetch's own hash on a re-resolve (which becomes
//! the next lockfile pin either way). A match accepts the slot WITHOUT
//! the re-copy: the spot-check REPLACES the work, it does not add to it —
//! the always-re-copy behaviour `verify` shipped with was stricter and
//! costlier than the contract.
//!
//! [`RegistrySlotVerifier`] is the implementation side of the seam:
//! vibe-workspace (where the skip decision lives) deliberately depends on
//! neither hash crate, so it takes the check as the
//! [`SlotVerifier`](vibe_workspace::install::SlotVerifier) seam and THIS
//! crate — which already depends on `vibe-registry` — supplies the
//! hasher. Slots predating `.vibe-slot.toml` retain the registry tree-hash
//! path, including recipe dispatch for both historical wire forms.

use specmark::spec;
use std::collections::HashMap;
use std::path::Path;

use vibe_core::manifest::SpecFormat;
use vibe_core::{ContentHash, Group};
use vibe_registry::{RecipeId, compute_copy_content_hash_with};
use vibe_workspace::install::{ResolvedDep, SlotCheck, SlotVerifier};

use crate::fetched::Fetched;

/// The [`SlotVerifier`] for the apply phase: prefer the typed slot record and
/// its exact payload list, falling back to historical hash recipes only when
/// no new record exists. A package the resolution did not fetch reports
/// [`SlotCheck::Unverifiable`] and falls back to the re-copy discipline.
pub(crate) struct RegistrySlotVerifier {
    /// The expected `content_hash` per resolved `(group, name)` — the
    /// fetch's own hash, i.e. the value the next `vibe.lock` pins.
    expected: HashMap<(Group, String), String>,
}

impl RegistrySlotVerifier {
    /// Build the expected-hash table from the resolution's fetched set.
    pub(crate) fn from_fetched(fetched: &[Fetched]) -> Self {
        Self {
            expected: fetched
                .iter()
                .map(|f| {
                    (
                        (
                            f.cached.resolved.group.clone(),
                            f.cached.resolved.name.clone(),
                        ),
                        f.cached.content_hash.clone(),
                    )
                })
                .collect(),
        }
    }

    /// Build the expected-hash table from a resolution's OWN recorded source
    /// hashes — the lock pin each row carries — for a caller that holds no
    /// fetched set. A row without a hash is absent and verifies as
    /// [`SlotCheck::Unverifiable`].
    fn from_resolution(resolution: &[ResolvedDep]) -> Self {
        Self {
            expected: resolution
                .iter()
                .filter_map(|dep| {
                    dep.source_hash.as_ref().map(|hash| {
                        (
                            (dep.group.clone(), dep.name.clone()),
                            hash.as_str().to_owned(),
                        )
                    })
                })
                .collect(),
        }
    }

    fn verify_legacy_mixed(&self, dep: &ResolvedDep, slot_abs: &Path) -> SlotCheck {
        let Some(expected) = self.expected.get(&(dep.group.clone(), dep.name.clone())) else {
            return SlotCheck::Unverifiable;
        };
        let computed = if expected.starts_with(RecipeId::Tree1.label()) {
            compute_copy_content_hash_with(RecipeId::Tree1, slot_abs)
        } else {
            compute_copy_content_hash_with(RecipeId::Legacy0, slot_abs)
        };
        match computed {
            Ok(actual) if actual == *expected => SlotCheck::Verified,
            Ok(actual) => SlotCheck::Diverged {
                expected: expected.clone(),
                actual,
            },
            Err(_) => SlotCheck::Unverifiable,
        }
    }

    fn verify_record(
        &self,
        dep: &ResolvedDep,
        slot_abs: &Path,
        spec_format: SpecFormat,
    ) -> SlotCheck {
        let record = match vibe_workspace::vibedeps::read_slot_record(slot_abs) {
            Ok(record) => record,
            Err(reason) => {
                return SlotCheck::DivergedDetail {
                    reason: format!("slot record is invalid: {reason}"),
                };
            }
        };
        let Some(expected_source) = self.source_hash(dep) else {
            return SlotCheck::Unverifiable;
        };
        if record.source_hash.as_str() != expected_source {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "slot record source_hash is {}, fetched source_hash is {expected_source}",
                    record.source_hash.as_str()
                ),
            };
        }
        if record.spec_format != spec_format {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "slot record spec_format is {}, effective format is {}",
                    record.spec_format.as_str(),
                    spec_format.as_str()
                ),
            };
        }
        if !vibe_workspace::vibedeps::lowered_trees_are_current(slot_abs) {
            return SlotCheck::DivergedDetail {
                reason: "lowered tree is not current for this vibe".to_string(),
            };
        }
        if spec_format.is_transformed() {
            if record.converter_recipe.as_deref()
                != Some(vibe_workspace::vibedeps::CONVERTER_RECIPE)
            {
                return SlotCheck::DivergedDetail {
                    reason: format!(
                        "slot record converter_recipe is {}, current recipe is {}",
                        record.converter_recipe.as_deref().unwrap_or("<none>"),
                        vibe_workspace::vibedeps::CONVERTER_RECIPE
                    ),
                };
            }
            let live_overlay_hash = live_overlay_hash(slot_abs);
            if record.overlay_hash.as_ref().map(ContentHash::as_str) != live_overlay_hash.as_deref()
            {
                return SlotCheck::DivergedDetail {
                    reason: format!(
                        "slot record overlay_hash is {}, live package overlay hashes to {}",
                        option_content_hash(&record.overlay_hash),
                        option_hash(&live_overlay_hash)
                    ),
                };
            }
        }
        if let Err(reason) =
            vibe_workspace::vibedeps::verify_recorded_files_with_diagnostics(slot_abs, &record)
        {
            return SlotCheck::DivergedDetail {
                reason: format!("slot record payload is invalid: {reason}"),
            };
        }
        if spec_format.is_transformed() {
            let Some(expected_derived) = record.derived_hash.as_ref() else {
                return SlotCheck::DivergedDetail {
                    reason: "transformed slot record has no derived_hash".to_string(),
                };
            };
            match vibe_workspace::vibedeps::compute_recorded_payload_hash(slot_abs, &record.files) {
                Ok(actual) if &actual == expected_derived => {}
                Ok(actual) => {
                    return SlotCheck::DivergedDetail {
                        reason: format!(
                            "derived_hash mismatch: record has {}, payload hashes to {}",
                            expected_derived.as_str(),
                            actual.as_str()
                        ),
                    };
                }
                Err(reason) => {
                    return SlotCheck::DivergedDetail {
                        reason: format!("derived_hash cannot be computed: {reason}"),
                    };
                }
            }
        }
        SlotCheck::Verified
    }

    fn verify_legacy_derived(
        &self,
        dep: &ResolvedDep,
        slot_abs: &Path,
        spec_format: SpecFormat,
    ) -> SlotCheck {
        let Some(expected_source) = self.source_hash(dep) else {
            return SlotCheck::Unverifiable;
        };
        let manifest = match vibe_workspace::vibedeps::read_derived_manifest(slot_abs) {
            Ok(manifest) => manifest,
            Err(reason) => {
                return SlotCheck::DivergedDetail {
                    reason: format!("derived manifest is invalid: {reason}"),
                };
            }
        };
        if manifest.source_hash != expected_source {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "derived manifest source_hash is {}, fetched source_hash is {expected_source}",
                    manifest.source_hash
                ),
            };
        }
        if manifest.output_format != spec_format {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "derived manifest output_format is {}, effective format is {}",
                    manifest.output_format.as_str(),
                    spec_format.as_str()
                ),
            };
        }
        if manifest.converter_recipe != vibe_workspace::vibedeps::CONVERTER_RECIPE {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "derived manifest converter_recipe is {}, current recipe is {}",
                    manifest.converter_recipe,
                    vibe_workspace::vibedeps::CONVERTER_RECIPE
                ),
            };
        }
        let live_overlay_hash = live_overlay_hash(slot_abs);
        if manifest.overlay_hash != live_overlay_hash {
            return SlotCheck::DivergedDetail {
                reason: format!(
                    "derived manifest overlay_hash is {}, live package overlay hashes to {}",
                    option_hash(&manifest.overlay_hash),
                    option_hash(&live_overlay_hash)
                ),
            };
        }
        match vibe_workspace::vibedeps::compute_derived_hash(slot_abs) {
            Ok(actual) if actual == manifest.derived_hash => SlotCheck::Verified,
            Ok(actual) => SlotCheck::DivergedDetail {
                reason: format!(
                    "derived_hash mismatch: manifest has {}, slot hashes to {actual}",
                    manifest.derived_hash
                ),
            },
            Err(reason) => SlotCheck::DivergedDetail {
                reason: format!("derived_hash cannot be computed: {reason}"),
            },
        }
    }
}

impl SlotVerifier for RegistrySlotVerifier {
    fn source_hash<'a>(&'a self, dep: &ResolvedDep) -> Option<&'a str> {
        self.expected
            .get(&(dep.group.clone(), dep.name.clone()))
            .map(String::as_str)
    }

    fn verify_slot(&self, dep: &ResolvedDep, slot_abs: &Path) -> SlotCheck {
        self.verify_slot_for_format(dep, slot_abs, SpecFormat::Mixed)
    }

    fn verify_slot_for_format(
        &self,
        dep: &ResolvedDep,
        slot_abs: &Path,
        spec_format: SpecFormat,
    ) -> SlotCheck {
        let record_path = slot_abs.join(vibe_workspace::vibedeps::SLOT_RECORD_FILENAME);
        match std::fs::symlink_metadata(&record_path) {
            Ok(_) => self.verify_record(dep, slot_abs, spec_format),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => match spec_format {
                SpecFormat::Mixed => self.verify_legacy_mixed(dep, slot_abs),
                SpecFormat::Markdown | SpecFormat::Xml => {
                    self.verify_legacy_derived(dep, slot_abs, spec_format)
                }
            },
            Err(error) => SlotCheck::DivergedDetail {
                reason: format!("slot record cannot be inspected: {error}"),
            },
        }
    }
}

/// Whether every row of `resolution` already sits in its versioned slot under
/// `workspace_root` with exactly the content the row names — the slot record,
/// its recorded payload and the effective `spec_format` all verified against
/// the row's own `source_hash` (PROP-011 §2.3/§5.2).
///
/// The proof a no-op `vibe update --all` needs before it may skip
/// re-materialisation: `true` means placing the resolution again would change
/// no slot byte. Conservative by construction — a row with no hash, a mutable
/// in-workspace source, an in-place row, an absent slot, or any verdict other
/// than [`SlotCheck::Verified`] answers `false`, and the caller then performs
/// the ordinary apply.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#install-workflow-in-detail")]
pub fn resolution_slots_verified(
    workspace_root: &Path,
    resolution: &[ResolvedDep],
    spec_format: SpecFormat,
) -> bool {
    let verifier = RegistrySlotVerifier::from_resolution(resolution);
    resolution.iter().all(|dep| {
        if dep.source_mutable || dep.source_hash.is_none() || dep.in_place_changed.is_some() {
            return false;
        }
        let slot = vibe_workspace::vibedeps::slot_abs_path(
            workspace_root,
            &dep.group,
            &dep.name,
            &dep.version,
        );
        slot.is_dir()
            && matches!(
                verifier.verify_slot_for_format(dep, &slot, spec_format),
                SlotCheck::Verified
            )
    })
}

fn live_overlay_hash(slot: &Path) -> Option<String> {
    let package_dir = slot.parent()?;
    // The slot sits under the layout's dependency root — which may be
    // MULTI-component (`vibevm/vibedeps`, PROP-052): strip every component
    // of `current_vibedeps_root()` from the tail to reach the project root.
    let mut cursor = package_dir.parent()?;
    let deps_root = vibe_core::layout::current_vibedeps_root();
    let mut components: Vec<_> = deps_root
        .components()
        .filter_map(|c| c.as_os_str().to_str().map(str::to_owned))
        .collect();
    while let Some(expected) = components.pop() {
        if cursor.file_name()?.to_str()? != expected {
            return None;
        }
        cursor = cursor.parent()?;
    }
    let project_root = cursor;
    let package_key = package_dir.file_name()?.to_str()?;
    vibe_facts::overlay_file_hash(project_root, package_key)
}

fn option_hash(hash: &Option<String>) -> &str {
    hash.as_deref().unwrap_or("<none>")
}

fn option_content_hash(hash: &Option<ContentHash>) -> &str {
    hash.as_ref().map(ContentHash::as_str).unwrap_or("<none>")
}

#[cfg(test)]
mod drift_tests {
    use super::*;
    use vibe_core::PackageKind;
    use vibe_core::manifest::Manifest;
    use vibe_workspace::vibedeps::{
        SLOT_RECORD_SCHEMA, SlotFile, SlotRecord, sha256_bytes, write_slot_record,
    };

    #[test]
    fn slot_verifier_reports_smart_drift_hint_on_eof_strip_and_crlf() {
        let dir = tempfile::tempdir().unwrap();
        let slot = dir.path().join("vibevm/vibedeps/org.demo.pkg/1.0.0");
        std::fs::create_dir_all(slot.join("docs")).unwrap();
        let original = b"# Title\nline 1\nline 2\n\n";
        let target = slot.join("docs/spec.md");
        std::fs::write(&target, original).unwrap();
        let source_hash = ContentHash::parse(&format!("sha256:{}", "c".repeat(64))).unwrap();
        let record = SlotRecord {
            schema: SLOT_RECORD_SCHEMA,
            source_hash: source_hash.clone(),
            spec_format: SpecFormat::Mixed,
            converter_recipe: None,
            derived_hash: None,
            overlay_hash: None,
            files: vec![SlotFile {
                path: "docs/spec.md".into(),
                sha256: sha256_bytes(original),
                source: None,
                disposition: None,
            }],
        };
        write_slot_record(&slot, &record).unwrap();

        let dep = ResolvedDep {
            kind: PackageKind::Flow,
            group: Group::parse("org.demo").unwrap(),
            name: "pkg".into(),
            version: "1.0.0".parse().unwrap(),
            content_dir: slot.clone(),
            source_hash: Some(source_hash),
            embedded_sources: Vec::new(),
            manifest: Manifest::default(),
            requires: Vec::new(),
            admitted_by: None,
            via_override: None,
            source_mutable: false,
            in_place_changed: None,
            configuration: None,
        };
        let verifier = RegistrySlotVerifier::from_resolution(std::slice::from_ref(&dep));
        assert_eq!(verifier.verify_slot(&dep, &slot), SlotCheck::Verified);

        // 1. Strip \n\n -> \n (end-of-file-fixer).
        std::fs::write(&target, b"# Title\nline 1\nline 2\n").unwrap();
        let SlotCheck::DivergedDetail { reason } = verifier.verify_slot(&dep, &slot) else {
            panic!("expected DivergedDetail on trailing newline strip");
        };
        assert!(reason.contains("docs/spec.md"), "{reason}");
        assert!(reason.contains("trailing newline stripped"), "{reason}");
        assert!(reason.contains("vibe reinstall"), "{reason}");
        assert!(reason.contains(".pre-commit-config.yaml"), "{reason}");

        // 2. Convert LF -> CRLF (git core.autocrlf).
        std::fs::write(&target, b"# Title\r\nline 1\r\nline 2\r\n\r\n").unwrap();
        let SlotCheck::DivergedDetail { reason } = verifier.verify_slot(&dep, &slot) else {
            panic!("expected DivergedDetail on CRLF conversion");
        };
        assert!(reason.contains("docs/spec.md"), "{reason}");
        assert!(
            reason.contains("CRLF/LF line-ending conversion"),
            "{reason}"
        );
        assert!(reason.contains("vibe reinstall"), "{reason}");
        assert!(reason.contains(".pre-commit-config.yaml"), "{reason}");
    }
}
