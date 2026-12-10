//! `vibe change rebase`: compare and move origin captures.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE");

use super::home::{ChangeHome, change_home};
use crate::{cli::ChangeRebaseArgs, output::Context};
use anyhow::Result;
use vibe_core::manifest::change::{
    ChangeOrigin, ChangeOriginDocument, OriginRebase, plan_origin_rebase,
};
use vibe_dialect::{Diagnostic, Severity, diagnostic::NO_ORIGINS_TO_REBASE};
use vibe_requirements::change::{OriginCapture, SavedChange, capture_origin, read_saved_change};

#[derive(serde::Serialize)]
struct RebaseReport {
    change_id: String,
    applied: bool,
    origins: Vec<OriginReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<Diagnostic>,
}

#[derive(serde::Serialize)]
struct OriginReport {
    pinned: String,
    installed: Option<String>,
    manifest: &'static str,
    documents: Vec<DocumentReport>,
}

#[derive(serde::Serialize)]
struct DocumentReport {
    address: String,
    status: &'static str,
}

struct Observation<'a> {
    origin: &'a ChangeOrigin,
    documents: Vec<(&'a ChangeOriginDocument, Option<OriginCapture>)>,
}

fn status(saved: &str, installed: Option<&str>) -> &'static str {
    match installed {
        None => "missing",
        Some(actual) if actual == saved => "unchanged",
        Some(_) => "changed",
    }
}

impl<'a> Observation<'a> {
    fn read(origin: &'a ChangeOrigin, home: &ChangeHome) -> Self {
        let documents = origin
            .documents
            .iter()
            .map(|doc| {
                let capture = capture_origin(&home.world_root, &home.consumer, &doc.address).ok();
                (doc, capture)
            })
            .collect();
        Self { origin, documents }
    }

    fn first_capture(&self) -> Option<&OriginCapture> {
        self.documents.iter().find_map(|(_, cap)| cap.as_ref())
    }

    fn report(&self) -> OriginReport {
        let first = self.first_capture();
        OriginReport {
            pinned: self.origin.package.clone(),
            installed: first.map(|c| c.package.clone()),
            manifest: status(
                &self.origin.manifest_sha256,
                first.map(|c| c.manifest_sha256.as_str()),
            ),
            documents: self
                .documents
                .iter()
                .map(|(doc, cap)| DocumentReport {
                    address: doc.address.clone(),
                    status: status(
                        &doc.sha256,
                        cap.as_ref().map(|c| c.document_sha256.as_str()),
                    ),
                })
                .collect(),
        }
    }

    fn replacements(&self) -> Result<Vec<(&str, &str)>> {
        self.documents.iter().map(|(doc, capture)| {
            let address = doc.address.as_str();
            let capture = capture.as_ref().ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE: {address} no longer resolves in the installed world; fix surface: reinstall the origin or edit change.toml"))?;
            Ok((address, capture.document_sha256.as_str()))
        }).collect()
    }
}

fn apply(home: &ChangeHome, saved: &SavedChange, observations: &[Observation<'_>]) -> Result<bool> {
    let documents = observations
        .iter()
        .map(Observation::replacements)
        .collect::<Result<Vec<_>>>()?;
    let mut rebases = Vec::with_capacity(observations.len());
    for (obs, documents) in observations.iter().zip(&documents) {
        let first = obs.first_capture().ok_or_else(|| {
            anyhow::anyhow!("origin {} has no captured documents", obs.origin.package)
        })?;
        rebases.push(OriginRebase {
            package: &obs.origin.package,
            new_package: &first.package,
            new_manifest_sha256: &first.manifest_sha256,
            documents,
        });
    }
    let dir = saved.manifest.directory();
    let plan = plan_origin_rebase(
        std::str::from_utf8(&saved.manifest_bytes)?,
        &home.context,
        dir,
        &rebases,
    )?;
    if plan.edits.is_empty() {
        return Ok(false);
    }
    vibe_safefs::Project::open(&home.selected_root)?
        .write_atomic(
            &vibe_core::machine_json_path(&dir.join("change.toml")),
            plan.after.as_bytes(),
        )
        .map_err(vibe_safefs::PublishError::into_report)?;
    Ok(true)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE")]
pub(super) fn run(ctx: &Context, args: ChangeRebaseArgs) -> Result<()> {
    let home = change_home(&args.path, &args.target_pair)?;
    let saved = read_saved_change(
        &home.selected_root,
        home.context.selected_node(),
        None,
        &args.id,
    )?;
    if saved.manifest.origins().is_empty() {
        let diagnostic = Diagnostic {
            severity: Severity::Info,
            code: NO_ORIGINS_TO_REBASE,
            message: "This local change has no origin captures to rebase.".into(),
            file: None,
            start_line: None,
            end_line: None,
            address: None,
            fix: None,
        };
        if ctx.is_json() {
            return ctx.emit_json(&RebaseReport {
                change_id: args.id,
                applied: false,
                origins: Vec::new(),
                diagnostics: vec![diagnostic],
            });
        }
        println!("{}: {}", diagnostic.code, diagnostic.message);
        return Ok(());
    }
    let observations: Vec<_> = saved
        .manifest
        .origins()
        .iter()
        .map(|origin| Observation::read(origin, &home))
        .collect();
    let wrote = args.apply && apply(&home, &saved, &observations)?;
    let report = RebaseReport {
        change_id: args.id,
        applied: args.apply,
        origins: observations.iter().map(Observation::report).collect(),
        diagnostics: Vec::new(),
    };
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    for origin in &report.origins {
        println!(
            "origin {} -> {} (manifest {})",
            origin.pinned,
            origin.installed.as_deref().unwrap_or("?"),
            origin.manifest
        );
        for doc in &origin.documents {
            println!("  {}  {}", doc.status, doc.address);
        }
    }
    if wrote {
        println!("rebased {}", report.change_id);
    } else if args.apply {
        println!("{} already matches the installed origins", report.change_id);
    }
    Ok(())
}
