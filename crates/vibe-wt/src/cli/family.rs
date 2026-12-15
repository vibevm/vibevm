//! Command grammar and projections for family queries.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use crate::{
    RepoContext, WtError, WtResult,
    family::{render::*, *},
};
use clap::{Args, Subcommand, ValueEnum};
use std::{io::IsTerminal, path::Path};

#[derive(Clone, Debug, Args)]
#[command(about = "Inspect or edit worktree family relationships", long_about = None)]
/// Family tree, relation query, or reparent operation.
///
/// ~~~rust
/// fn inspect(_: &vibe_wt::cli::FamilyArgs) {}
/// ~~~
#[specmark::spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY")]
pub struct FamilyArgs {
    #[command(subcommand)]
    command: Option<Family>,
    #[command(flatten)]
    listing: Listing,
}
impl FamilyArgs {
    pub(crate) fn is_mutation(&self) -> bool {
        matches!(self.command, Some(Family::Reparent { .. } | Family::Sync))
    }
}
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum Format {
    Human,
    Pairs,
    Tsv,
    Json,
}
#[derive(Clone, Debug, Args)]
#[command(long_about = None)]
struct Listing {
    /// Start at this worktree.
    #[arg(long)]
    root: Option<String>,
    /// Omit the tree drawing.
    #[arg(long)]
    flat: bool,
    /// Select the listing format.
    #[arg(long, value_enum)]
    format: Option<Format>,
}
#[derive(Clone, Debug, Args)]
#[command(long_about = None)]
struct Query {
    /// Worktree selector (default: current).
    selector: Option<String>,
    /// Emit worktree IDs (default).
    #[arg(long, conflicts_with_all = ["branch","path"])]
    id: bool,
    /// Emit encoded branch names.
    #[arg(long, conflicts_with = "path")]
    branch: bool,
    /// Emit encoded paths.
    #[arg(long)]
    path: bool,
}
#[derive(Debug, Clone, Subcommand)]
#[command(long_about = None)]
enum Family {
    /// Synchronize family records with Git.
    Sync,
    /// Show the family tree.
    Tree(Listing),
    /// Show the immediate parent.
    Parent(Query),
    /// Show children in numeric order.
    Children {
        #[command(flatten)]
        query: Query,
        /// Include all descendants.
        #[arg(long)]
        recursive: bool,
    },
    /// Show other children of the same parent.
    Siblings(Query),
    /// Show the root ancestor.
    Root(Query),
    /// Show the path from the root through the selected node.
    Lineage(Query),
    /// Move the family edge without moving the checkout.
    Reparent {
        target: String,
        #[arg(long, alias = "to")]
        onto: String,
        #[arg(long, value_enum)]
        strategy: Option<crate::cli::CliSubtreeStrategy>,
    },
}
fn usage(msg: &str) -> WtError {
    WtError::InvalidInput {
        field: "family".into(),
        reason: msg.into(),
    }
}
fn conflict(msg: &str, global_json: bool) -> WtError {
    if global_json {
        eprintln!(
            "{}",
            serde_json::json!({"ok":false,"error":format!("vwt family: {msg}")})
        )
    } else {
        eprintln!("vwt family: {msg}");
    }
    WtError::CommandExit {
        command: "vwt family".into(),
        code: Some(2),
    }
}
fn json(row: &Row<'_>) -> WtResult<()> {
    println!(
        "{}",
        serde_json::to_string(row).map_err(|e| usage(&e.to_string()))?
    );
    Ok(())
}
pub(super) fn run(
    cwd: &Path,
    env: &crate::WtEnv,
    args: FamilyArgs,
    policy: crate::display::DisplayPolicy,
    plain: bool,
) -> WtResult<()> {
    use crate::display::DisplayPolicy;
    let global_json = policy == DisplayPolicy::Json;
    let quiet = policy == DisplayPolicy::Quiet;
    if matches!(args.command, Some(Family::Sync)) {
        return super::syncdb::run(cwd, policy);
    }
    let cmd = args.command.unwrap_or(Family::Tree(args.listing));
    if let Family::Tree(l) = &cmd
        && global_json
        && l.format.is_some_and(|f| f != Format::Json)
    {
        return Err(conflict(
            "--json conflicts with --format human, pairs or tsv",
            global_json,
        ));
    }
    if let Family::Reparent {
        target,
        onto,
        strategy: Some(strategy),
    } = &cmd
    {
        return super::subtree::run_move(
            cwd,
            env,
            crate::cli::MoveArgs {
                target: Some(target.clone()),
                to: Some(onto.clone()),
                continuing: false,
                abort: false,
                catch_up: false,
                by: crate::cli::CliSubtreeBy::Place,
                strategy: *strategy,
                only_root: false,
                include_dependents: false,
                dry_run: false,
            },
            policy,
        );
    }
    let repo = RepoContext::discover(cwd)?;
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = match ensure_initialized(&repo.git_common_dir).and_then(|_| reconcile(&store)) {
        Ok(doc) => doc,
        Err(e) if !matches!(cmd, Family::Reparent { .. }) && is_readonly_fs_error(&e) => {
            if !quiet {
                eprintln!("vwt: family store is read-only; showing live Git inventory");
            }
            overlay_live_inventory(&store)?
        }
        Err(e) => return Err(e),
    };
    let node = |s: &str| select(&doc, &repo, cwd, s);
    let q = match &cmd {
        Family::Sync => unreachable!(),
        Family::Tree(l) => {
            let root = l.root.as_deref().map(node).transpose()?;
            if quiet {
                return Ok(());
            }
            let format = l.format.unwrap_or(if global_json {
                Format::Json
            } else if l.flat {
                Format::Pairs
            } else {
                Format::Human
            });
            let plain = plain || !std::io::stdout().is_terminal();
            for (n, legs) in preorder(&doc, root) {
                let row = Row::new(&repo, &doc, n, legs.len());
                if format == Format::Json {
                    json(&row)?
                } else {
                    let p = if l.flat || format == Format::Tsv {
                        String::new()
                    } else {
                        prefix(&legs, plain)
                    };
                    let line = if format == Format::Human {
                        row.human(
                            doc.places
                                .get(&n.id)
                                .map(crate::family::PlaceRecord::display_coordinate)
                                .as_deref()
                                .or(n.branch.as_deref()),
                            n.git_id == "primary",
                        )
                    } else {
                        row.text(format == Format::Tsv)
                    };
                    println!("{p}{line}");
                }
            }
            return Ok(());
        }
        Family::Reparent { target, onto, .. } => {
            return reparent_node(&store, &node(target)?.id, &node(onto)?.id);
        }
        Family::Parent(q)
        | Family::Siblings(q)
        | Family::Root(q)
        | Family::Lineage(q)
        | Family::Children { query: q, .. } => q,
    };
    if global_json && (q.id || q.path || q.branch) {
        return Err(conflict(
            "--json conflicts with scalar projections",
            global_json,
        ));
    }
    let n = node(q.selector.as_deref().unwrap_or("@"))?;
    let result = match &cmd {
        Family::Parent(_) => n.parent_id.iter().map(|id| &doc.nodes[id]).collect(),
        Family::Siblings(_) => children(&doc, n.parent_id.as_deref())
            .into_iter()
            .filter(|s| s.id != n.id)
            .collect(),
        Family::Root(_) => vec![lineage(&doc, n)[0]],
        Family::Lineage(_) => lineage(&doc, n),
        Family::Children {
            recursive: true, ..
        } => preorder(&doc, Some(n))
            .into_iter()
            .skip(1)
            .map(|(n, _)| n)
            .collect(),
        Family::Children { .. } => children(&doc, Some(&n.id)),
        _ => unreachable!(),
    };
    if quiet {
        return Ok(());
    }
    for n in result {
        if global_json {
            json(&Row::new(&repo, &doc, n, lineage(&doc, n).len() - 1))?
        } else if q.path {
            println!("{}", encode(&n.path))
        } else if q.branch {
            if let Some(b) = &n.branch {
                println!("{}", encode(b))
            }
        } else {
            println!("{}", n.id)
        }
    }
    Ok(())
}
