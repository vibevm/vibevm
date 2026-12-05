//! Check 7 — the boot directory (`current_boot_dir()`, PROP-052 L2)
//! exists and holds only spec-source files (Markdown or dialect XML,
//! PROP-045 ##LOADER-LAW). PROP-009 retired the `NN-` filename prefix;
//! the directory holds authored boot files and `vibe`-generated
//! `INDEX.md` / `STATIC.*` artifacts, none numerically prefixed. An
//! `.xml` boot file must parse as the dialect (a foreign construct is a
//! loud error, never a silent skip), and `X.md` + `X.xml` beside each
//! other are one document in two forms — an error naming both
//! (##TARGET-MIXED).

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#linter");

use std::fs;
use std::path::{Path, PathBuf};

use specmark::cell;
use vibe_core::manifest::Manifest;

use crate::{Check, CheckId, CheckOptions, CheckReport};

mod tracked_prompt;

/// The [`CheckId::BootDirectory`] cell.
#[cell(seam = "Check", variant = "boot-directory")]
pub struct BootDirectoryCheck;

/// `true` when the node's own manifest declares `kind = "doc"`.
///
/// An unreadable or absent manifest answers `false`: this cell is not
/// the place that diagnoses a broken manifest, and answering `true`
/// there would silence a real missing-directory finding on the strength
/// of a file nobody could read.
fn is_doc_package(project_root: &Path) -> bool {
    Manifest::read(project_root.join(Manifest::FILENAME))
        .ok()
        .and_then(|manifest| manifest.package)
        .is_some_and(|package| package.kind == vibe_core::PackageKind::Doc)
}

