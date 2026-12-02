specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

mod diff;
mod rebase;
pub(crate) mod record;
mod remove;
mod show;
mod source;

use crate::output;
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use record::{DeriveFileRow, DeriveRecord, DeriveRecords, portable_relative, valid_name};
use specmark::spec;
use std::{io::ErrorKind, path::PathBuf};

#[derive(Debug, Subcommand)]
pub enum DeriveCommand {
    /// Drop a copy's record and delete the files you did not edit.
    Remove {
        name: String,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Take upstream changes into the files you did not edit. Without --accept, only shows the plan.
    Rebase {
        name: String,
        #[arg(long)]
        accept: bool,
        #[arg(long, requires = "accept")]
        keep_local: bool,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Compare a copy with the installed version of its package, file by file.
    Diff {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// List the tracked local copies and how many of their files changed.
    List {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Show each file of one copy: unchanged, modified, deleted or added.
    Show {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct DeriveArgs {
    #[command(subcommand)]
    pub command: Option<DeriveCommand>,
    /// `<group>/<name>:<path-in-package>`
    pub source: Option<String>,
    /// Project-relative directory for the copy (default: derived/<name>).
    #[arg(long)]
    pub to: Option<String>,
    /// Name used to track this copy.
    #[arg(long)]
    pub name: Option<String>,
    /// Project root.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

fn copy_name(
    records: &DeriveRecords,
    requested: Option<String>,
    package: &str,
    path: &str,
) -> Result<String> {
    let used = |name: &str| records.copies.iter().any(|copy| copy.name == name);
    if let Some(n) = requested {
        if !valid_name(&n) {
            bail!("`{n}` is not a valid copy name: use letters, digits, `-` and `_`");
        }
        if used(&n) {
            bail!("a derived copy named `{n}` already exists");
        }
        return Ok(n);
    }
    let base: String = format!(
        "{}-{}",
        package.rsplit('/').next().unwrap_or(package),
        path.rsplit('/').next().unwrap_or(path)
    )
    .chars()
    .map(|c| {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            c
        } else {
            '-'
        }
    })
    .collect();
    let mut name = base.clone();
    for suffix in 2u64.. {
        if !used(&name) {
            break;
        }
        name = format!("{base}-{suffix}");
    }
    Ok(name)
}

#[spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface")]
pub fn run(ctx: &output::Context, args: DeriveArgs) -> Result<()> {
    match args.command {
        Some(DeriveCommand::Remove { name, force, path }) => {
            return remove::run_remove(ctx, &super::resolve_project_root(&path)?, &name, force);
        }
        Some(DeriveCommand::List { path }) => {
            return show::list(ctx, &super::resolve_project_root(&path)?);
        }
        Some(DeriveCommand::Rebase {
            name,
            accept,
            keep_local,
            path,
        }) => {
            return rebase::run_rebase(
                ctx,
                &super::resolve_project_root(&path)?,
                &name,
                accept,
                keep_local,
            );
        }
        Some(DeriveCommand::Diff { name, path }) => {
            return diff::run_diff(ctx, &super::resolve_project_root(&path)?, &name);
        }
        Some(DeriveCommand::Show { name, path }) => {
            return show::show(ctx, &super::resolve_project_root(&path)?, &name);
        }
        None => {}
    }
    let source = args.source.context("`vibe derive` needs `<group>/<name>:<path-in-package>` or a subcommand; see `vibe derive --help`")?;
    let root = super::resolve_project_root(&args.path)?;
    let (package, path) = source
        .split_once(':')
        .filter(|(p, s)| !p.is_empty() && !s.is_empty())
        .with_context(|| format!("`{source}` is not `<group>/<name>:<path-in-package>`"))?;
    let path = path.trim_end_matches('/');
    portable_relative(path).map_err(anyhow::Error::msg)?;
    let installed = source::installed(&root, package)?;
    let version = installed.version.to_string();
    let members = source::members(&installed.record, path);
    if members.is_empty() {
        bail!("`{path}` names no file in {package}@{version}");
    }
    let mut records = DeriveRecords::read(&root)?;
    let name = copy_name(&records, args.name, package, path)?;
    let to = args.to.map_or_else(
        || format!("derived/{name}"),
        |s| s.trim_end_matches('/').to_owned(),
    );
    records.copies.push(DeriveRecord {
        name: name.clone(),
        package: package.into(),
        version: version.clone(),
        path: path.into(),
        to: to.clone(),
        files: members
            .iter()
            .map(|m| DeriveFileRow {
                path: m.rel.clone(),
                sha256: m.sha256.clone(),
            })
            .collect(),
    });
    records.validate().map_err(anyhow::Error::msg)?;
    match std::fs::symlink_metadata(root.join(&to)) {
        Ok(_) => bail!("`{to}` already exists; choose another --to"),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let project = vibe_safefs::Project::open(&root)?;
    let mut components: Vec<_> = to.split('/').collect();
    let leaf = components
        .pop()
        .context("missing destination directory name")?;
    let parent = project.dir(&components, true)?;
    let dir = parent
        .create_child_exclusive(leaf)
        .map_err(|e| anyhow::anyhow!("cannot create `{to}`: {e:?}"))?;
    for member in &members {
        let bytes = source::read_member(&installed.slot, member)?;
        let mut components = member.rel.split('/');
        let file_name = components.next_back().context("missing file name")?;
        let mut parent = &dir;
        let mut child;
        for component in components {
            child = parent.ensure_child(component)?;
            parent = &child;
        }
        project
            .publish_new_in(parent, file_name, &bytes)
            .map_err(vibe_safefs::PublishError::into_report)?;
    }
    records.write(&root)?;
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"ok": true, "command": "derive", "name": name, "package": package, "version": version, "path": path, "to": to, "files": members.iter().map(|m| &m.rel).collect::<Vec<_>>()}));
    }
    ctx.summary(&format!(
        "derived {package}@{version}:{path} to {to} as `{name}` ({} files)",
        members.len()
    ));
    Ok(())
}
