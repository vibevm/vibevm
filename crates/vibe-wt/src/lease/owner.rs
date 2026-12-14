//! Same-user credentials. Only the caller holding the operation lock may grant access.
#![deny(unsafe_code)]
use super::{AgentLeaseRecord, WtEnv, WtResult, canonicalize_with_parents};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn trimmed(p: &str) -> Option<String> {
    fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
pub(super) fn current_hostname() -> String {
    trimmed("/etc/hostname").unwrap_or_else(|| "local".into())
}
pub(super) fn current_linux_boot_id() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        trimmed("/proc/sys/kernel/random/boot_id")
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
#[cfg(target_os = "linux")]
fn proc_pid_ns_id(pid_dir: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(format!("/proc/{pid_dir}/ns/pid")).ok()?;
    Some(format!("{}:{}", m.dev(), m.ino()))
}
pub(super) fn current_linux_pid_ns_id() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        proc_pid_ns_id("self")
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
pub(super) fn scope_id(common: &Path, canon_wt: &Path) -> String {
    let digest = Sha256::new()
        .chain_update(
            canonicalize_with_parents(common)
                .as_os_str()
                .as_encoded_bytes(),
        )
        .chain_update(b"\0")
        .chain_update(canon_wt.as_os_str().as_encoded_bytes())
        .finalize();
    format!("{digest:x}")[..16].to_owned()
}
pub(super) fn generate_owner_proof(
    common: &Path,
    canon_wt: &Path,
) -> WtResult<(String, String, String)> {
    let mut secret_bytes = [0u8; 16];
    getrandom::fill(&mut secret_bytes)
        .map_err(|e| super::invalid(format!("OS randomness unavailable: {e}")))?;
    let secret_hex = format!("{:032x}", u128::from_be_bytes(secret_bytes));
    let sid = scope_id(common, canon_wt);
    let proof = format!("{sid}:{secret_hex}");
    let sha = format!("{:x}", Sha256::digest(proof.as_bytes()));
    Ok((sid, proof, sha))
}
pub(super) fn current_proc_start_ticks() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        proc_stat_start_and_ppid(std::process::id()).map(|(ticks, _)| ticks)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
#[cfg(target_os = "linux")]
fn proc_stat_start_and_ppid(pid: u32) -> Option<(u64, u32)> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = text.rsplit_once(") ")?.1.split_whitespace();
    let ppid = fields.nth(1)?.parse().ok()?;
    Some((fields.nth(17)?.parse().ok()?, ppid))
}
pub(super) fn caller_owns_lease(
    common: &Path,
    canon_wt: &Path,
    record: &AgentLeaseRecord,
    env: &WtEnv,
) -> bool {
    let sid = scope_id(common, canon_wt);
    if canonicalize_with_parents(&record.worktree_path) != canon_wt
        || record.scope_id.as_deref() != Some(sid.as_str())
    {
        return false;
    }
    if let (Some(expected), Some(raw)) = (
        record.owner_proof_sha256.as_deref(),
        env.lease_owners.as_deref(),
    ) {
        for tok in raw
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .take(64)
        {
            if let Some((lhs, rhs)) = tok.split_once(':')
                && lhs == sid
                && rhs.len() == 32
                && rhs.bytes().all(|b| b.is_ascii_hexdigit())
            {
                let actual = format!("{:x}", Sha256::digest(tok.as_bytes()));
                if actual.len() == expected.len()
                    && actual
                        .bytes()
                        .zip(expected.bytes())
                        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                        == 0
                {
                    return true;
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let Some(expected_ticks) = record.ancestry_ticks else {
            return false;
        };
        let cur_boot = current_linux_boot_id();
        let cur_ns = current_linux_pid_ns_id();
        if record.pid <= 1
            || record.host != current_hostname()
            || record.boot_id.is_none()
            || record.boot_id != cur_boot
            || record.pid_ns_id.is_none()
            || record.pid_ns_id != cur_ns
            || proc_pid_ns_id(&record.pid.to_string()) != cur_ns
        {
            return false;
        }
        let Some((live_holder_ticks, _)) = proc_stat_start_and_ppid(record.pid) else {
            return false;
        };
        if live_holder_ticks != expected_ticks {
            return false;
        }
        let mut cur = std::process::id();
        let mut visited = [0u32; 64];
        let mut prev_child_ticks = None;
        for hop in 0..64 {
            let Some((cur_ticks, ppid)) = proc_stat_start_and_ppid(cur) else {
                return false;
            };
            if prev_child_ticks.is_some_and(|child_ticks| cur_ticks > child_ticks) {
                return false;
            }
            if cur == record.pid {
                return cur_ticks == expected_ticks;
            }
            if cur_ticks < expected_ticks
                || ppid <= 1
                || ppid == cur
                || visited[..hop].contains(&ppid)
            {
                return false;
            }
            prev_child_ticks = Some(cur_ticks);
            visited[hop] = cur;
            cur = ppid;
        }
    }
    false
}

use super::{ActiveAgentLease, WtError, acquire, invalid, leased_error, observe_readonly};
pub(super) fn publish(
    git_common_dir: &Path,
    worktree_path: &Path,
    branch: Option<&str>,
    requesting_agent: &str,
    session: bool,
) -> WtResult<ActiveAgentLease> {
    let remedy = format!("run `vibe agent {requesting_agent} +child` from that worktree instead");
    let (op, file, json_path, canon) =
        acquire(git_common_dir, worktree_path, &remedy, true, || {})?;
    let (sid, owner_proof, sha) = generate_owner_proof(git_common_dir, &canon)?;
    let r = AgentLeaseRecord {
        pid: std::process::id(),
        host: current_hostname(),
        scope_id: Some(sid),
        owner_proof_sha256: Some(sha),
        ancestry_ticks: session.then(current_proc_start_ticks).flatten(),
        boot_id: session.then(current_linux_boot_id).flatten(),
        pid_ns_id: session.then(current_linux_pid_ns_id).flatten(),
        agent: requesting_agent.into(),
        worktree_path: canon.clone(),
        branch: branch.map(str::to_owned),
        acquired_at_epoch_secs: chrono::Utc::now().timestamp().max(0) as u64,
    };
    let mut tmp = tempfile::NamedTempFile::new_in(
        json_path
            .parent()
            .ok_or_else(|| invalid("missing lease directory"))?,
    )
    .map_err(|e| WtError::io(&json_path, e))?;
    serde_json::to_writer(&mut tmp, &r).map_err(invalid)?;
    tmp.persist(&json_path)
        .map_err(|e| WtError::io(&json_path, e.error))?;
    let _ = op.unlock();
    drop(op);
    Ok(ActiveAgentLease {
        owner_proof,
        _lock: Some(file),
        worktree_path: canon,
        json_path,
    })
}
pub(crate) fn ensure_unleased_or_owned_readonly(
    common: &Path,
    wt: &Path,
    env: &WtEnv,
    remedy: &str,
) -> WtResult<()> {
    preflight(common, wt, env, remedy, true)
}
pub(crate) fn ensure_not_foreign_leased_readonly(
    common: &Path,
    wt: &Path,
    env: &WtEnv,
    remedy: &str,
) -> WtResult<()> {
    preflight(common, wt, env, remedy, false)
}
fn preflight(common: &Path, wt: &Path, env: &WtEnv, remedy: &str, preview: bool) -> WtResult<()> {
    let canon = canonicalize_with_parents(wt);
    let obs = observe_readonly(common, &canon, || {})?;
    let owned = |r: &AgentLeaseRecord| caller_owns_lease(common, &canon, r, env);
    if obs.op_held || obs.legacy_unupgraded {
        if obs.record.as_ref().is_some_and(|r| !owned(r)) {
            return Err(leased_error(&canon, obs.record, "unknown", remedy));
        }
        if preview {
            return Err(leased_error(&canon, None, "vwt-mutation", remedy));
        }
    } else if obs.lease_held && !obs.record.as_ref().is_some_and(owned) {
        return Err(leased_error(&canon, obs.record, "vwt-mutation", remedy));
    }
    Ok(())
}

impl std::fmt::Debug for ActiveAgentLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveAgentLease")
            .field("json_path", &self.json_path)
            .field("owner_proof", &"[REDACTED]")
            .finish()
    }
}

use super::{
    Duration, Instant, MutationLeaseGuard, OWNER_SYNC_WAIT, TryLockError, lock_endpoint,
    op_lock_path, open,
};
pub(crate) fn inspect_worktree_lock_state_readonly(
    common: &Path,
    wt: &Path,
) -> WtResult<(bool, bool)> {
    let obs = observe_readonly(common, wt, || {})?;
    Ok((obs.busy(), obs.record.is_some()))
}
pub(crate) fn ensure_unleased_strict_readonly(
    common: &Path,
    wt: &Path,
    remedy: &str,
) -> WtResult<()> {
    let obs = observe_readonly(common, wt, || {})?;
    if obs.busy() {
        return Err(leased_error(
            &canonicalize_with_parents(wt),
            obs.record,
            "vwt-mutation",
            remedy,
        ));
    }
    Ok(())
}
pub(crate) fn reap_dead_lease_if_unlocked(common: &Path, wt: &Path) -> WtResult<bool> {
    match lock_endpoint(common, wt, "retry prune", false, None, || {}) {
        Ok(t) => Ok(t.3),
        Err(WtError::WorktreeLeased { .. }) => Ok(false),
        Err(e) => Err(e),
    }
}

pub(super) fn try_handoff_to_mutation_guard(
    lease: &mut ActiveAgentLease,
    common: &Path,
) -> WtResult<MutationLeaseGuard> {
    if lease._lock.is_none() {
        return Err(invalid("agent lease already handed off"));
    }
    let path = op_lock_path(common, &lease.worktree_path, true)?;
    let op_lock = open(&path, true)?;
    let deadline = Instant::now() + OWNER_SYNC_WAIT;
    loop {
        match op_lock.try_lock() {
            Ok(()) => break,
            Err(TryLockError::Error(e)) => return Err(WtError::io(&path, e)),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(TryLockError::WouldBlock) => {
                return Err(invalid("operation lock handoff timed out"));
            }
        }
    }
    Ok(MutationLeaseGuard {
        _op_lock: op_lock,
        _lock: lease._lock.take(),
        handed_off_json_path: Some(std::mem::take(&mut lease.json_path)),
    })
}