impl Check for BootDirectoryCheck {
    fn id(&self) -> CheckId {
        CheckId::BootDirectory
    }

    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        tracked_prompt::report_tracked_prompt_artifacts(project_root, report);
        let boot_rel = vibe_core::layout::current_boot_dir();
        // Message-facing label with `/` separators (a joined PathBuf
        // renders `\` on Windows; the finding text has always been
        // forward-slashed).
        let boot_label = boot_rel.to_string_lossy().replace('\\', "/");
        let boot = project_root.join(&boot_rel);
        if !boot.is_dir() {
            // Empty / fresh project — `vibe init` creates it. If the
            // project's vibe.toml exists but boot/ doesn't, that's a
            // structural error — unless the package is documentation,
            // for which the ABSENCE is the required state: a `doc`
            // package declares no boot snippet and never enters a boot
            // lane, so demanding the directory would demand exactly
            // what the kind forbids (PROP-057 `##KIND-DOC-MUST-NOT-EXECUTE`).
            if project_root.join(Manifest::FILENAME).exists() && !is_doc_package(project_root) {
                // The message names the project-relative boot dir (the
                // seam's name, so the R4 flip re-labels it for free) —
                // computed before `boot_rel` moves into the finding.
                let message = format!(
                    "{boot_label}/ is missing — every project owns this directory; run `vibe \
                     init` if it disappeared."
                );
                report.err(CheckId::BootDirectory, Some(boot_rel), None, message);
            }
            return;
        }
        let entries = match fs::read_dir(&boot) {
            Ok(e) => e,
            Err(e) => {
                report.err(
                    CheckId::BootDirectory,
                    Some(boot_rel),
                    None,
                    format!("could not list boot dir: {e}"),
                );
                return;
            }
        };
        // PROP-009 §2.5 retired the `NN-` filename prefix — `vibe` owns boot
        // ordering by category band, and the generated `INDEX.md` /
        // `STATIC.md` artifacts carry no numeric prefix. Any spec-source
        // file is a valid boot file (PROP-045: `.md` or `.xml`); a stray
        // with another extension is worth flagging, an `.xml` that is not
        // the dialect is an error, and a document held in BOTH forms is
        // the split brain the mixed target forbids.
        let mut spec_files: Vec<PathBuf> = Vec::new();
        use vibe_spec::source_policy::{PackageSourceMode, observe_package_policy};
        let policy = observe_package_policy(project_root);
        let mut captured = None;
        let authored_admitted = match &policy {
            Ok(policy) => match policy.mode() {
                PackageSourceMode::Legacy | PackageSourceMode::MissingManifest => true,
                PackageSourceMode::ExplicitEmpty => false,
                PackageSourceMode::Explicit => {
                    match policy.capture_authored_boot() {
                        Ok(boot) => {
                            for resource in boot.resources() {
                                if let Err(reason) = vibe_spec::project_declared_native(
                                    resource.bytes(),
                                    resource.media(),
                                    vibe_core::manifest::SourceInterpretation::VibeSpec,
                                ) {
                                    report.err(
                                        self.id(),
                                        Some(resource.relative().into()),
                                        None,
                                        reason,
                                    );
                                }
                            }
                            captured = Some(boot);
                        }
                        Err(error) => report.err(
                            self.id(),
                            Some(Manifest::FILENAME.into()),
                            None,
                            error.to_string(),
                        ),
                    }
                    false
                }
            },
            Err(error) => {
                report.err(self.id(), Some("vibe.toml".into()), None, error.to_string());
                false
            }
        };
        let mut has_static_md = false;
        let mut has_static_xml = false;
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.path();
            // The generated XML lane is intentionally a provenance-framed
            // stream of one XML document per contribution, not one root
            // document. Both generated names are therefore recognized before
            // authored-source dialect validation and pair-collision checks.
            if name == "STATIC.md" || name == "STATIC.xml" {
                has_static_md |= name == "STATIC.md";
                has_static_xml |= name == "STATIC.xml";
                continue;
            }
            // The transaction engine's persistent lock is the one
            // engine-owned file that is normal layout, not crash state:
            // it is crash-released and survives a successful transaction,
            // so exactly this name is silently accepted. Exact equality
            // only — near misses (`.bak`) and the crash-only journal and
            // stage control names must keep warning below.
            if name == vibe_core::layout::BOOT_ARTIFACTS_LOCK {
                continue;
            }
            // The opted-in system prompt's generated artifacts and vibe's own
            // ignore file for them (`#SYS-ARTIFACTS-NOT-TRACKED`) are written
            // by the same transaction as the lane. A `.gitignore` counts only
            // when its bytes are exactly vibe's; anything else there warns.
            if is_generated_system_prompt_file(&name, &path) {
                continue;
            }
            // Generated INDEX is structural metadata, never authored dialect input.
            if name == "INDEX.md" || !authored_admitted {
                continue;
            }
            if !vibe_specdoc::is_spec_source(&path) {
                report.warn(
                    CheckId::BootDirectory,
                    Some(boot_rel.join(&name)),
                    None,
                    format!("non-spec-source file `{name}` in {boot_label}/"),
                );
                continue;
            }
            // Format-specific validation: the XML form is a closed dialect —
            // a boot file that does not speak it would fail at read time in
            // the loader, so it fails here first, naming the defect.
            if path.extension().and_then(|e| e.to_str()) == Some("xml")
                && let Err(e) = vibe_specdoc::load_spec_text(&path)
            {
                report.err(
                    CheckId::BootDirectory,
                    Some(boot_rel.join(&name)),
                    None,
                    format!("XML boot file does not speak the dialect: {e}"),
                );
            }
            spec_files.push(path);
        }
        if has_static_md && has_static_xml {
            report.err(
                CheckId::BootDirectory,
                Some(boot_rel.clone()),
                None,
                "both STATIC.md and STATIC.xml exist — the generator owns one; delete the stray",
            );
        }
        if let Ok(policy) = &policy
            && let Err(error) = match &captured {
                Some(boot) => policy.recheck_authored_boot(boot),
                None => policy.recheck_unchanged(),
            }
        {
            report.err(self.id(), Some("vibe.toml".into()), None, error.to_string());
            return;
        }
        for collision in vibe_specdoc::pair_collisions_in(&spec_files) {
            let rel = collision
                .markdown
                .strip_prefix(project_root)
                .unwrap_or(&collision.markdown)
                .to_path_buf();
            report.err(CheckId::BootDirectory, Some(rel), None, collision.message());
        }
    }
}

/// Whether `name` in the boot directory is a generated system-prompt artifact
/// or vibe's own ignore file for those artifacts.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-ARTIFACTS-NOT-TRACKED"
)]
fn is_generated_system_prompt_file(name: &str, path: &Path) -> bool {
    use vibe_core::layout;
    if name == layout::SYSTEM_MD
        || name == layout::SYSTEM_META_JSON
        || name == layout::AGENT_LANE_MD
    {
        return true;
    }
    name == ".gitignore"
        && fs_err_free_read(path).is_some_and(|bytes| {
            bytes == vibe_workspace::system_prompt::BOOT_IGNORE_BODY.as_bytes()
        })
}

/// Read a small file, treating any error as absence.
fn fs_err_free_read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

#[cfg(test)]
mod tests;
