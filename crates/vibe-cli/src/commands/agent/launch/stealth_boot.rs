//! Launch-time stealth/out-of-tree boot delivery and read-access flags when
//! `source_root != target_dir` and the Vibe project has not opted into `SYSTEM.md`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use vibe_core::manifest::{AgyCarrierMode, HarnessDelivery};
use vibe_workspace::{
    system_prompt::{
        HarnessKind, LaunchFlags, LaunchInputs,
        agy::{self, AgyCarrierPlan},
        launch_flags,
    },
    user_project::stealth::render_stealth_redirect,
};

use super::super::paths::agent_path;

const STEALTH_LANE_FILE: &str = "STEALTH-BOOT.md";
const LOCAL_GITIGNORE: &str = "# Private VibeVM local launch artifacts — never commit.\n*\n";

/// Additional harness CLI flags granting read access to an out-of-tree
/// `source_root` without altering `VIBE_VIBEDEPS_STORE_ROOT`.
pub(super) fn access_flags(
    source_root: &Path,
    target_dir: &Path,
    kind: HarnessKind,
    disabled: bool,
) -> Result<Vec<String>> {
    if disabled || source_root == target_dir {
        return Ok(Vec::new());
    }
    let dir = agent_path(source_root.to_path_buf());
    let dir_str = dir
        .to_str()
        .context("out-of-tree Vibe project path must be UTF-8")?
        .to_owned();
    let flag = match kind {
        HarnessKind::Claude | HarnessKind::Codex | HarnessKind::Agy => Some("--add-dir"),
        HarnessKind::Qwen => Some("--include-directories"),
        _ => None,
    };
    Ok(flag.map_or_else(Vec::new, |f| vec![f.to_owned(), dir_str]))
}

/// Write `<source_root>/vibevm/vibespecs/boot/local/STEALTH-BOOT.md` (with
/// `boot/local/.gitignore` ignoring `*`) and return its path and bytes.
pub(super) fn write_lane(source_root: &Path) -> Result<(PathBuf, String)> {
    let local_dir = source_root
        .join(vibe_core::layout::current_boot_dir())
        .join("local");
    std::fs::create_dir_all(&local_dir)?;
    let ignore = local_dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, LOCAL_GITIGNORE)?;
    }
    let lane_path = local_dir.join(STEALTH_LANE_FILE);
    let body = render_stealth_redirect(source_root, None);
    if std::fs::read(&lane_path).ok().as_deref() != Some(body.as_bytes()) {
        std::fs::write(&lane_path, body.as_bytes())?;
    }
    Ok((lane_path, body))
}

/// Compose launch flags for delivering `STEALTH-BOOT.md` through the harness's
/// native system-prompt slot when `source_root != target_dir` and `!opted_in`.
pub(super) fn compose_flags(
    kind: HarnessKind,
    node_id: &str,
    lane_path: &Path,
    lane_bytes: &str,
    carrier: AgyCarrierMode,
    settings_root: &Path,
) -> Result<(LaunchFlags, Option<(AgyCarrierPlan, String)>)> {
    let agy_plan = (kind == HarnessKind::Agy)
        .then(|| {
            agy::plan_agy_carrier(
                &agent_path(settings_root.to_path_buf()),
                carrier,
                &agent_path(std::env::current_exe()?),
                &agent_path(lane_path.to_path_buf()),
                Some(lane_bytes),
            )
        })
        .transpose()?;
    let flags = launch_flags(
        kind,
        HarnessDelivery::Launch,
        &LaunchInputs {
            node_id,
            lane: lane_path,
            lane_bytes,
            codex_limit: 0,
            supplied: None,
            qwen: None,
            agy: agy_plan.as_ref(),
        },
    );
    let agy_out = agy_plan.map(|plan| (plan, lane_bytes.to_owned()));
    Ok((flags, agy_out))
}
