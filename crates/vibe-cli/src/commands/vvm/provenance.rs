//! Runtime identity and source provenance for `self current`/`which`/`source`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-019#provenance");

use std::path::{Path, PathBuf};

use anyhow::Result;
use vibe_core::progress::ProgressTask;

use super::error::VvmError;
use super::model::{InstallRecord, Origin};
use super::store::VersionStore;
mod which;
use super::{VvmEnv, git, listing, selfloc, source};
use crate::cli::VvmWhichArgs;
use crate::output;
use which::which_resolution;

fn read_stage<T>(
    ctx: &output::Context,
    label: &str,
    read: impl FnOnce(&ProgressTask) -> Result<T>,
) -> Result<T> {
    let task = ctx.progress().task(label);
    match read(&task) {
        Ok(value) => {
            task.finish();
            Ok(value)
        }
        Err(error) => {
            task.fail(error.to_string());
            Err(error)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceExecution {
    pub executable: PathBuf,
    pub source: PathBuf,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RunningIdentity {
    Installed(InstallRecord),
    Source(SourceExecution),
}

fn running_identity_at(
    store: &VersionStore,
    executable: &Path,
    commit_for: impl FnOnce(&Path) -> Option<String>,
) -> Result<Option<RunningIdentity>> {
    if let Some(location) = selfloc::derive_self(Some(executable))
        && let Some(record) = store.record_at(&location.home)?
    {
        return Ok(Some(RunningIdentity::Installed(record)));
    }
    let Some(source) = exact_root(executable) else {
        return Ok(None);
    };
    let executable = PathBuf::from(source::external_path(executable));
    let commit = commit_for(&source).unwrap_or_else(|| "unknown".to_string());
    Ok(Some(RunningIdentity::Source(SourceExecution {
        executable,
        source,
        commit,
    })))
}

pub(super) fn running_identity(store: &VersionStore) -> Result<Option<RunningIdentity>> {
    let Some(executable) = std::env::current_exe().ok() else {
        return Ok(None);
    };
    running_identity_at(store, &executable, |root| git::rev_parse(root, "HEAD").ok())
}

/// Prefer the managed executable's own immutable identity; bare/dev runs have none.
pub(super) fn running_record(store: &VersionStore) -> Result<Option<InstallRecord>> {
    Ok(match running_identity(store)? {
        Some(RunningIdentity::Installed(record)) => Some(record),
        _ => None,
    })
}

fn exact_root(path: &Path) -> Option<PathBuf> {
    source::find_source_root(path).map(|root| PathBuf::from(source::external_path(&root)))
}

pub(super) fn executable_source_root() -> Option<PathBuf> {
    std::env::current_exe().ok().as_deref().and_then(exact_root)
}

fn resolve_source_path(
    store: &VersionStore,
    record: Option<&InstallRecord>,
    executable: Option<&Path>,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(record) = record {
        return match record.origin {
            Origin::Binary => {
                let source = store.instance_source_dir(&record.version_id(), record.instance);
                source.is_dir().then(|| {
                    source
                        .canonicalize()
                        .unwrap_or_else(|_| source.to_path_buf())
                })
            }
            Origin::External => record
                .source_path
                .as_deref()
                .and_then(|path| exact_root(Path::new(path))),
            Origin::Managed => exact_root(&store.mirror_dir()),
        };
    }
    executable
        .and_then(exact_root)
        .or_else(|| cwd.and_then(exact_root))
}

fn current_source(store: &VersionStore, env: &VvmEnv) -> Result<(PathBuf, Option<InstallRecord>)> {
    let running = running_identity(store)?;
    if let Some(RunningIdentity::Source(source)) = running.as_ref() {
        return Ok((source.source.clone(), None));
    }
    let record = match running {
        Some(RunningIdentity::Installed(record)) => Some(record),
        None => store.active()?,
        Some(RunningIdentity::Source(_)) => unreachable!(),
    };
    let path = resolve_source_path(store, record.as_ref(), None, env.cwd.as_deref())
        .ok_or(VvmError::NoSource)?;
    Ok((path, record))
}

fn same_record(left: &InstallRecord, right: &InstallRecord) -> bool {
    left.version_id() == right.version_id() && left.instance == right.instance
}

fn marks(
    record: &InstallRecord,
    active: Option<&InstallRecord>,
    running: Option<&InstallRecord>,
) -> listing::Marks {
    listing::Marks {
        active: active.is_some_and(|item| same_record(item, record)),
        running: running.is_some_and(|item| same_record(item, record)),
    }
}

fn running_json(identity: Option<&RunningIdentity>) -> serde_json::Value {
    match identity {
        Some(RunningIdentity::Installed(record)) => serde_json::json!({
            "kind": "installed",
            "selector": record.selector().to_string(),
            "origin": record.origin.as_str(),
            "source": record.source_label(),
            "commit": record.commit,
            "payload_sha256": record.payload_sha256,
        }),
        Some(RunningIdentity::Source(source)) => serde_json::json!({
            "kind": "source",
            "selector": null,
            "origin": "external",
            "source": source.source.display().to_string(),
            "executable": source.executable.display().to_string(),
            "commit": source.commit,
            "payload_sha256": null,
        }),
        None => serde_json::Value::Null,
    }
}

pub(super) fn run_ls_cmd(ctx: &output::Context, env: &VvmEnv) -> Result<()> {
    let (state, active, running) = read_stage(ctx, "Reading installed versions", |task| {
        let store = env.store()?;
        let mut state = store.load_state()?;
        state
            .installs
            .sort_by(|a, b| a.id.cmp(&b.id).then(a.instance.cmp(&b.instance)));
        task.set_progress(
            state.installs.len() as u64,
            Some(state.installs.len() as u64),
            "instances",
        );
        let active = store.active()?;
        let running = running_identity(&store)?;
        Ok((state, active, running))
    })?;
    let installed_running = match running.as_ref() {
        Some(RunningIdentity::Installed(record)) => Some(record),
        _ => None,
    };

    if ctx.is_json() {
        let installs = state
            .installs
            .iter()
            .map(|record| {
                serde_json::json!({
                    "id": record.version_id().to_string(),
                    "selector": record.selector().to_string(),
                    "instance": record.instance,
                    "commit": record.commit,
                    "toolchain": record.toolchain,
                    "profile": record.profile.as_str(),
                    "origin": record.origin.as_str(),
                    "source": record.source_label(),
                    "source_path": record.source_path,
                    "payload_sha256": record.payload_sha256,
                    "installed_at": record.installed_at,
                    "active": active.as_ref().is_some_and(|item| same_record(item, record)),
                    "running": installed_running.is_some_and(|item| same_record(item, record)),
                })
            })
            .collect::<Vec<_>>();
        return ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "self:ls",
            "active_selector": active.as_ref().map(|record| record.selector().to_string()),
            "running": running_json(running.as_ref()),
            "count": installs.len(),
            "installs": installs,
        }));
    }

    if state.installs.is_empty() && running.is_none() {
        ctx.summary("no versions installed; vibe self install installs one");
        return Ok(());
    }
    ctx.summary(&format!("{} instance(s) installed", state.installs.len()));
    let rows = state
        .installs
        .iter()
        .map(|record| {
            listing::record_row(record, marks(record, active.as_ref(), installed_running))
        })
        .collect();
    let source = match running.as_ref() {
        Some(RunningIdentity::Source(source)) => Some(source),
        _ => None,
    };
    ctx.block(&listing::render(rows, source));
    Ok(())
}

pub(super) fn run_current_cmd(ctx: &output::Context, env: &VvmEnv) -> Result<()> {
    let (active, running) = read_stage(ctx, "Reading active and running versions", |_| {
        let store = env.store()?;
        Ok((store.active()?, running_identity(&store)?))
    })?;
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "self:current",
            "active_selector": active.as_ref().map(|record| record.selector().to_string()),
            "active": active.as_ref().map(|record| serde_json::json!({
                "selector": record.selector().to_string(),
                "origin": record.origin.as_str(),
                "source": record.source_label(),
                "commit": record.commit,
                "payload_sha256": record.payload_sha256,
            })),
            "running": running_json(running.as_ref()),
        }));
    }

    let mut rows = Vec::new();
    let mut source = None;
    match running.as_ref() {
        Some(RunningIdentity::Installed(record)) => {
            if let Some(active) = active
                .as_ref()
                .filter(|active| !same_record(active, record))
            {
                rows.push(listing::record_row(
                    active,
                    marks(active, Some(active), None),
                ));
            }
            rows.push(listing::record_row(
                record,
                marks(record, active.as_ref(), Some(record)),
            ));
        }
        Some(RunningIdentity::Source(running)) => {
            if let Some(active) = active.as_ref() {
                rows.push(listing::record_row(
                    active,
                    marks(active, Some(active), None),
                ));
            }
            source = Some(running);
        }
        None => {
            if let Some(active) = active.as_ref() {
                rows.push(listing::record_row(
                    active,
                    marks(active, Some(active), None),
                ));
            }
        }
    }
    if rows.is_empty() && source.is_none() {
        ctx.summary("no active or identified running version");
        return Ok(());
    }
    ctx.block(&listing::render(rows, source));
    Ok(())
}

