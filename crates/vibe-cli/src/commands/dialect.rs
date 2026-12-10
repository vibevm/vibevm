//! `vibe dialect`: the dialect editions this vibe reads and the dialect sources
//! of a project (PROP-081 §10).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS");

use anyhow::Result;
use specmark::spec;
use vibe_dialect::{Diagnostic, Severity};

const PROTOCOL: &str = "vibe-dialect-check/1";

#[derive(Debug, serde::Serialize)]
struct CheckReport {
    protocol: &'static str,
    sources: Vec<SourceReport>,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, serde::Serialize)]
struct SourceReport {
    directory: String,
    dialect: String,
    edition: String,
    mount: String,
    recipe: Option<String>,
    files: usize,
    documents: usize,
    changes: usize,
}

use crate::output::Context;

/// List dialect editions, check a node's sources, or sync its generated mirrors.
#[derive(Debug, clap::Args)]
pub struct DialectArgs {
    #[command(subcommand)]
    pub command: DialectCommand,
}

/// The subcommands of `vibe dialect`.
#[derive(Debug, clap::Subcommand)]
pub enum DialectCommand {
    /// Print the recipes of the registry, one `<dialect>/<edition>#<revision>` per line.
    List,
    /// Lower the dialect sources of the selected project in memory and print their diagnostics.
    Check(DialectNodeArgs),
    /// Refresh the selected node's owned dialect mirrors and report what changed.
    Sync(DialectNodeArgs),
}

/// Selection shared by the check and sync subcommands.
#[derive(Debug, clap::Args)]
pub struct DialectNodeArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// Project root, the selected node. Defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: std::path::PathBuf,
}

/// Run one `vibe dialect` subcommand. `Ok(Some(code))` asks the composition
/// root to exit with that code after the output is written.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS")]
pub fn run(ctx: &Context, args: DialectArgs) -> Result<Option<u8>> {
    match args.command {
        DialectCommand::Check(check_args) => Ok(check(ctx, &check_args)),
        DialectCommand::Sync(args) => {
            sync(ctx, &args)?;
            Ok(None)
        }
        DialectCommand::List => {
            list(ctx)?;
            Ok(None)
        }
    }
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CHECK-REPORT")]
fn check(ctx: &Context, args: &DialectNodeArgs) -> Option<u8> {
    match check_report(args).and_then(|report| report.print(ctx)) {
        Ok(status) => status,
        Err(error) => {
            eprintln!("{error:#}");
            Some(1)
        }
    }
}

fn check_report(args: &DialectNodeArgs) -> Result<CheckReport> {
    let selected = super::stealth_select::selected(&args.path, &args.target_pair)?;
    let (_, manifest) = selected
        .workspace
        .iter_nodes()
        .find(|(rel, _)| *rel == selected.selected.as_str())
        .ok_or_else(|| anyhow::anyhow!("the selected path is not a node of its workspace"))?;
    let mut report = CheckReport {
        protocol: PROTOCOL,
        sources: Vec::new(),
        diagnostics: Vec::new(),
    };
    for (row, source) in vibe_core::manifest::dialect_rows(manifest) {
        let directory = row.selector().path();
        let mut summary = SourceReport {
            directory: directory.to_owned(),
            dialect: source.dialect.clone(),
            edition: source.edition.clone(),
            mount: source.mount.clone(),
            recipe: None,
            files: 0,
            documents: 0,
            changes: 0,
        };
        if let Some(recipe) = vibe_dialect::recipe(&source.dialect, &source.edition) {
            let tree = vibe_facts::capture_dialect_tree_anchored(
                &selected.selected_root,
                selected.bound_target.as_deref(),
                row,
                Default::default(),
            )?;
            let mut lowered = recipe.lower(&tree);
            summary.recipe = Some(recipe.id().to_string());
            summary.files = tree.files.len();
            summary.documents = lowered.documents.len();
            summary.changes = lowered.changes.len();
            vibe_dialect::sort_diagnostics(&mut lowered.diagnostics);
            for mut diagnostic in lowered.diagnostics {
                if directory != "."
                    && let Some(file) = &mut diagnostic.file
                {
                    *file = format!("{directory}/{file}");
                }
                report.diagnostics.push(diagnostic);
            }
        } else {
            report.diagnostics.push(Diagnostic {severity: Severity::Error, code: vibe_dialect::diagnostic::UNSUPPORTED_EDITION, message: format!("the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads", source.dialect, source.edition), file: None, start_line: None, end_line: None, address: None, fix: None});
        }
        report.sources.push(summary);
    }
    Ok(report)
}

impl CheckReport {
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CHECK-TEXT")]
    fn print(&self, ctx: &Context) -> Result<Option<u8>> {
        let errors = self
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        if ctx.is_json() {
            println!("{}", serde_json::to_string_pretty(self)?);
        } else {
            println!(
                "dialect-check: sources={} diagnostics={} errors={errors}",
                self.sources.len(),
                self.diagnostics.len()
            );
            if !ctx.is_quiet() {
                for src in &self.sources {
                    println!(
                        "{} recipe={} files={} documents={} changes={}",
                        src.mount,
                        src.recipe.as_deref().unwrap_or("none"),
                        src.files,
                        src.documents,
                        src.changes
                    );
                }
                for d in &self.diagnostics {
                    let location = match (&d.file, d.start_line, d.end_line) {
                        (Some(file), Some(start), Some(end)) => format!("{file}:{start}-{end}"),
                        (Some(file), _, _) => file.clone(),
                        (None, _, _) => "-".into(),
                    };
                    println!(
                        "{} {} {location} {}",
                        d.severity.as_str(),
                        d.code,
                        d.message
                    );
                }
            }
        }
        Ok((errors > 0).then_some(1))
    }
}

fn sync(ctx: &Context, args: &DialectNodeArgs) -> Result<()> {
    let selected = super::stealth_select::selected(&args.path, &args.target_pair)?;
    let manifest = vibe_core::manifest::Manifest::read(&selected.selected_root.join("vibe.toml"))?;
    let mounts = vibe_workspace::install::sync_node_dialect_mirrors_anchored(
        &selected.selected_root,
        &manifest,
        selected.bound_target.as_deref(),
    )?;
    let written: usize = mounts.iter().map(|m| m.written).sum();
    let removed: usize = mounts.iter().map(|m| m.removed).sum();
    if ctx.is_json() {
        println!(
            "{}",
            serde_json::json!({"mounts": mounts, "written": written, "removed": removed})
        );
    } else {
        if !ctx.is_quiet() {
            for m in &mounts {
                println!("{} written={} removed={}", m.mount, m.written, m.removed);
            }
        }
        println!(
            "dialect-sync: mounts={} written={written} removed={removed}",
            mounts.len()
        );
    }
    Ok(())
}

fn list(ctx: &Context) -> Result<()> {
    let ids: Vec<String> = vibe_dialect::recipes()
        .iter()
        .map(ToString::to_string)
        .collect();
    if ctx.is_json() {
        println!("{}", serde_json::to_string(&ids)?);
    } else {
        for id in ids {
            println!("{id}");
        }
    }
    Ok(())
}
