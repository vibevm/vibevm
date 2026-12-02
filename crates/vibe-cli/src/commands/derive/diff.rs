specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use super::{
    record::{DeriveRecord, DeriveRecords},
    show, source,
};
use crate::{commands::vvm::site::diff::line_diff, output};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum ThreeWay {
    Same,
    LocalChanged,
    UpstreamChanged,
    BothChanged,
    UpstreamAdded,
}

impl ThreeWay {
    fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::LocalChanged => "local-changed",
            Self::UpstreamChanged => "upstream-changed",
            Self::BothChanged => "both-changed",
            Self::UpstreamAdded => "upstream-added",
        }
    }
}

fn classify(base: Option<&str>, local: Option<&str>, upstream: Option<&str>) -> ThreeWay {
    if local == upstream {
        ThreeWay::Same
    } else if upstream == base {
        ThreeWay::LocalChanged
    } else if base.is_none() && local.is_none() {
        ThreeWay::UpstreamAdded
    } else if local == base {
        ThreeWay::UpstreamChanged
    } else {
        ThreeWay::BothChanged
    }
}

pub(super) struct DiffRow {
    pub(super) path: String,
    pub(super) status: ThreeWay,
    pub(super) local: Option<Vec<u8>>,
    pub(super) upstream: Option<Vec<u8>>,
}

pub(super) struct Comparison {
    pub(super) upstream_version: String,
    pub(super) rows: Vec<DiffRow>,
}

pub(super) fn compare(root: &Path, record: &DeriveRecord) -> Result<Comparison> {
    let installed = source::installed(root, &record.package)?;
    let mut upstream = BTreeMap::new();
    for member in source::members(&installed.record, &record.path) {
        let bytes = source::read_member(&installed.slot, &member)?;
        upstream.insert(member.rel, (member.sha256, bytes));
    }
    let project = vibe_safefs::Project::open(root)?;
    let local = if project
        .dir_if_present(&record.to.split('/').collect::<Vec<_>>())?
        .is_some()
    {
        show::walk(&root.join(&record.to))?
    } else {
        BTreeMap::new()
    };
    let base: BTreeMap<_, _> = record
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.sha256.as_str()))
        .collect();
    let paths: BTreeSet<String> = base
        .keys()
        .map(|p| p.to_string())
        .chain(local.keys().cloned())
        .chain(upstream.keys().cloned())
        .collect();
    let mut rows = Vec::with_capacity(paths.len());
    for path in paths {
        let local_hash = local.get(&path);
        let bytes = if let Some(hash) = local_hash {
            let rel = format!("{}/{}", record.to, path);
            let bytes = project
                .read_source_bytes(&rel)?
                .with_context(|| format!("`{rel}` disappeared during comparison"))?;
            ensure!(
                vibe_workspace::vibedeps::sha256_bytes(&bytes) == *hash,
                "`{rel}` changed during comparison"
            );
            Some(bytes)
        } else {
            None
        };
        let current = upstream.remove(&path);
        let status = classify(
            base.get(path.as_str()).copied(),
            local_hash.map(String::as_str),
            current.as_ref().map(|(hash, _)| hash.as_str()),
        );
        rows.push(DiffRow {
            path,
            status,
            local: bytes,
            upstream: current.map(|(_, bytes)| bytes),
        });
    }
    Ok(Comparison {
        upstream_version: installed.version.to_string(),
        rows,
    })
}

fn is_text(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

pub(super) fn run_diff(ctx: &output::Context, root: &Path, name: &str) -> Result<()> {
    let records = DeriveRecords::read(root)?;
    let record = records.find(name)?;
    let comparison = compare(root, record)?;
    let mut files = Vec::new();
    if !ctx.is_json() {
        ctx.summary(&format!(
            "{name}: {} {} -> {}",
            record.package, record.version, comparison.upstream_version
        ));
    }
    for row in comparison.rows {
        let local = row.local.as_deref().unwrap_or_default();
        let upstream = row.upstream.as_deref().unwrap_or_default();
        let text = is_text(local) && is_text(upstream);
        let diff = if row.status != ThreeWay::Same && text {
            Some(line_diff(
                std::str::from_utf8(local)?,
                std::str::from_utf8(upstream)?,
            ))
        } else {
            None
        };
        if ctx.is_json() {
            files.push(
                serde_json::json!({"path":row.path, "status":row.status, "text":text, "diff":diff}),
            );
        } else if row.status != ThreeWay::Same {
            ctx.summary(&format!("{} {}", row.status.as_str(), row.path));
            if let Some(diff) = diff {
                print!("{diff}");
            }
        }
    }
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":true, "command":"derive diff", "name": name, "package":record.package,"base_version":record.version,"upstream_version": comparison.upstream_version,"files":files}))?;
    }
    Ok(())
}
