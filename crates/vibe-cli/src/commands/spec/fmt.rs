specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK");

mod preflight;

use crate::{cli::SpecFmtArgs, output::Context};
use serde::Serialize;
use std::io::Write;
use vibe_dialect::{
    Diagnostic, Severity,
    diagnostic::{UNSUPPORTED_CONSTRUCT, sort_diagnostics},
};

#[derive(Serialize)]
struct SpecFmtReport {
    protocol: &'static str,
    mode: &'static str,
    state: &'static str,
    files: Vec<FileRow>,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Serialize)]
struct FileRow {
    path: String,
    canonical: Option<bool>,
    written: bool,
    comments: Vec<CommentLocation>,
}

#[derive(Serialize)]
struct CommentLocation {
    file: String,
    line: usize,
}

fn refusal(path: &str, reason: impl std::fmt::Display) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code: UNSUPPORTED_CONSTRUCT,
        message: format!("cannot format {path}: {reason}"),
        file: Some(path.into()),
        start_line: None,
        end_line: None,
        address: None,
        fix: Some("supply a regular editable native spec file".into()),
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK")]
pub(super) fn run(ctx: &Context, args: SpecFmtArgs) -> anyhow::Result<Option<u8>> {
    let mut diagnostics = Vec::new();
    let inputs = preflight::batch(&args.path, args.paths, &mut diagnostics);
    let files: Vec<_> = inputs.iter().map(|input| input.row()).collect();
    if !args.check
        && diagnostics.is_empty()
        && let Some(first) = files.first()
    {
        diagnostics.push(refusal(&first.path, "write mode is not available"));
    }
    sort_diagnostics(&mut diagnostics);
    let state = if !diagnostics.is_empty() {
        "refused"
    } else if files.iter().any(|row| row.canonical == Some(false)) {
        "different"
    } else {
        "ok"
    };
    let report = SpecFmtReport {
        protocol: "vibe-spec-fmt/1",
        mode: if args.check { "check" } else { "write" },
        state,
        files,
        diagnostics,
    };
    if ctx.is_json() {
        let mut json = serde_json::to_string_pretty(&report)?;
        json.push('\n');
        std::io::stdout().lock().write_all(json.as_bytes())?;
    } else {
        if args.check {
            for row in report
                .files
                .iter()
                .filter(|row| row.canonical == Some(false))
            {
                println!("{}", row.path);
                for comment in &row.comments {
                    println!("  {}:{}", comment.file, comment.line);
                }
            }
        }
        for d in &report.diagnostics {
            eprintln!("{}", d.message);
            if let Some(fix) = &d.fix {
                eprintln!("{fix}");
            }
        }
    }
    Ok((state != "ok").then_some(1))
}
