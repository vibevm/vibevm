//! Bounded package-coordinate rename. Each manifest publication is atomic;
//! the set is not a transaction.
mod apply;
mod census;
mod regenerate;
mod spec_uris;
use crate::output::Context;
use anyhow::{Result, bail};
use census::RenamePlan;
use clap::Args;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
};
use vibe_workspace::Workspace;

#[derive(Debug, Args)]
pub(crate) struct RenamePackageArgs {
    /// Current coordinate, `<group>/<name>`.
    #[arg(value_name = "OLD")]
    pub(crate) old: String,
    /// New coordinate, `<group>/<name>`.
    #[arg(value_name = "NEW")]
    pub(crate) new: String,
    /// Directory to discover the workspace from.
    #[arg(long, default_value = ".")]
    pub(crate) path: PathBuf,
    /// Print the plan without writing anything.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Skip running `vibe install` after rewriting.
    #[arg(long)]
    pub(crate) no_install: bool,
    /// Require the revision printed by a previous preview.
    #[arg(long, value_name = "REV")]
    pub(crate) expect_revision: Option<String>,
}
#[derive(PartialEq, Eq)]
struct Coordinate {
    group: String,
    name: String,
}
impl Coordinate {
    fn parse(text: &str) -> Result<Self> {
        if let Ok(r) = vibe_core::PackageRef::parse(text)
            && let Some(group) = r.group
            && r.kind.is_none()
            && matches!(r.version, vibe_core::VersionSpec::Latest)
            && !text.contains('@')
        {
            return Ok(Self {
                group: group.to_string(),
                name: r.name.to_string(),
            });
        }
        bail!("rename-package refused: `{text}` is not a `<group>/<name>` coordinate")
    }
}
impl fmt::Display for Coordinate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.group, self.name)
    }
}

#[derive(Serialize)]
struct Effect {
    state: &'static str,
    written: Vec<String>,
    pending: Vec<String>,
    uncertain: Vec<String>,
    created_directories: BTreeSet<String>,
    error: Option<String>,
    next_action: Option<&'static str>,
}
impl Effect {
    fn new() -> Self {
        Self {
            state: "not-started",
            written: vec![],
            pending: vec![],
            uncertain: vec![],
            created_directories: BTreeSet::new(),
            error: None,
            next_action: None,
        }
    }
    fn failed(&mut self, e: &anyhow::Error) {
        self.error = Some(format!("{e:#}"));
        self.state = if !self.uncertain.is_empty() {
            "unknown"
        } else if !self.written.is_empty() {
            "partial"
        } else {
            "not-started"
        };
        self.next_action = Some(if self.state == "not-started" {
            "resolve the refusal and preview again"
        } else {
            "inspect reported paths and resolve publication state; then preview again before applying"
        });
    }
    fn directories(&mut self, root: &Path, dirs: Vec<PathBuf>) {
        self.created_directories.extend(
            dirs.iter()
                .map(|p| vibe_core::machine_json_path(p.strip_prefix(root).unwrap_or(p))),
        );
    }
}
fn prepare(args: &RenamePackageArgs) -> Result<RenamePlan> {
    let (old, new) = (Coordinate::parse(&args.old)?, Coordinate::parse(&args.new)?);
    if old == new {
        bail!("rename-package refused: OLD and NEW are the same coordinate");
    }
    census::plan(&Workspace::discover(&args.path)?, &old, &new)
}
const CHANGED: &str =
    "rename-package refused: workspace inputs changed after planning; preview again";
pub(super) fn run(ctx: &Context, args: RenamePackageArgs, offline: bool) -> Result<()> {
    let planned = prepare(&args);
    let mut effect = Effect::new();
    let mut census_complete = false;
    let (plan, result) = match planned {
        Ok(p) => {
            let r = apply::execute(&args, &p, &mut effect, &mut census_complete);
            (Some(p), r)
        }
        Err(e) => (None, Err(e)),
    };
    if let Err(e) = &result {
        effect.failed(e);
    }
    let install = match &plan {
        Some(p)
            if result.is_ok()
                && !args.dry_run
                && !args.no_install
                && !effect.written.is_empty() =>
        {
            regenerate::run_install(&p.root, offline, ctx.is_json())
        }
        _ => regenerate::skipped(
            (!args.dry_run)
                .then(|| "run vibe install if generated state is stale or unverified".into()),
        ),
    };
    let install_ok = matches!(install.state.as_str(), "succeeded" | "skipped");
    let edits = plan
        .as_ref()
        .map(|p| p.edits.as_slice())
        .unwrap_or_default();
    let untouched = plan
        .as_ref()
        .map(|p| p.untouched.as_slice())
        .unwrap_or_default();
    let scope = serde_json::json!({"operation":"package-coordinate","census":"bounded","declared":census::DECLARED,"complete_within_declared":census_complete,"project_complete":false,"excluded":census::EXCLUDED});
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":result.is_ok() && install_ok,"command":"refactor rename-package","revision":plan.as_ref().map(|p| &p.revision),"from":args.old,"to":args.new,"dry_run":args.dry_run,"applied":!effect.written.is_empty(),"edits":edits,"untouched":untouched,"scope":scope,"effect":effect,"install":install}))?;
    } else {
        if let Some(p) = &plan {
            ctx.summary(&format!("revision {}", p.revision));
        }
        for edit in edits {
            ctx.summary(&format!(
                "edit {} kind={} ({} occurrences)",
                edit.path,
                match edit.kind {
                    census::EditKind::Spec => "spec",
                    census::EditKind::Manifest => "manifest",
                },
                edit.occurrences
            ));
        }
        for row in untouched {
            ctx.summary(&format!("untouched {} ({})", row.path, row.reason));
        }
        ctx.summary(&format!(
            "{} → {}: {} edits; scope=workspace-manifests,native-spec-uris, project-complete=false; effect={}",
            args.old,
            args.new,
            edits.len(),
            effect.state
        ));
        if !effect.uncertain.is_empty() || effect.state == "partial" {
            ctx.summary(&serde_json::to_string(&effect)?);
        }
        if install.ran {
            ctx.summary(&format!(
                "install exit={} args={}",
                install
                    .exit_code
                    .map_or_else(|| "signal".into(), |code| code.to_string()),
                install.args.join(" ")
            ));
        } else if args.no_install && !effect.written.is_empty() {
            ctx.summary("install skipped; run `vibe install` to regenerate vibe.lock and vibedeps");
        }
        if let Some(action) = &install.next_action {
            ctx.summary(action);
        }
    }
    result?;
    if !install_ok {
        if let Some(code) = install.exit_code {
            bail!(
                "rename-package: files were rewritten, but `vibe install` exited with {code}; fix the cause and run `vibe install`"
            );
        }
        bail!(
            "rename-package: files were rewritten, but {}; inspect generated state and run `vibe install` explicitly",
            install
                .error
                .as_deref()
                .unwrap_or("install outcome is unknown")
        );
    }
    Ok(())
}
