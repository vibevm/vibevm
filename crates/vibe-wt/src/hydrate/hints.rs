//! Best-effort, per-repository and destination-volume copy fallback guidance.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{DisplayPolicy, HydrateReport, LinkMode, RepoContext};
use crate::{WtEnv, display::safe_text, ops_inspect::storage_report};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

#[derive(Default, Deserialize, Serialize)]
struct Hints {
    #[serde(default)]
    copy_fallback: Vec<Key>,
}
#[derive(Deserialize, PartialEq, Serialize)]
struct Key {
    repo: String,
    volume: String,
}

fn first_hint(repo: &RepoContext, volume: u64) -> io::Result<bool> {
    let state = repo.git_common_dir.join("vwt");
    let key = Key {
        repo: repo
            .repo_root
            .canonicalize()?
            .to_string_lossy()
            .into_owned(),
        volume: format!("{volume:x}"),
    };
    fs::create_dir_all(&state)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(state.join("hints.toml"))?;
    // Never block a switch on a concurrent hint writer. Closing unlocks on every exit.
    if file.try_lock().is_err() {
        return Ok(false);
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let hints: Hints = toml::from_str(&text).map_err(io::Error::other)?;
    if hints.copy_fallback.contains(&key) {
        return Ok(false);
    }
    let record = toml::to_string(&Hints {
        copy_fallback: vec![key],
    })
    .map_err(io::Error::other)?;
    writeln!(file, "\n{record}")?;
    Ok(true)
}

pub(crate) fn report_fallback(
    repo: &RepoContext,
    dest: &Path,
    env: &WtEnv,
    report: &HydrateReport,
    policy: DisplayPolicy,
) {
    if matches!(policy, DisplayPolicy::Quiet | DisplayPolicy::Json) {
        return;
    }
    let mut copied = report.entries.iter().filter(|e| {
        e.mode == LinkMode::Auto && e.stats.copied_files > 0 && e.stats.reflinked_files == 0
    });
    let Some(entry) = copied.next() else {
        return;
    };
    let Ok(volume) = vibe_reflink::volume_id(dest) else {
        return;
    };
    if !first_hint(repo, volume.raw()).unwrap_or(false) {
        return;
    }
    let rest = copied.count();
    let path = safe_text(&entry.rel_path.to_string_lossy());
    let entries = if rest == 0 {
        path
    } else {
        format!("{path} and {rest} more")
    };
    let fs = vibe_reflink::filesystem_name(dest).unwrap_or_else(|_| "unknown filesystem".into());
    // Cross-volume copies can fall back even if both filesystems support CoW locally.
    let mut hint = format!(
        "Hint: copy-on-write (reflink) was unavailable for this hydration on {}; copied in full: {entries}.\nOn the same volume, VibeVM packages use read-only hardlinks automatically when reflinks are unavailable.\nFor CoW on mutable directories such as target/, use XFS (reflink=1), Btrfs, OpenZFS 2.2.7+ with block cloning enabled, APFS, or a Windows Dev Drive (ReFS).\n",
        safe_text(&fs)
    );
    if env.vibe_settings.as_ref().is_some_and(|s| s.exists())
        && storage_report(dest, env, false)
            .ok()
            .flatten()
            .is_some_and(|s| !s.same_volume)
    {
        hint.push_str("The VibeVM library is on another volume. Add a same-volume library in storage.toml (normally ~/.vibe/storage.toml), or use --link-mode symlink for immutable packages.\n");
    }
    // Broken stderr or unwritable state must never change hydration success.
    let _ = writeln!(
        io::stderr().lock(),
        "{hint}Run `vwt doctor` (or `vibe worktree doctor`) for details."
    );
}
