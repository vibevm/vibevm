#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{Coverage, LocksPreviewSummary, model::Row};
use crate::display::safe_text;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) fn overview(r: &Row) -> String {
    let path = r.path.to_string_lossy();
    [
        ("Branch:", r.branch.as_str()),
        ("Path:", path.as_ref()),
        ("Slot:", &r.slot),
        ("Port offset:", &r.port),
        ("Link mode:", &r.link),
        ("Status:", &r.dirty),
        ("Integration:", &r.integration),
        ("Hook:", &r.hook),
        ("CI:", &r.ci),
        ("Cached disk:", &r.disk),
    ]
    .into_iter()
    .filter(|(label, value)| {
        !value.is_empty() && (*value != "unknown" || matches!(*label, "Branch:" | "Path:"))
    })
    .map(|(label, value)| format!("{label:<13}{}", safe_text(value)))
    .collect::<Vec<_>>()
    .join("\n")
}
pub(super) fn lock_text(s: LocksPreviewSummary) -> String {
    let mut lines = Vec::new();
    match s.coverage {
        Coverage::Complete if s.blockers.is_empty() && s.weak_markers.is_empty() => {
            lines.push("No active locks.".into())
        }
        Coverage::Complete => (),
        Coverage::Partial => lines.push("Partial lock check is not clearance.".into()),
        Coverage::Unavailable => {
            lines.push("Lock check unavailable; this is not clearance.".into())
        }
    }
    for (label, list) in [
        ("Blocker", s.blockers),
        ("Weak marker", s.weak_markers),
        ("Remediation", s.remediation),
    ] {
        lines.extend(list.iter().take(32).map(|v| {
            let mut chars = v.chars();
            let value = safe_text(&chars.by_ref().take(512).collect::<String>());
            let mark = if chars.next().is_some() { "..." } else { "" };
            format!("{label}: {value}{mark}")
        }));
    }
    lines.join("\n")
}
// Do not use Command::output: a generated patch can be gigabytes. Read one
// bounded prefix, discard stderr, and kill/reap as soon as the cap/deadline is reached.
pub(super) fn git(path: &Path, args: &[&str], cancel: &AtomicBool) -> Option<(Vec<u8>, bool)> {
    const CAP: usize = 24 * 1024;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut cmd = Command::new("git");
    for key in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(key);
    }
    let mut child = cmd
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "color.ui=false",
            "-c",
            "core.longpaths=true",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let pipe = child.stdout.take()?;
    let reached_cap = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let reached = &reached_cap;
        let reader = scope.spawn(move || {
            let mut data = Vec::new();
            pipe.take((CAP + 1) as u64).read_to_end(&mut data).ok()?;
            reached.store(data.len() > CAP, Ordering::Release);
            Some(data)
        });
        let start = Instant::now();
        let success = loop {
            if let Ok(Some(s)) = child.try_wait() {
                break s.success();
            }
            if reached_cap.load(Ordering::Acquire)
                || cancel.load(Ordering::Relaxed)
                || start.elapsed() > Duration::from_secs(3)
            {
                let _ = child.kill();
                break child.wait().is_ok_and(|s| s.success());
            }
            std::thread::sleep(Duration::from_millis(8));
        };
        let mut bytes = reader.join().ok()??;
        let truncated = bytes.len() > CAP;
        bytes.truncate(CAP);
        (success || truncated).then_some((bytes, truncated))
    })
}
fn excerpt(path: &Path, args: &[&str], cancel: &AtomicBool, lines: usize) -> String {
    let Some((bytes, truncated)) = git(path, args, cancel) else {
        return "unavailable".into();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out: Vec<_> = text.lines().take(lines).map(safe_text).collect();
    if truncated || text.lines().count() > lines {
        out.push("... (truncated)".into());
    }
    if out.is_empty() {
        return "(no changes)".into();
    }
    out.join("\n")
}
pub(super) fn selected(r: &Row, tab: usize, cancel: &AtomicBool) -> String {
    match tab {
        1 => format!(
            "{}\n{}",
            excerpt(
                &r.path,
                &[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--ignore-submodules=all",
                    "--stat=80,40,12",
                    "HEAD",
                    "--"
                ],
                cancel,
                14
            )
            .lines()
            .map(|line| line.strip_prefix(' ').unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n"),
            excerpt(
                &r.path,
                &[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--ignore-submodules=all",
                    "--unified=2",
                    "HEAD",
                    "--"
                ],
                cancel,
                80
            )
        ),
        2 if !r.base.is_empty() => excerpt(
            &r.path,
            &[
                "log",
                "--no-color",
                "--no-decorate",
                "--no-show-signature",
                "--graph",
                "--format=%h %s",
                "-32",
                &format!("{}..HEAD", r.base),
                "--",
            ],
            cancel,
            64,
        ),
        _ => "Base unavailable".into(),
    }
}
