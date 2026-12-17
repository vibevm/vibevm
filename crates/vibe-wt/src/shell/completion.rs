//! Completion metadata only: no worktree walk, audited discovery, config writes or hooks.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::ShellKind;
use crate::{SlotState, WtCli, git::run_git};
use clap::CommandFactory;
use std::{
    collections::BTreeSet,
    io::Read,
    path::{Path, PathBuf},
};

/// Produce literal newline-delimited records for the matching wrapper (argv excludes argv[0]).
/// ```
/// use vibe_wt::shell::{complete,ShellKind};
/// assert_eq!(complete(None,ShellKind::Fish,0,&["shel".into()]).lines().collect::<Vec<_>>(),["shelf", "shell"]);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn complete(cwd: Option<&Path>, _shell: ShellKind, index: usize, argv: &[String]) -> String {
    if index > argv.len() {
        return String::new();
    }
    let prefix = argv.get(index).map_or("", String::as_str);
    let mut root = WtCli::command();
    root.build();
    let mut node = &root;
    let mut values = BTreeSet::<String>::new();
    let mut skip = false;
    for arg in &argv[..index] {
        if skip {
            skip = false;
            continue;
        }
        if let Some(child) = node.find_subcommand(arg) {
            node = child
        } else if node.get_arguments().any(|a| {
            a.get_action().takes_values()
                && (a.get_long().is_some_and(|s| format!("--{s}") == *arg)
                    || a.get_short().is_some_and(|s| format!("-{s}") == *arg))
        }) {
            skip = true
        }
    }
    for child in node.get_subcommands().filter(|c| !c.is_hide_set()) {
        values.insert(child.get_name().into());
    }
    for a in node.get_arguments().filter(|a| !a.is_hide_set()) {
        if let Some(s) = a.get_long() {
            values.insert(format!("--{s}"));
        }
        if let Some(s) = a.get_short() {
            values.insert(format!("-{s}"));
        }
    }
    if matches!(
        node.get_name(),
        "switch"
            | "merge"
            | "remove"
            | "diff"
            | "push"
            | "publish"
            | "rebase"
            | "squash"
            | "promote"
            | "advance"
            | "swap"
            | "sleep"
            | "wake"
            | "status"
            | "relocate"
    ) {
        values.extend(["^", "@", "-", "pr:", "mr:"].map(str::to_owned));
        if let Some(p) = cwd {
            repo_values(p, &mut values)
        }
    }
    values
        .into_iter()
        .filter(|s| s.starts_with(prefix) && !s.chars().any(char::is_control))
        .take(256)
        .fold(String::new(), |mut out, s| {
            out.push_str(&s);
            out.push('\n');
            out
        })
}
fn repo_values(p: &Path, v: &mut BTreeSet<String>) {
    let git = |args: &[&str]| {
        run_git(p, args, &[], None)
            .ok()
            .filter(|o| o.success)
            .map(|o| o.stdout)
    };
    if let Some(b) = git(&[
        "for-each-ref",
        "--count=4096",
        "--format=%(refname:lstrip=2)",
        "refs/heads/",
    ]) {
        v.extend(String::from_utf8_lossy(&b).lines().map(str::to_owned));
    }
    if let Some(b) = git(&["worktree", "list", "--porcelain", "-z"])
        .or_else(|| git(&["worktree", "list", "--porcelain"]))
    {
        let sep = if b.contains(&0) { b'\0' } else { b'\n' };
        for rec in b.split(|&x| x == sep) {
            let rec = rec.strip_suffix(b"\r").unwrap_or(rec);
            if let Some(path) = rec
                .strip_prefix(b"worktree ")
                .and_then(|b| std::str::from_utf8(b).ok())
            {
                v.insert(path.to_owned());
            }
        }
    }
    if let Some(b) = git(&[
        "rev-parse",
        "--absolute-git-dir",
        "--path-format=absolute",
        "--git-common-dir",
    ]) && let Some(dir) = String::from_utf8_lossy(&b).lines().last()
    {
        let mut text = String::new();
        if std::fs::File::open(PathBuf::from(dir).join("vwt/state.toml"))
            .and_then(|f| f.take(1024 * 1024).read_to_string(&mut text))
            .is_ok()
            && let Ok(s) = toml::from_str::<SlotState>(&text)
        {
            for slot in s.allocations {
                v.insert(slot.branch);
                v.insert(slot.path.to_string_lossy().into_owned());
            }
        }
    }
}
