//! Merge-base to working tree by default (untracked files excluded).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::{io::Read, process::Stdio};
const LIMIT: usize = 256 * 1024;
pub(super) fn run(
    p: &Path,
    t: Option<&str>,
    base: Option<&str>,
    stat: bool,
    files: bool,
    committed: bool,
    dry: bool,
) -> WtResult<Value> {
    if stat && files {
        return Err(error("choose either --stat or --files"));
    }
    let head = oid(p, "HEAD")?;
    let base = if let Some(r) = base {
        oid(p, r)?
    } else {
        let dest = oid(p, &target(p, t)?)?;
        git(p, &["merge-base", &dest, &head])?
    };
    let mut report = json!({"operation":"diff","base":base,"source":head,"committed":committed,"dry_run":dry,"backup":null});
    if dry {
        return Ok(report);
    }
    let mut cmd = command(p);
    cmd.args([
        "-c",
        "core.fsmonitor=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
    ]);
    if stat {
        cmd.arg("--stat");
    }
    if files {
        cmd.arg("--name-only");
    }
    cmd.arg(&base);
    if committed {
        cmd.arg(&head);
    }
    let mut child = cmd
        .arg("--")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| WtError::io(p, e))?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or_else(|| error("no diff stream"))?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data);
    if data.len() > LIMIT || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| WtError::io(p, e))?;
    read.map_err(|e| WtError::io(p, e))?;
    let truncated = data.len() > LIMIT;
    if !truncated && !status.success() {
        return Err(error("git diff failed"));
    }
    data.truncate(LIMIT);
    report["truncated"] = json!(truncated);
    report["diff"] = json!(String::from_utf8_lossy(&data));
    Ok(report)
}
