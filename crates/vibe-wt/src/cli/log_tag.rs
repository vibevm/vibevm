#![deny(unsafe_code)]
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
/// Fit a human log row to terminal cells without splitting ref names.
/// ```
/// let _ = vibe_wt::cli::format_log_line;
/// ```
pub fn format_log_line(row: &LogCommitRow, labels: &[String], max_width: usize) -> String {
    let width = |s: &str| ratatui_core::text::Span::raw(s).width();
    let date = chrono::DateTime::from_timestamp(row.author_timestamp, 0)
        .map(|d| d.date_naive().to_string())
        .unwrap_or_default();
    let prefix = safe_text(&format!("{}  {date}  ", row.short_oid));
    let author = safe_text(&row.author_name);
    let subject = safe_text(&row.subject);
    let base = format!("{prefix}{author}  {subject}");
    let mut suffix = String::new();
    if !labels.is_empty() {
        suffix = format!(" (+{})", labels.len());
        let mut names = String::new();
        let base_width = width(&base);
        for (i, label) in labels.iter().enumerate() {
            if i > 0 {
                names.push_str(", ");
            }
            names.push_str(&safe_text(label));
            let left = labels.len() - i - 1;
            let extra = if left == 0 {
                String::new()
            } else {
                format!(", +{left}")
            };
            let cost = 3 + width(&names) + extra.len();
            if base_width + cost > max_width {
                break;
            }
            suffix = format!(" ({names}{extra})");
        }
    }
    if width(&suffix) > max_width {
        return suffix.trim_start().chars().take(max_width).collect();
    }
    let budget = max_width - width(&suffix);
    if width(&base) <= budget {
        return base + &suffix;
    }
    let clip = |text: &str, n: usize| {
        let mut out = String::new();
        for ch in text.chars() {
            out.push(ch);
            if width(&out) > n {
                out.pop();
                break;
            }
        }
        out
    };
    let room = budget.saturating_sub(width(&prefix) + 2 + width(&subject).min(8));
    let compact = format!("{prefix}{}  {subject}", clip(&author, room));
    clip(&compact, budget) + &suffix
}
#[specmark::spec(
    deviates = "spec://org.vibevm.ai-native/rust-ai-native-lang/guide#bans-and-escape-hatches",
    reason = "The log CLI reads COLUMNS once for terminal layout only; the formatter receives an explicit width and Git and JSON results are unaffected."
)]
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
    let width = std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|w| *w >= 40)
        .unwrap_or(120);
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
                let mut rows = vec![];
                let mut printer = crate::display::human(policy);
                for row in batch {
                    let mut labels = vec![];
                    if let Some(decs) = refs.by_oid.get(&row.oid) {
                        use crate::git_client::LogRefKind::{Head, LocalBranch};
                        labels = decs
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
                    }
                    if printer.is_some() {
                        rows.push(vec![
                            format!("{:.7}", row.oid),
                            chrono::DateTime::from_timestamp(row.author_timestamp, 0)
                                .map(|d| d.date_naive().to_string())
                                .unwrap_or_default(),
                            row.author_name,
                            row.subject,
                            labels.join(", "),
                        ]);
                    } else {
                        println!("{}", format_log_line(&row, &labels, width));
                    }
                }
                if let Some(h) = &mut printer {
                    h.table(&["HASH", "DATE", "AUTHOR", "SUBJECT", "REFS"], &rows)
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
