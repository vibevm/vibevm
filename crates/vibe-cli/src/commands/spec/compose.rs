specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-045#ORDINARY-COMMONMARK-PARSER");

use std::io::Write;
use std::path::Path;

use anyhow::{Context as _, Result};
use serde::Serialize;
use vibe_safefs::{CommitFailure, Project};
use vibe_specdoc::compose::{
    ComposeError, ComposeLayer, ComposePlan, ComposeStrategy, LayerDisposition, LayerPlan,
    PlaceholderMatch, SectionMatch, compose_plan,
};

use crate::cli::{SpecComposeArgs, SpecComposeStrategyArg};
use crate::commands::init::strip_unc_public;
use crate::output::Context;

#[derive(Serialize)]
struct SpecComposeReport {
    protocol: &'static str,
    mode: &'static str,
    state: &'static str,
    base: String,
    output: Option<String>,
    written: bool,
    plan: Option<ComposePlanDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    composed: Option<String>,
    diagnostics: Vec<ComposeDiagnostic>,
}

#[derive(Serialize)]
struct ComposeDiagnostic {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<String>,
}

#[derive(Serialize)]
struct ComposePlanDto {
    line_ending: &'static str,
    preserved_frontmatter: bool,
    preserved_managed_prefix: bool,
    effective_start_index: usize,
    output_bytes: usize,
    layers: Vec<LayerPlanDto>,
}

