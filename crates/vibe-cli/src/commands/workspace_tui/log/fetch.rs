#![deny(unsafe_code)]
use super::*;
use std::process::Command;
use vibe_wt::{WtResult, git::remote_exec::RemoteExecOptions, git_client as git};
// Count newly reachable commits, not changed refs. A missing count must
// never turn a successful fetch into an error or a fabricated zero.
fn git_output(root: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}
pub(super) fn run(root: &Path, exec: RemoteExecOptions) -> WtResult<RemoteReply> {
    let before = git_output(
        root,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/heads",
            "refs/remotes",
        ],
    );
    let report = git::fetch_remote(
        root,
        &git::FetchOptions {
            exec,
            ..Default::default()
        },
    )?;
    let remote = report.remote;
    let count = before.and_then(|before| {
        if before.len() > 64000 {
            return None;
        }
        let refs = format!("--remotes={remote}");
        let mut args = vec!["rev-list", "--count", &refs, "--not"];
        args.extend(before.lines());
        git_output(root, &args)?.parse::<usize>().ok()
    });
    let (en, ru) = match count {
        Some(n) => (
            format!(
                "Fetched {remote}: {n} new commit{}",
                if n == 1 { "" } else { "s" }
            ),
            format!(
                "Получено из {remote}: {}",
                history_ops::count(n, UiLang::Ru)
            ),
        ),
        None => (
            format!("Fetch complete · {remote}"),
            format!("Данные получены · {remote}"),
        ),
    };
    Ok(RemoteReply::Done(en, ru))
}
