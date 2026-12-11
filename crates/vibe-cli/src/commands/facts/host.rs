//! Select declared host sources for the markup lint without requiring a manifest for ad hoc linting.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use super::*;
use crate::cli::TargetPairArgs;
use vibe_facts::{AuthoredSourceObservation, SourceKind, observe_authored_source_anchored};

pub(super) fn check(
    ctx: &output::Context,
    mut args: ProgressCheckArgs,
    pair: &TargetPairArgs,
) -> Result<()> {
    let selected = match super::super::stealth_select::selected(&args.common.path, pair) {
        Ok(s) => s,
        Err(e)
            if pair.source_dir.is_none()
                && pair.vibe_dir.is_none()
                && e.downcast_ref::<vibe_workspace::WorkspaceError>()
                    .is_some_and(|e| {
                        matches!(
                            e,
                            vibe_workspace::WorkspaceError::NoManifest { .. }
                                | vibe_workspace::WorkspaceError::SelectedPathNotNode { .. }
                        )
                    }) =>
        {
            return super::super::facts_check::run(ctx, &args);
        }
        Err(e) => return Err(e),
    };
    if let Some((_, manifest)) = selected
        .workspace
        .iter_nodes()
        .find(|(rel, _)| *rel == selected.selected.as_str())
        && !vibe_core::manifest::dialect_rows(manifest).is_empty()
    {
        let coord = host_package(&selected.selected_root)?;
        match observe_authored_source_anchored(
            &selected.selected_root,
            selected.bound_target.as_deref(),
            &coord,
            SourceKind::Host,
        )? {
            AuthoredSourceObservation::Invalid { issue, .. } => {
                bail!("{}:{}: {}", issue.path.display(), issue.line, issue.message)
            }
            AuthoredSourceObservation::Available { diagnostics, .. } => {
                if let Some(d) = diagnostics
                    .iter()
                    .find(|d| d.severity == vibe_dialect::Severity::Error)
                {
                    bail!(
                        "{}:{}: {}: {}",
                        d.file.as_deref().unwrap_or("?"),
                        d.start_line.unwrap_or(1),
                        d.code,
                        d.message
                    );
                }
            }
        }
    }
    args.common.path = selected.selected_root;
    super::super::facts_check::run(ctx, &args)
}
