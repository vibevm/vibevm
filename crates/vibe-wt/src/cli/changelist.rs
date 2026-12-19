#![deny(unsafe_code)]
//! Named changelist CLI with read-only live inspection.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{
    RepoContext, WtEnv, WtError, WtResult,
    display::{DisplayPolicy, count_noun, safe_text},
    family::FamilyStore,
    git_client::{
        ChangeKind, ChangeTree, Changelist, ChangelistStore, DEFAULT_CHANGELIST_ID,
        PlaceChangelists,
    },
    resolve_worktree_selector,
};
use clap::{Args, Subcommand};
use serde_json::json;
use std::{collections::BTreeSet, path::Path};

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
    Activate { target: String },
    /// Move dirty tracked paths, relative to the selected checkout root.
    Move {
        target: String,
        #[arg(required = true)]
        paths: Vec<String>,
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
    if matches!(args.action, ChangelistSubcommand::List) {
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
    let found = view.lists.iter().find(|l| l.id == target).or_else(|| {
        view.lists.iter().find(|l| {
            l.name.to_lowercase() == target.to_lowercase()
                || (l.id == DEFAULT_CHANGELIST_ID && target.eq_ignore_ascii_case("Changes"))
        })
    });
    found
        .map(|l| l.id.clone())
        .ok_or_else(|| invalid(format!("unknown changelist: {target}")))
}
fn reconcile(view: &mut PlaceChangelists, dirty: &[String]) {
    let live: BTreeSet<_> = dirty.iter().cloned().collect();
    let mut assigned = BTreeSet::new();
    for list in &mut view.lists {
        list.paths
            .retain(|p| live.contains(p) && assigned.insert(p.clone()));
    }
    if let Some(active) = view.lists.iter_mut().find(|l| l.id == view.active_id) {
        active.paths.extend(live.difference(&assigned).cloned());
    }
    for list in &mut view.lists {
        list.paths.sort();
    }
}
fn normalize(paths: Vec<String>, dirty: &[String]) -> WtResult<Vec<String>> {
    paths
        .into_iter()
        .map(|p| {
            if p.contains(['\\', '\0'])
                || Path::new(&p).is_absolute()
                || p.split('/')
                    .any(|s| s == ".." || s.eq_ignore_ascii_case(".git"))
            {
                return Err(invalid("expected a safe relative tracked path"));
            }
            let p = p
                .split('/')
                .filter(|s| !s.is_empty() && *s != ".")
                .collect::<Vec<_>>()
                .join("/");
            if !dirty.contains(&p) {
                return Err(invalid(format!("not a dirty tracked path: {p}")));
            }
            Ok(p)
        })
        .collect()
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
    let family = FamilyStore::new(&repo.git_common_dir).read()?;
    let place_id = match family.places.values().find(|p| Path::new(&p.path) == root) {
        Some(place) => place.id.clone(),
        None => {
            let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &root)?;
            if admin == repo.git_common_dir {
                "wt0".into()
            } else {
                admin
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| invalid("missing linked checkout identity"))?
                    .to_owned()
            }
        }
    };
    let branch = crate::git::audit::without_preview_writes(|| {
        let out = repo.git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        Ok(if out.success {
            out.stdout_trimmed()
        } else {
            "HEAD".into()
        })
    })?;
    let dirty: Vec<_> = ChangeTree::inspect(&repo, &root)?
        .entries
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                ChangeKind::Staged
                    | ChangeKind::Modified
                    | ChangeKind::Added
                    | ChangeKind::Deleted
                    | ChangeKind::Renamed
            )
        })
        .map(|e| e.rel_path)
        .collect();
    let store = ChangelistStore::new(&repo.git_common_dir);
    let mut view = store.read_place(&place_id)?;
    reconcile(&mut view, &dirty);
    let (action, affected) = match args.action {
        ChangelistSubcommand::List => (None, None),
        ChangelistSubcommand::Create { name, activate } => {
            store.reconcile_place(&place_id, &dirty)?;
            let created = store.create(&place_id, &name)?;
            if activate {
                store.set_active(&place_id, &created.id)?;
            }
            (Some("create"), Some(created))
        }
        ChangelistSubcommand::Rename { target, new_name } => {
            let id = resolve(&view, &target)?;
            store.rename(&place_id, &id, &new_name)?;
            let list = store
                .read_place(&place_id)?
                .lists
                .into_iter()
                .find(|l| l.id == id);
            (Some("rename"), list)
        }
        ChangelistSubcommand::Delete { target } => {
            let id = resolve(&view, &target)?;
            if id == DEFAULT_CHANGELIST_ID {
                return Err(invalid("cannot delete default"));
            }
            store.reconcile_place(&place_id, &dirty)?;
            store.delete(&place_id, &id)?;
            (
                Some("delete"),
                view.lists.iter().find(|l| l.id == id).cloned(),
            )
        }
        ChangelistSubcommand::Activate { target } => {
            let id = resolve(&view, &target)?;
            store.reconcile_place(&place_id, &dirty)?;
            store.set_active(&place_id, &id)?;
            (
                Some("activate"),
                view.lists.iter().find(|l| l.id == id).cloned(),
            )
        }
        ChangelistSubcommand::Move { target, paths } => {
            let id = resolve(&view, &target)?;
            let paths = normalize(paths, &dirty)?;
            store.reconcile_place(&place_id, &dirty)?;
            store.move_paths(&place_id, &id, &paths)?;
            let list = store
                .read_place(&place_id)?
                .lists
                .into_iter()
                .find(|l| l.id == id);
            (Some("move"), list)
        }
    };
    if action.is_some() {
        view = store.read_place(&place_id)?;
        reconcile(&mut view, &dirty);
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        let row = |l: &Changelist| json!({"id": l.id, "name": name(l), "active": l.id == view.active_id, "paths": l.paths});
        let mut output = json!({"place_id": place_id, "branch": branch, "active_id": view.active_id, "lists": view.lists.iter().map(row).collect::<Vec<_>>()});
        if let Some(action) = action {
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
                        l.paths.len().to_string(),
                    ]
                })
                .collect::<Vec<_>>();
            h.table(&["CHANGELIST", "STATE", ">FILES"], &rows);
            for l in &view.lists {
                for path in &l.paths {
                    h.paragraph(&format!("{}: ", name(l)), path, 4)
                }
            }
            return Ok(());
        }
        println!("{place_id} : {}", safe_text(&branch));
        if let (Some(action), Some(list)) = (action, affected) {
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
                    " (active)"
                } else {
                    ""
                },
                count_noun(list.paths.len(), "file", "files")
            );
            for path in &list.paths {
                println!("  {}", safe_text(path));
            }
        }
    }
    Ok(())
}
