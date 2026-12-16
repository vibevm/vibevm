specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::dispatch::print_json;
use crate::{
    WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::*,
};
use std::{path::Path, sync::atomic::AtomicBool};
/// History selection options.
/// ```
/// let _: Option<vibe_wt::cli::LogArgs> = None;
/// ```
#[derive(Debug, Clone, clap::Args)]
pub struct LogArgs {
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    #[arg(long = "branch")]
    pub branches: Vec<String>,
    #[arg(long)]
    pub family: bool,
    #[arg(long)]
    pub author: Option<String>,
    #[arg(long)]
    pub since: Option<String>,
    #[arg(long)]
    pub until: Option<String>,
    #[arg(long)]
    pub grep: Option<String>,
    #[arg(long = "path")]
    pub paths: Vec<String>,
}
/// Local tag commands.
/// ```
/// let _: Option<vibe_wt::cli::TagArgs> = None;
/// ```
#[derive(Debug, Clone, clap::Args)]
pub struct TagArgs {
    #[command(subcommand)]
    pub action: TagSubcommand,
}
/// Select a read-only list or a reversible tag change.
/// ```
/// let _ = vibe_wt::cli::TagSubcommand::List;
/// ```
#[derive(Debug, Clone, clap::Subcommand)]
pub enum TagSubcommand {
    List,
    Create {
        name: String,
        target: Option<String>,
        #[arg(short, long)]
        message: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    Delete {
        name: String,
        #[arg(long)]
        dry_run: bool,
    },
}
impl TagArgs {
    pub(super) fn is_preview(&self) -> bool {
        use TagSubcommand::*;
        match self.action {
            List => true,
            Create { dry_run, .. } | Delete { dry_run, .. } => dry_run,
        }
    }
}
pub(super) fn log(root: &Path, a: LogArgs, policy: DisplayPolicy) -> WtResult<()> {
    let f = LogFilter {
        branches: a.branches,
        only_my_family: a.family,
        author: a.author,
        since: a.since,
        until: a.until,
        grep: a.grep,
        paths: a.paths,
        max_count: Some(a.limit),
    };
    let refs = load_log_refs(root)?;
    let mut commits = vec![];
    stream_log_commits(
        root,
        &f,
        LogBatchConfig::default(),
        &AtomicBool::new(false),
        &mut |batch| {
            if policy == DisplayPolicy::Json {
                commits.extend(batch);
            } else if policy != DisplayPolicy::Quiet {
                for row in batch {
                    let date = chrono::DateTime::from_timestamp(row.author_timestamp, 0)
                        .map(|d| d.date_naive().to_string())
                        .unwrap_or_default();
                    let mut line = format!(
                        "{}  {}  {}  {}",
                        row.short_oid, date, row.author_name, row.subject
                    );
                    if let Some(decs) = refs.by_oid.get(&row.oid) {
                        use crate::git_client::LogRefKind::{Head, LocalBranch};
                        let labels: Vec<_> = decs
                            .iter()
                            .filter(|d| {
                                d.kind != Head
                                    || !decs.iter().any(|b| {
                                        b.kind == LocalBranch
                                            && (refs.head_branch.as_ref() == Some(&b.short_name)
                                                || (d.place_badge.is_some()
                                                    && d.place_badge == b.place_badge))
                                    })
                            })
                            .map(|d| match &d.place_badge {
                                Some(b) => format!("{} {b}", d.short_name),
                                None => d.short_name.clone(),
                            })
                            .collect();
                        if !labels.is_empty() {
                            line.push_str(&format!(" ({})", labels.join(", ")));
                        }
                    }
                    println!("{}", safe_text(&line));
                }
            }
            true
        },
    )?;
    if policy == DisplayPolicy::Json {
        print_json(&serde_json::json!({"commits":commits,"refs":refs}))?;
    }
    Ok(())
}
pub(super) fn tag(root: &Path, a: TagArgs, policy: DisplayPolicy) -> WtResult<()> {
    use TagSubcommand::*;
    let (r, create) = match a.action {
        List => {
            let tags = list_tags(root)?;
            if policy == DisplayPolicy::Json {
                return print_json(&tags);
            }
            if policy != DisplayPolicy::Quiet {
                for t in tags {
                    println!(
                        "{}",
                        safe_text(&format!(
                            "{}  {:.7}  {}  {}",
                            t.name,
                            t.target_oid,
                            if t.annotated {
                                "annotated"
                            } else {
                                "lightweight"
                            },
                            t.message.unwrap_or_default()
                        ))
                    );
                }
            }
            return Ok(());
        }
        Create {
            name,
            target,
            message,
            dry_run,
        } => (
            create_tag(
                root,
                &TagCreateOptions {
                    name,
                    target,
                    message,
                    dry_run,
                },
            )?,
            true,
        ),
        Delete { name, dry_run } => (delete_tag(root, &name, dry_run)?, false),
    };
    if policy == DisplayPolicy::Json {
        return print_json(&r);
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    let name = safe_text(&r.name);
    let short = &r.target_oid[..7];
    match (create, r.dry_run) {
        (true, true) => println!(
            "Would create {}tag {name} at {short}",
            if r.annotated { "annotated " } else { "" }
        ),
        (true, false) => println!("Created tag {name} at {short}"),
        (false, true) => println!("Would delete tag {name} ({short})"),
        (false, false) => println!("Deleted tag {name} ({short})"),
    }
    if !r.dry_run {
        println!("Undo: vwt undo");
    }
    Ok(())
}
