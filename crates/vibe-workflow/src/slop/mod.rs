//! Read-only measurements of the selected authored population.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");
mod code_signals;
pub mod ratchet;
mod spec_smells;
mod test_signals;
use crate::{
    accelerator::{self, MeasurementState, StackObservation},
    error::WorkflowErrorCode,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};
use vibe_safefs::{ChildKind, Pinned, Project};
use vibe_workspace::vibedeps::sha256_bytes;

#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub path: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub subject: String,
    pub identity: String,
    pub passage: String,
}
impl Hit {
    fn new(path: &str, start: usize, passage: &str, subject: &str, identity: &str) -> Self {
        Self {
            path: path.into(),
            start_byte: start,
            end_byte: start + passage.len(),
            subject: subject.into(),
            identity: identity.into(),
            passage: passage.into(),
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Aggregate {
    pub metric: String,
    pub scope: String,
    pub population: String,
    pub unit: String,
    pub subject: String,
    pub subject_revision: Option<String>,
    pub source_sha256: Option<String>,
    pub measurement: Option<usize>,
    pub denominator: Option<usize>,
    pub rate: Option<f64>,
    pub reason: Option<String>,
    pub hits: Vec<Hit>,
}
#[derive(Debug, Serialize)]
pub struct SlopSnapshot {
    pub schema: u32,
    pub domain: String,
    pub aggregates: Vec<Aggregate>,
    pub stacks: Vec<StackObservation>,
}
type Files = BTreeMap<String, String>;
type Census = (usize, usize, Vec<Hit>);
struct Output<'a> {
    scope: &'a str,
    digest: String,
    rows: Vec<Aggregate>,
}
impl Output<'_> {
    fn add(
        &mut self,
        metric: &str,
        subject: &str,
        population: &str,
        unit: &str,
        census: Option<Census>,
        reason: &str,
    ) {
        let (measurement, denominator, mut hits) =
            census.map_or((None, None, vec![]), |(n, d, h)| (Some(n), Some(d), h));
        hits.sort_by(|a, b| {
            (&a.path, a.start_byte, &a.subject).cmp(&(&b.path, b.start_byte, &b.subject))
        });
        self.rows.push(Aggregate {
            metric: metric.into(),
            scope: subject.into(),
            subject: subject.into(),
            population: population.into(),
            unit: unit.into(),
            measurement,
            denominator,
            rate: measurement
                .zip(denominator.filter(|d| *d != 0))
                .map(|(n, d)| n as f64 / d as f64),
            hits,
            reason: measurement.is_none().then(|| reason.into()),
            subject_revision: None,
            source_sha256: Some(self.digest.clone()),
        });
    }
}
struct Sha256Writer(Sha256);

impl Sha256Writer {
    fn new() -> Self {
        Self(Sha256::new())
    }

    fn finish_hex(self) -> String {
        format!("{:x}", self.0.finalize())
    }
}

impl io::Write for Sha256Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn excluded(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".vibe"
            | "target"
            | "generated"
            | "node_modules"
            | "vibepacks"
            | "vibedeps"
            | "boot"
            | ".agents"
            | ".claude"
            | ".opencode"
            | ".qwen"
            | ".worktrees"
            | ".zcode"
    )
}
type CargoWorkspace = Option<(Vec<String>, Vec<String>)>;

fn walk(project: &Project, dir: &Pinned, base: &str, files: &mut Files) -> Option<()> {
    walk_inner(project, dir, base, &None, files)
}

