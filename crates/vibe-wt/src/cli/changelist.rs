#![deny(unsafe_code)]
//! Named changelist CLI with read-only live inspection.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{
    RepoContext, WtEnv, WtError, WtResult,
    display::{DisplayPolicy, count_noun, safe_text},
    git_client::*,
    resolve_worktree_selector,
};
use clap::{Args, Subcommand};
use serde_json::json;
use std::path::Path;

/// Organize changes for the current or selected checkout.
/// ```
/// use clap::Parser;
/// let cli = vibe_wt::cli::WtCli::try_parse_from(["vwt", "changelist", "list"]).unwrap();
/// assert!(matches!(cli.command, vibe_wt::cli::WtCommand::Changelist(_)));
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct ChangelistArgs {
    /// Worktree selector; defaults to the current checkout.
    #[arg(long)]
    pub place: Option<String>,
    #[arg(long, global = true)]
    pub dry_run: bool,
    #[command(subcommand)]
    pub action: ChangelistSubcommand,
}
/// Inspect or change named groups of tracked files.
/// ```
/// let action = vibe_wt::cli::ChangelistSubcommand::List;
/// assert!(matches!(action, vibe_wt::cli::ChangelistSubcommand::List));
/// ```
#[derive(Debug, Clone, Subcommand)]
#[command(long_about = None)]
pub enum ChangelistSubcommand {
    /// List groups and live tracked changes without writing metadata.
    List,
    /// Create a named group, optionally receiving newly dirty files.
    Create {
        name: String,
        #[arg(long)]
        activate: bool,
    },
    /// Rename a custom group by ID or name.
    Rename { target: String, new_name: String },
    /// Delete a custom group, returning its files to Changes.
    Delete { target: String },
    /// Choose the group receiving newly dirty files.
    #[command(name = "set-active", visible_alias = "activate")]
    Activate { target: String },
    /// Move dirty tracked paths, relative to the selected checkout root.
    Move {
        target: String,
        paths: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        hunks: Vec<String>,
    },
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "changelist".into(),
        reason: reason.into(),
    }
}
pub(crate) fn run(
    cwd: &Path,
    _env: &WtEnv,
    args: ChangelistArgs,
    policy: DisplayPolicy,
) -> WtResult<()> {
    if args.dry_run || matches!(args.action, ChangelistSubcommand::List) {
        crate::git::audit::without_preview_writes(|| execute(cwd, args, policy))
    } else {
        execute(cwd, args, policy)
    }
}
fn name(list: &Changelist) -> &str {
    if list.id == DEFAULT_CHANGELIST_ID {
        "Changes"
    } else {
        &list.name
    }
}
fn resolve(view: &PlaceChangelists, target: &str) -> WtResult<String> {
    resolve_list_checked(view, target)?
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("unknown changelist: {target}")))
}
fn normalize(paths: Vec<String>) -> WtResult<Vec<String>> {
    paths
        .into_iter()
        .map(|p| {
            if p.contains(['\\', '\0'])
                || Path::new(&p).is_absolute()
                || p.split('/')
                    .any(|s| s == ".." || s.eq_ignore_ascii_case(".git"))
            {
                return Err(invalid("expected a safe relative path"));
            }
            let p = p
                .split('/')
                .filter(|s| !s.is_empty() && *s != ".")
                .collect::<Vec<_>>()
                .join("/");
            Ok(p)
        })
        .collect()
}
fn path_label(
    list: &Changelist,
    path: &str,
    work: &std::collections::BTreeMap<String, Vec<HunkKey>>,
) -> String {
    let n = list
        .hunks
        .iter()
        .filter(|k| k.path == path.as_bytes())
        .count();
    if n > 0 && work.get(path).is_some_and(|all| n < all.len()) {
        format!("{path} · partial, {}", count_noun(n, "hunk", "hunks"))
    } else {
        path.to_owned()
    }
}
fn execute(cwd: &Path, args: ChangelistArgs, policy: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let root = match args.place.as_deref() {
        Some(sel) => resolve_worktree_selector(&repo, cwd, Some(sel))?.path,
        None => repo
            .worktree_root
            .clone()
            .ok_or_else(|| invalid("a working tree is required"))?,
    };
    let branch = crate::git::audit::without_preview_writes(|| {
        let out = repo.git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        Ok(if out.success {
            out.stdout_trimmed()
        } else {
            "HEAD".into()
        })
    })?;
    let tree = ChangeTree::inspect(&repo, &root)?;
    let (live, before) = inspect_lists(&repo, &root, &tree)?;
    let place_id = live.id.clone();
    let mut view = live.view;
    let (action, affected) = match args.action {
        ChangelistSubcommand::List => (None, None),
        ChangelistSubcommand::Create { name, activate } => {
            let created = view.create(&name)?;
            if activate {
                view.active_id = created.id.clone();
            }
            (Some("create"), Some(created))
        }
        ChangelistSubcommand::Rename { target, new_name } => {
            let id = resolve(&view, &target)?;
            view.rename(&id, &new_name)?;
            let list = view.lists.iter().find(|l| l.id == id).cloned();
            (Some("rename"), list)
        }
        ChangelistSubcommand::Delete { target } => {
            let id = resolve(&view, &target)?;
            let list = view.lists.iter().find(|l| l.id == id).cloned();
            view.delete(&id)?;
            (Some("delete"), list)
        }
        ChangelistSubcommand::Activate { target } => {
            let id = resolve(&view, &target)?;
            view.active_id = id.clone();
            (
                Some("activate"),
                view.lists.iter().find(|l| l.id == id).cloned(),
            )
        }
        ChangelistSubcommand::Move {
            target,
            paths,
            hunks,
        } => {
            let paths = normalize(paths)?;
            let mut keys = vec![];
            for spec in hunks {
                let (path, h) = super::commit_rollback::parse(&spec)?;
                if h.lines.is_some() {
                    return Err(invalid("move requires whole hunks"));
                }
                let key = live
                    .work
                    .get(path)
                    .and_then(|v| v.get(h.hunk_index))
                    .ok_or_else(|| invalid("unknown HEAD-to-worktree hunk"))?;
                keys.push(key.clone());
            }
            let (id, _) = view.move_selection(&tree, &target, None, &paths, &keys)?;
            let list = view.lists.iter().find(|l| l.id == id).cloned();
            (Some("move"), list)
        }
    };
    if action.is_some() && !args.dry_run {
        view = live
            .store
            .publish_projection(&place_id, &root, &before, view)?;
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        let row = |l: &Changelist| json!({"id": l.id, "name": name(l), "active": l.id == view.active_id, "paths": l.owned_paths(),"hunks":l.hunks});
        let mut output = json!({"generation":view.revision,"notices":view.notices,"place_id": place_id, "branch": branch, "active_id": view.active_id, "lists": view.lists.iter().map(row).collect::<Vec<_>>()});
        if let Some(action) = action {
            output["dry_run"] = json!(args.dry_run);
            output["action"] = json!(action);
            output["affected_list"] = affected.as_ref().map(row).unwrap_or_default();
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&output).map_err(|e| invalid(e.to_string()))?
        );
    } else {
        if action.is_none()
            && let Some(mut h) = crate::display::human(policy)
        {
            h.paragraph("", &format!("{place_id}: {branch}"), 2);
            h.section();
            let rows = view
                .lists
                .iter()
                .map(|l| {
                    vec![
                        name(l).to_owned(),
                        if l.id == view.active_id {
                            "active".into()
                        } else {
                            String::new()
                        },
                        l.owned_paths().len().to_string(),
                    ]
                })
                .collect::<Vec<_>>();
            h.table(&["CHANGELIST", "STATE", ">FILES"], &rows);
            for l in &view.lists {
                for path in &l.owned_paths() {
                    h.paragraph(
                        &format!("{}: ", name(l)),
                        &path_label(l, path, &live.work),
                        4,
                    )
                }
            }
            return Ok(());
        }
        println!("{place_id} : {}", safe_text(&branch));
        if let (Some(action), Some(list)) = (action, affected) {
            if args.dry_run {
                print!("Dry run: ");
            }
            let verb = match action {
                "create" => "Created",
                "rename" => "Renamed",
                "delete" => "Deleted",
                "activate" => "Activated",
                _ => "Moved files to",
            };
            println!("{verb} changelist {}", safe_text(name(&list)));
        }
        for list in &view.lists {
            println!(
                "{}{} ({})",
                safe_text(name(list)),
                if list.id == view.active_id {
                    " · active"
                } else {
                    ""
                },
                count_noun(list.owned_paths().len(), "file", "files")
            );
            for path in &list.owned_paths() {
                println!("  {}", safe_text(&path_label(list, path, &live.work)));
            }
        }
    }
    Ok(())
}
