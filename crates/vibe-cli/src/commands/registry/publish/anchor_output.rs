//! Render a completed comparison; a failed lookup has no report to render.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use crate::output;
use anyhow::Result;
use vibe_publish::{PublishError, compat::CompatReport};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
pub(super) fn completed<T>(ctx: &output::Context, result: Result<T, PublishError>) -> Result<T> {
    match result {
        Err(PublishError::AnchorBreaking(report)) if ctx.is_json() => {
            ctx.emit_json(&serde_json::json!({"anchor_compat": report}))?;
            anyhow::bail!("breaking anchors; retain the anchors or pass --allow-breaking-anchors");
        }
        // In text mode AnchorBreaking displays the full comparison and remedy.
        other => Ok(other?),
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
pub(super) fn append_text(ctx: &output::Context, report: Option<&CompatReport>) {
    if let Some(report) = report {
        ctx.summary(report.text().trim_end());
    }
}
