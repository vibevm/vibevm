//! Exclusive, collision-safe recovery refs for SHA-1 and SHA-256 repositories.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
static SERIAL: AtomicU64 = AtomicU64::new(0);
pub(super) fn create(p: &Path, branch: &str, old: &str) -> WtResult<String> {
    let encoded = branch
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect::<String>();
    let name = format!(
        "refs/vwt/backup/{encoded}/{}-{}-{}",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%.9fZ"),
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    );
    git(p, &["update-ref", "--no-deref", &name, old, ""])?;
    Ok(name)
}
