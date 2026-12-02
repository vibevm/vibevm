//! Bounded package-coordinate rename. Each manifest publication is atomic;
//! the set is not a transaction.
mod census;
mod regenerate;
mod spec_uris;
use crate::output::Context;
use anyhow::{Context as _, Result, bail};
use census::RenamePlan;
use clap::Args;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
};
use vibe_safefs::{Project, PublishStage};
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
fn ensure_current(project: &Project, path: &str, expected: &str) -> Result<()> {
    if project
        .read_file(path)
        .with_context(|| format!("{CHANGED}: `{path}`"))?
        .as_deref()
        != Some(expected.as_bytes())
    {
        bail!("{CHANGED}: `{path}`");
    }
    Ok(())
}
fn execute(args: &RenamePackageArgs, plan: &RenamePlan, effect: &mut Effect) -> Result<()> {
    effect.pending = plan.edits.iter().map(|e| e.path.clone()).collect();
    let project = Project::open(&plan.root)?;
    project.preflight_set(&effect.pending)?;
    let current = Workspace::discover(&args.path)
        .with_context(|| format!("{CHANGED}: `{}`", args.path.display()))?;
    let paths: BTreeSet<_> = current
        .iter_nodes()
        .map(|(rel, _)| census::manifest_path(rel))
        .collect();
    let expected: BTreeSet<_> = plan.inputs.keys().cloned().collect();
    if current.root != plan.root {
        bail!("{CHANGED}: `{}`", current.root.display());
    }
    if let Some(path) = paths.symmetric_difference(&expected).next() {
        bail!("{CHANGED}: `{path}`");
    }
    for (path, text) in &plan.inputs {
        ensure_current(&project, path, text)?;
    }
    plan.specs.revalidate(&current)?;
    if args.dry_run {
        return Ok(());
    }
    for edit in &plan.edits {
        ensure_current(&project, &edit.path, &edit.original)?;
        match project.write_atomic(&edit.path, edit.rewritten.as_bytes()) {
            Ok(p) => {
                effect.directories(&plan.root, p.created_directories);
                effect.written.push(edit.path.clone());
            }
            Err(e) => {
                let stage = e.stage;
                effect.directories(&plan.root, e.created_directories);
                if matches!(stage, PublishStage::PossiblyPublished) {
                    effect.uncertain.push(edit.path.clone());
                    effect.pending.remove(0);
                }
                return Err(e
                    .source
                    .context(format!("publishing `{}`: {stage:?}", edit.path)));
            }
        }
        effect.pending.remove(0);
    }
    effect.state = "complete";
    Ok(())
}

pub(super) fn run(ctx: &Context, args: RenamePackageArgs, offline: bool) -> Result<()> {
    let planned = prepare(&args);
    let mut effect = Effect::new();
    let (plan, result) = match planned {
        Ok(p) => {
            let r = execute(&args, &p, &mut effect);
            (Some(p), r)
        }
        Err(e) => (None, Err(e)),
    };
    if let Err(e) = &result {
        effect.error = Some(format!("{e:#}"));
        effect.state = if !effect.uncertain.is_empty() {
            "unknown"
        } else if !effect.written.is_empty() {
            "partial"
        } else {
            "not-started"
        };
        effect.next_action = Some(if effect.state == "not-started" {
            "resolve the refusal and preview again"
        } else {
            "inspect reported paths and resolve publication state; then preview again before applying"
        });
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
    let scope = serde_json::json!({"operation":"package-coordinate","census":"bounded","declared":["workspace-manifests","native-spec-uris"],"complete_within_declared":plan.is_some(),"project_complete":false,"excluded":["non-key-manifest-references","non-uri-spec-text","non-md-xml-spec-files","skipped-directories","symlinks","source-code","external-profiles","outside-workspace","generated-materializations"]});
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":result.is_ok() && install_ok,"command":"refactor rename-package","from":args.old,"to":args.new,"dry_run":args.dry_run,"applied":!effect.written.is_empty(),"edits":edits,"untouched":untouched,"scope":scope,"effect":effect,"install":install}))?;
    } else {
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