pub(super) fn run_source_cmd(ctx: &output::Context, env: &VvmEnv) -> Result<()> {
    let (path, record) = read_stage(ctx, "Resolving current source", |task| {
        let store = env.store()?;
        let resolved = current_source(&store, env)?;
        task.detail(format!("source: {}", resolved.0.display()));
        Ok(resolved)
    })?;
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "self:source",
            "path": path.display().to_string(),
            "selector": record.as_ref().map(|record| record.selector().to_string()),
        }));
    }
    ctx.suspend_progress(|| println!("{}", path.display()));
    Ok(())
}

pub(super) fn run_which_cmd(ctx: &output::Context, env: &VvmEnv, args: VvmWhichArgs) -> Result<()> {
    let (path, selector) = read_stage(ctx, "Resolving installed component", |task| {
        task.detail(format!("component: {}", args.component));
        let store = env.store()?;
        let running = if args.active {
            None
        } else {
            running_identity(&store)?
        };
        let active = store.active()?;
        if args.active && active.is_none() {
            return Err(VvmError::NoActiveVersion.into());
        }
        which_resolution(
            &store,
            running.as_ref(),
            active.as_ref(),
            &args.component,
            env.cwd.as_deref(),
        )
    })?;
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "self:which",
            "component": args.component,
            "path": path.display().to_string(),
            "selector": selector,
        }));
    }
    ctx.suspend_progress(|| println!("{}", path.display()));
    Ok(())
}

#[cfg(test)]
mod tests;
