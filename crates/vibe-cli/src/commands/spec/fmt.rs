specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK");

mod preflight;
mod publish;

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
    let mut files: Vec<_> = inputs.iter().map(|input| input.row()).collect();
    if !args.check {
        if !args.allow_comment_loss {
            for row in files.iter().filter(|row| !row.comments.is_empty()) {
                diagnostics.push(Diagnostic {
                    code: vibe_dialect::diagnostic::FORMAT_WOULD_DROP_COMMENTS,
                    message: format!("formatting {} would drop XML comments", row.path),
                    fix: Some(
                        "run vibe spec fmt with --allow-comment-loss to drop the listed comments"
                            .into(),
                    ),
                    ..refusal(&row.path, "")
                });
            }
        }
        if diagnostics.is_empty() {
            diagnostics = publish::write(&inputs);
            if diagnostics.is_empty() {
                for row in &mut files {
                    row.written = row.canonical == Some(false);
                }
            }
        }
    }
    sort_diagnostics(&mut diagnostics);
    let state = if !diagnostics.is_empty() {
        "refused"
    } else if args.check && files.iter().any(|row| row.canonical == Some(false)) {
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
        } else {
            for row in report.files.iter().filter(|row| row.written) {
                println!("{}", row.path);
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