#[derive(Serialize)]
struct LayerPlanDto {
    index: usize,
    label: Option<String>,
    strategy: StrategyDto,
    disposition: &'static str,
    replaced_by_index: Option<usize>,
    section_match: Option<SectionMatchDto>,
    placeholder_match: Option<PlaceholderMatchDto>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum StrategyDto {
    Replace,
    Prepend,
    Append,
    Wrap { placeholder: String },
    ReplaceSection { selector: String },
}

#[derive(Serialize)]
struct SectionMatchDto {
    heading: String,
    level: u8,
    byte_start: usize,
    byte_end: usize,
    line_start: usize,
    line_end: usize,
}

#[derive(Serialize)]
struct PlaceholderMatchDto {
    placeholder: String,
    byte_offset: usize,
    occurrences: usize,
}

impl From<&ComposeStrategy> for StrategyDto {
    fn from(value: &ComposeStrategy) -> Self {
        match value {
            ComposeStrategy::Replace => Self::Replace,
            ComposeStrategy::Prepend => Self::Prepend,
            ComposeStrategy::Append => Self::Append,
            ComposeStrategy::Wrap { placeholder } => Self::Wrap {
                placeholder: placeholder.clone(),
            },
            ComposeStrategy::ReplaceSection { selector } => Self::ReplaceSection {
                selector: selector.clone(),
            },
        }
    }
}

impl From<&SectionMatch> for SectionMatchDto {
    fn from(value: &SectionMatch) -> Self {
        Self {
            heading: value.heading.clone(),
            level: value.level,
            byte_start: value.byte_start,
            byte_end: value.byte_end,
            line_start: value.line_start,
            line_end: value.line_end,
        }
    }
}

impl From<&PlaceholderMatch> for PlaceholderMatchDto {
    fn from(value: &PlaceholderMatch) -> Self {
        Self {
            placeholder: value.placeholder.clone(),
            byte_offset: value.byte_offset,
            occurrences: value.occurrences,
        }
    }
}

impl From<&LayerPlan> for LayerPlanDto {
    fn from(value: &LayerPlan) -> Self {
        let (disposition, replaced_by_index) = match value.disposition {
            LayerDisposition::Applied => ("applied", None),
            LayerDisposition::TruncatedByReplace { replaced_by_index } => {
                ("truncated_by_replace", Some(replaced_by_index))
            }
        };
        Self {
            index: value.index,
            label: value.label.clone(),
            strategy: StrategyDto::from(&value.strategy),
            disposition,
            replaced_by_index,
            section_match: value.section_match.as_ref().map(SectionMatchDto::from),
            placeholder_match: value
                .placeholder_match
                .as_ref()
                .map(PlaceholderMatchDto::from),
        }
    }
}

impl From<&ComposePlan> for ComposePlanDto {
    fn from(value: &ComposePlan) -> Self {
        Self {
            line_ending: value.line_ending.label(),
            preserved_frontmatter: value.preserved_frontmatter,
            preserved_managed_prefix: value.preserved_managed_prefix,
            effective_start_index: value.effective_start_index,
            output_bytes: value.output.len(),
            layers: value.layers.iter().map(LayerPlanDto::from).collect(),
        }
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn build_strategy(args: &SpecComposeArgs) -> Result<ComposeStrategy, ComposeDiagnostic> {
    match args.strategy {
        SpecComposeStrategyArg::ReplaceSection => {
            let Some(selector) = args.selector.as_deref().filter(|s| !s.trim().is_empty()) else {
                return Err(ComposeDiagnostic {
                    code: "invalid_arguments",
                    message: "--selector is required when --strategy is replace-section".into(),
                    fix: Some("pass --selector <HEADING_OR_SLUG>".into()),
                });
            };
            Ok(ComposeStrategy::ReplaceSection {
                selector: selector.to_owned(),
            })
        }
        other => {
            if args.selector.is_some() {
                return Err(ComposeDiagnostic {
                    code: "invalid_arguments",
                    message: "--selector is only valid with --strategy replace-section".into(),
                    fix: Some("remove --selector or pass --strategy replace-section".into()),
                });
            }
            Ok(match other {
                SpecComposeStrategyArg::Replace => ComposeStrategy::Replace,
                SpecComposeStrategyArg::Prepend => ComposeStrategy::Prepend,
                SpecComposeStrategyArg::Append => ComposeStrategy::Append,
                SpecComposeStrategyArg::Wrap => ComposeStrategy::Wrap {
                    placeholder: args.placeholder.clone(),
                },
                SpecComposeStrategyArg::ReplaceSection => unreachable!(),
            })
        }
    }
}

fn map_compose_error(err: &ComposeError) -> ComposeDiagnostic {
    let (code, fix) = match err {
        ComposeError::EmptyPlaceholder => (
            "empty_placeholder",
            Some("pass a non-empty --placeholder token"),
        ),
        ComposeError::PlaceholderNotFound { .. } => (
            "placeholder_not_found",
            Some("include the exact --placeholder token once in the wrap layer"),
        ),
        ComposeError::PlaceholderAmbiguous { .. } => (
            "placeholder_ambiguous",
            Some("ensure the --placeholder token appears exactly once in the wrap layer"),
        ),
        ComposeError::EmptySelector => (
            "empty_selector",
            Some("pass a non-empty ATX heading title or slug via --selector"),
        ),
        ComposeError::SectionNotFound { .. } => (
            "section_not_found",
            Some("check that an ATX heading outside fences/comments matches --selector"),
        ),
        ComposeError::SectionAmbiguous { .. } => (
            "section_ambiguous",
            Some("disambiguate duplicate ATX headings or use a unique heading/anchor"),
        ),
        ComposeError::ManagedPrefixViolation { .. } => (
            "managed_prefix_violation",
            Some("keep <vibevm>...</vibevm> and vibe:lane-* boot prefixes intact"),
        ),
    };
    ComposeDiagnostic {
        code,
        message: err.to_string(),
        fix: fix.map(str::to_owned),
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .with_context(|| format!("invalid UTF-8 output filename `{}`", path.display()))?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !parent.exists() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent directory `{}`", parent.display()))?;
    }
    let abs_parent = strip_unc_public(
        parent
            .canonicalize()
            .with_context(|| format!("canonicalizing `{}`", parent.display()))?,
    );
    let project = Project::open(&abs_parent)?;
    let dir = project.root_dir()?;
    let mut stage = project.prepare_in(&dir, file_name, bytes, None)?;
    match stage.commit_replace() {
        Ok(_) => Ok(()),
        Err(CommitFailure::BeforePublication(err)) => {
            let _ = stage.discard();
            Err(err)
        }
        Err(CommitFailure::Published { source, .. }) => Err(source),
    }
}

fn execute(args: &SpecComposeArgs) -> Result<ComposePlan, ComposeDiagnostic> {
    let strategy = build_strategy(args)?;
    let base_text = std::fs::read_to_string(&args.base).map_err(|err| ComposeDiagnostic {
        code: "io_error",
        message: format!("reading base `{}`: {err}", display_path(&args.base)),
        fix: Some("provide a readable UTF-8 Markdown file via --base".into()),
    })?;
    let mut compose_layers = Vec::with_capacity(args.layers.len());
    for layer_path in &args.layers {
        let content = std::fs::read_to_string(layer_path).map_err(|err| ComposeDiagnostic {
            code: "io_error",
            message: format!("reading layer `{}`: {err}", display_path(layer_path)),
            fix: Some("provide a readable UTF-8 Markdown file via --layer".into()),
        })?;
        compose_layers.push(
            ComposeLayer::new(strategy.clone(), content).with_label(display_path(layer_path)),
        );
    }
    compose_plan(&base_text, &compose_layers).map_err(|err| map_compose_error(&err))
}

fn print_human_plan(plan: &ComposePlan) {
    println!(
        "line_ending={} frontmatter={} managed_prefix={} effective_start={} output_bytes={}",
        plan.line_ending.label(),
        plan.preserved_frontmatter,
        plan.preserved_managed_prefix,
        plan.effective_start_index,
        plan.output.len()
    );
    for layer in &plan.layers {
        let label = layer.label.as_deref().unwrap_or("<inline>");
        let disp = match layer.disposition {
            LayerDisposition::Applied => "applied".to_owned(),
            LayerDisposition::TruncatedByReplace { replaced_by_index } => {
                format!("truncated_by_replace({replaced_by_index})")
            }
        };
        let mut detail = String::new();
        if let Some(sec) = &layer.section_match {
            detail = format!(
                " section=\"{}\" level={} lines={}..={} bytes={}..{}",
                sec.heading, sec.level, sec.line_start, sec.line_end, sec.byte_start, sec.byte_end
            );
        } else if let Some(pm) = &layer.placeholder_match {
            detail = format!(
                " placeholder=\"{}\" offset={} occurrences={}",
                pm.placeholder, pm.byte_offset, pm.occurrences
            );
        }
        println!("  [{}] {} ({}){}", layer.index, label, disp, detail);
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-045#ORDINARY-COMMONMARK-PARSER"
)]
pub(super) fn run(ctx: &Context, args: SpecComposeArgs) -> Result<Option<u8>> {
    let mode = if args.plan_only {
        "plan-only"
    } else if args.output.is_some() {
        "write"
    } else {
        "stdout"
    };
    let mut report = SpecComposeReport {
        protocol: "vibe-spec-compose/1",
        mode,
        state: "ok",
        base: display_path(&args.base),
        output: args.output.as_deref().map(display_path),
        written: false,
        plan: None,
        composed: None,
        diagnostics: Vec::new(),
    };

    let mut raw_plan = None;
    match execute(&args) {
        Ok(plan) => {
            report.plan = Some(ComposePlanDto::from(&plan));
            if !args.plan_only {
                if let Some(output_path) = &args.output {
                    if let Err(err) = atomic_write(output_path, plan.output.as_bytes()) {
                        report.state = "refused";
                        report.diagnostics.push(ComposeDiagnostic {
                            code: "write_error",
                            message: format!("writing `{}`: {err:#}", display_path(output_path)),
                            fix: Some(
                                "verify the output path is a writable regular file location".into(),
                            ),
                        });
                    } else {
                        report.written = true;
                    }
                } else if ctx.is_json() {
                    report.composed = Some(plan.output.clone());
                }
            }
            raw_plan = Some(plan);
        }
        Err(diag) => {
            report.state = "refused";
            report.diagnostics.push(diag);
        }
    }

    if ctx.is_json() {
        let mut json = serde_json::to_string_pretty(&report)?;
        json.push('\n');
        std::io::stdout().lock().write_all(json.as_bytes())?;
    } else if report.state != "ok" {
        for diag in &report.diagnostics {
            eprintln!("{}", diag.message);
            if let Some(fix) = &diag.fix {
                eprintln!("{fix}");
            }
        }
    } else if let Some(plan) = raw_plan {
        if args.plan_only {
            print_human_plan(&plan);
        } else if let Some(output_path) = &args.output {
            if !ctx.is_quiet() {
                println!("{}", display_path(output_path));
            }
        } else {
            std::io::stdout().lock().write_all(plan.output.as_bytes())?;
        }
    }

    Ok((report.state != "ok").then_some(1))
}