fn walk_inner(
    project: &Project,
    dir: &Pinned,
    base: &str,
    ws: &CargoWorkspace,
    files: &mut Files,
) -> Option<()> {
    let names = project.child_names(dir).ok()?;
    if !base.is_empty() && names.iter().any(|n| n == ".git") {
        return Some(());
    }
    let root_ws;
    let ws = if base.is_empty() {
        root_ws = if names.iter().any(|n| n == "Cargo.toml") {
            crate::diagnose::tree::cargo_workspace_members(project, "")
        } else {
            None
        };
        &root_ws
    } else {
        ws
    };
    if !base.is_empty() {
        let has_other_manifest = names.iter().any(|n| {
            matches!(
                n.as_str(),
                "vibe.toml" | "package.json" | "go.mod" | "pyproject.toml"
            )
        });
        let has_cargo = names.iter().any(|n| n == "Cargo.toml");
        if has_other_manifest {
            return Some(());
        }
        if has_cargo {
            let folded = ws.as_ref().is_some_and(|(m, e)| {
                crate::diagnose::tree::cargo_workspace_matches(base.trim_end_matches('/'), m, e)
            });
            if !folded {
                return Some(());
            }
        }
    }
    for name in names.into_iter().filter(|n| !excluded(n)) {
        let path = format!("{base}{name}");
        match dir.child_kind(&name).ok()?? {
            ChildKind::Directory => walk_inner(
                project,
                &dir.open_child(&name).ok()?,
                &format!("{path}/"),
                ws,
                files,
            )?,
            ChildKind::Regular => {
                if [
                    ".rs", ".md", ".xml", ".py", ".ts", ".js", ".go", ".java", ".c", ".cpp",
                ]
                .iter()
                .any(|ext| path.ends_with(ext))
                    || name == "specmap.toml"
                {
                    files.insert(
                        path,
                        String::from_utf8(project.read_source_bytes_in(dir, &name).ok()??).ok()?,
                    );
                }
            }
            _ => return None,
        }
    }
    Some(())
}
fn bind(project: &Project, stacks: &mut [StackObservation], subject: Option<&str>, revision: &str) {
    for stack in stacks {
        for f in &mut stack.facilities {
            let digest = f
                .source
                .as_deref()
                .and_then(|path| {
                    project
                        .read_file_snapshot_bounded(path, 2 * 1024 * 1024)
                        .ok()
                        .flatten()
                })
                .map(|r| r.sha256);
            if !(stack.available
                && stack.version.is_some()
                && subject == Some(&f.subject)
                && !revision.is_empty()
                && f.subject_revision.as_deref() == Some(revision)
                && digest.is_some()
                && digest == f.source_sha256
                && f.state == MeasurementState::Observed)
            {
                f.state = MeasurementState::Unknown;
                f.value = None;
            }
            f.source_sha256 = digest;
        }
    }
}
/// Observe the working bytes. A requested revision is only a comparison key for independently bound reports.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
)]
pub fn snapshot(
    root: &Path,
    domain: &str,
    revision: &str,
) -> Result<SlopSnapshot, WorkflowErrorCode> {
    let unsafe_path = |_| WorkflowErrorCode::UnsafePath;
    let consumer = Project::open(root).map_err(unsafe_path)?;
    snapshot_held(&consumer, domain, revision)
}
pub(crate) fn snapshot_held(
    consumer: &Project,
    domain: &str,
    revision: &str,
) -> Result<SlopSnapshot, WorkflowErrorCode> {
    let unsafe_path = |_| WorkflowErrorCode::UnsafePath;
    let parts: Vec<_> = domain.split('/').collect();
    if parts.iter().any(|p| excluded(p)) {
        return Err(WorkflowErrorCode::UnsafePath);
    }
    let dir = consumer
        .dir(if domain == "." { &[] } else { &parts }, false)
        .map_err(unsafe_path)?;
    let project = Project::open(dir.path()).map_err(unsafe_path)?;
    if project.root_identity().map_err(unsafe_path)? != dir.identity().map_err(unsafe_path)? {
        return Err(WorkflowErrorCode::UnsafePath);
    }
    let mut files = Files::new();
    let complete = walk(&project, &dir, "", &mut files).is_some();
    let mut writer = Sha256Writer::new();
    serde_json::to_writer(&mut writer, &files).map_err(|_| WorkflowErrorCode::InvalidState)?;
    let digest = writer.finish_hex();
    let mut out = Output {
        scope: domain,
        digest,
        rows: vec![],
    };
    let inventory = complete.then_some(&files);
    spec_smells::measure(&mut out, &project, inventory);
    code_signals::measure(&mut out, inventory);
    out.rows.sort_by(|a, b| {
        (&a.metric, &a.scope, &a.population, &a.unit).cmp(&(
            &b.metric,
            &b.scope,
            &b.population,
            &b.unit,
        ))
    });
    let selected = vibe_workspace::Workspace::discover_selected(dir.path()).ok();
    let mut stacks = accelerator::inspect_with(&project, selected.as_ref());
    bind(
        &project,
        &mut stacks,
        selected.as_ref().map(|s| s.selected.as_str()),
        revision,
    );
    if !consumer.original_ancestry_matches() || !project.original_ancestry_matches() {
        return Err(WorkflowErrorCode::UnsafePath);
    }
    Ok(SlopSnapshot {
        schema: 1,
        domain: domain.into(),
        aggregates: out.rows,
        stacks,
    })
}

pub(crate) fn attach(project: &Project, row: &mut crate::diagnose::DomainRow) {
    match snapshot_held(project, &row.domain, "") {
        Ok(s) => row.snapshot = Some(s),
        Err(code) => row.missing.push(format!("slop snapshot: {code}")),
    }
}
