//! Render a read-only init proposal from observed stack markers.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization");

use super::detect::{DetectedStack, Detection, SkippedPath};
use crate::output::Context;
use std::path::Path;
use vibe_core::{
    layout, machine_json_path,
    manifest::{Lockfile, Manifest},
};

#[derive(serde::Serialize)]
pub(super) struct PlannedFile {
    path: String,
    action: &'static str,
}

fn planned_file(root: &Path, path: &Path) -> PlannedFile {
    let action = if root.join(path).exists() {
        "keep"
    } else {
        "create"
    };
    PlannedFile {
        path: machine_json_path(path),
        action,
    }
}

fn planned_writes(root: &Path) -> Vec<PlannedFile> {
    let boot = layout::current_boot_dir();
    [
        boot.join("00-core.md"),
        boot.join("90-user.md"),
        Manifest::FILENAME.into(),
        Lockfile::FILENAME.into(),
        ".vibe/.gitignore".into(),
        ".gitignore".into(),
        layout::current_boot_index(),
        boot.join(layout::BOOT_ARTIFACTS_LOCK),
    ]
    .into_iter()
    .map(|path| {
        let mut file = planned_file(root, &path);
        if path == Path::new(".gitignore")
            && file.action == "keep"
            && std::fs::read_to_string(root.join(path)).is_ok_and(|text| {
                !text
                    .lines()
                    .any(|line| line.contains("settings.local.toml"))
            })
        {
            file.action = "append";
        }
        file
    })
    .collect()
}

fn planned_agent_files(root: &Path) -> Vec<PlannedFile> {
    ["CLAUDE.md", "AGENTS.md", "GEMINI.md"]
        .into_iter()
        .map(|path| planned_file(root, Path::new(path)))
        .collect()
}

#[derive(serde::Serialize)]
pub(super) struct Proposal {
    ok: bool,
    command: &'static str,
    plan_only: bool,
    stacks: Vec<DetectedStack>,
    agent_files: Vec<PlannedFile>,
    writes: Vec<PlannedFile>,
    skipped: Vec<SkippedPath>,
    assumptions: Vec<String>,
    next_commands: Vec<String>,
}

impl Proposal {
    pub(super) fn new(detection: Detection, root: &Path) -> Self {
        let mut next_commands = Vec::new();
        if !root.join(Manifest::FILENAME).exists() {
            if detection.stacks.len() == 1 {
                next_commands.push("vibe init --detect-stack".to_string());
            }
            next_commands.extend(
                detection
                    .stacks
                    .iter()
                    .map(|stack| format!("vibe install stack:{}", stack.coordinate)),
            );
        }
        Self {
            next_commands,
            ok: true,
            command: "init",
            plan_only: true,
            stacks: detection.stacks,
            agent_files: planned_agent_files(root),
            writes: planned_writes(root),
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
        for PlannedFile { path, action } in &self.agent_files {
            ctx.hint(&format!("agent file: {path} · {action}"));
        }
        for PlannedFile { path, action } in &self.writes {
            ctx.hint(&format!("would write: {path} · {action}"));
        }
        for SkippedPath { path, reason } in &self.skipped {
            ctx.hint(&format!("skipped: {path} · {reason}"));
        }
        for text in &self.assumptions {
            ctx.hint(&format!("assumption: {text}"));
        }
        for command in &self.next_commands {
            ctx.hint(&format!("next: {command}"));
        }
        let n = self.stacks.len();
        ctx.trailer(&format!(
            "plan only · {n} stack{} detected · nothing written",
            if n == 1 { "" } else { "s" }
        ));
        Ok(())
    }
}
