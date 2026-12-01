//! Render a read-only init proposal from observed stack markers.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization");

use super::detect::{DetectedStack, Detection, SkippedPath};
use crate::output::Context;

#[derive(serde::Serialize)]
pub(super) struct Proposal {
    ok: bool,
    command: &'static str,
    plan_only: bool,
    stacks: Vec<DetectedStack>,
    skipped: Vec<SkippedPath>,
    assumptions: Vec<String>,
}

impl Proposal {
    pub(super) fn new(detection: Detection) -> Self {
        Self {
            ok: true,
            command: "init",
            plan_only: true,
            stacks: detection.stacks,
            skipped: detection.skipped,
            assumptions: detection.assumptions,
        }
    }

    pub(super) fn report(&self, ctx: &Context, display_root: &str) -> anyhow::Result<()> {
        if ctx.is_json() {
            return ctx.emit_json(self);
        }
        ctx.rule(&format!("stack detection in {display_root}"));
        if self.stacks.is_empty() {
            ctx.hint("stack: none detected");
        }
        for DetectedStack {
            name,
            coordinate,
            evidence,
        } in &self.stacks
        {
            ctx.hint(&format!(
                "stack: {name} ({coordinate}) · evidence: {}",
                evidence.join(", ")
            ));
        }
        for SkippedPath { path, reason } in &self.skipped {
            ctx.hint(&format!("skipped: {path} · {reason}"));
        }
        for text in &self.assumptions {
            ctx.hint(&format!("assumption: {text}"));
        }
        let n = self.stacks.len();
        ctx.trailer(&format!(
            "plan only · {n} stack{} detected · nothing written",
            if n == 1 { "" } else { "s" }
        ));
        Ok(())
    }
}
