specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use super::{
    diff::{self, ThreeWay},
    record::{DeriveFileRow, DeriveRecords},
    source,
};
use crate::output;
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::path::Path;
use vibe_safefs::{Project, PublishError};

#[derive(Serialize)]
struct RebaseReport<'a> {
    ok: bool,
    command: &'static str,
    name: &'a str,
    from_version: &'a str,
    to_version: &'a str,
    applied: bool,
    updates: Vec<&'a str>,
    conflicts: Vec<&'a str>,
}

impl RebaseReport<'_> {
    fn emit(&self, ctx: &output::Context) -> Result<()> {
        if ctx.is_json() {
            return ctx.emit_json(self);
        }
        ctx.summary(&format!(
            "{}: {} -> {}",
            self.name, self.from_version, self.to_version
        ));
        for path in &self.updates {
            ctx.summary(&format!("update {path}"));
        }
        for path in &self.conflicts {
            ctx.summary(&format!("conflict {path}"));
        }
        Ok(())
    }
}

pub(super) fn run_rebase(
    ctx: &output::Context,
    root: &Path,
    name: &str,
    accept: bool,
    keep_local: bool,
) -> Result<()> {
    let mut records = DeriveRecords::read(root)?;
    let record = records.find(name)?.clone();
    let comparison = diff::compare(root, &record)?;
    let installed = source::installed(root, &record.package)?;
    let upstream = source::members(&installed.record, &record.path);
    if upstream.is_empty() {
        bail!(
            "`{}` no longer exists in {}@{}; remove the copy with `vibe derive remove`",
            record.path,
            record.package,
            installed.version
        );
    }
    let mut report = RebaseReport {
        ok: true,
        command: "derive rebase",
        name,
        from_version: &record.version,
        to_version: &comparison.upstream_version,
        applied: false,
        updates: Vec::new(),
        conflicts: Vec::new(),
    };
    let mut updates = Vec::new();
    for row in &comparison.rows {
        match row.status {
            ThreeWay::UpstreamChanged | ThreeWay::UpstreamAdded => {
                report.updates.push(&row.path);
                updates.push(row);
            }
            ThreeWay::BothChanged => report.conflicts.push(&row.path),
            ThreeWay::Same | ThreeWay::LocalChanged => {}
        }
    }
    if !accept {
        return report.emit(ctx);
    }
    if !keep_local && !report.conflicts.is_empty() {
        bail!(
            "derived copy `{name}` has conflicts in {}; nothing was changed. Rerun with --accept --keep-local to keep your versions and move the base to {}",
            report.conflicts.join(", "),
            report.to_version
        );
    }
    // Do not advance to a different installation than the one the plan compared.
    let compared = comparison.rows.iter().filter_map(|row| {
        row.upstream.as_ref().map(|bytes| {
            (
                row.path.as_str(),
                vibe_workspace::vibedeps::sha256_bytes(bytes),
            )
        })
    });
    ensure!(
        installed.version.to_string() == comparison.upstream_version
            && compared.eq(upstream.iter().map(|m| (m.rel.as_str(), m.sha256.clone()))),
        "installed source changed during rebase; rerun the comparison"
    );
    let project = Project::open(root)?;
    for row in &updates {
        let path = format!("{}/{}", record.to, row.path);
        ensure!(
            project.read_source_bytes(&path)?.as_deref() == row.local.as_deref(),
            "`{path}` changed during rebase; rerun the comparison"
        );
    }
    for row in updates {
        let path = format!("{}/{}", record.to, row.path);
        if let Some(bytes) = &row.upstream {
            project
                .write_atomic(&path, bytes)
                .map_err(PublishError::into_report)?;
        } else {
            project.remove_file(&path)?;
        }
    }
    let stored = records
        .copies
        .iter_mut()
        .find(|copy| copy.name == name)
        .context("derived copy missing from records")?;
    stored.version.clone_from(&comparison.upstream_version);
    stored.files = upstream
        .into_iter()
        .map(|m| DeriveFileRow {
            path: m.rel,
            sha256: m.sha256,
        })
        .collect();
    records.write(root)?;
    report.applied = true;
    report.emit(ctx)
}
