//! Bounded filesystem-only projections. Never construct an account/session client.
use super::{Account, Daemon};
use anyhow::{Result, bail};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};
use vibe_registry::spot::{
    accounts::{AccountProfile, AccountProtection, SpotStorageLayout},
    daemon::ConfirmMode,
};

pub(super) const MAX_CONFIG: u64 = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 8192;

pub(super) fn regular(path: &Path) -> bool {
    path.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| !vibe_reflink::is_symlink_or_junction(&m)))
        && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// The take limit also covers growth after the metadata check; no FIFO opens.
pub(super) fn read_bounded(path: &Path, limit: u64) -> Result<Option<Vec<u8>>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    if !regular(path) {
        bail!("unsafe local metadata file");
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > limit {
        bail!("local metadata exceeds read limit");
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!("local metadata exceeds read limit");
    }
    Ok(Some(bytes))
}

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    default_account_id: Option<String>,
    #[serde(default)]
    accounts: Vec<AccountProfile>,
}

pub(super) fn accounts(layout: &SpotStorageLayout) -> Result<(Vec<Account>, u64)> {
    let mut budget = MAX_ENTRIES;
    let (total, sizes) = cache_sizes(&layout.cache_root(), &mut budget)?;
    let Some(bytes) = read_bounded(&layout.accounts_file(), MAX_CONFIG)? else {
        return Ok((Vec::new(), total));
    };
    let manifest: Manifest = toml::from_str(std::str::from_utf8(&bytes)?)
        .map_err(|_| anyhow::anyhow!("invalid local account metadata"))?;
    if manifest.schema != 1 {
        bail!("unsupported local account metadata");
    }
    let accounts = manifest
        .accounts
        .into_iter()
        .map(|p| {
            let session = layout.session_path(&p.account_id)?;
            Ok(Account {
                session_present: regular(&session),
                cache_bytes: sizes.get(&p.account_id).copied().unwrap_or(0),
                is_default: manifest.default_account_id.as_deref() == Some(p.account_id.as_str()),
                id: p.account_id.clone(),
                account_id: p.account_id,
                alias: p.alias,
                display_name: p.display_name,
                write_pin_enabled: p.write_pin_enabled,
                storage: match p.protection {
                    AccountProtection::OsKeyring => "keyring",
                    AccountProtection::FileOnly => "file",
                }
                .into(),
                repos: Vec::new(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((accounts, total))
}

fn cache_sizes(
    root: &Path,
    budget: &mut usize,
) -> Result<(u64, std::collections::BTreeMap<String, u64>)> {
    let mut sizes = std::collections::BTreeMap::new();
    let mut total = 0u64;
    if !root.try_exists()? {
        return Ok((total, sizes));
    }
    if root
        .ancestors()
        .any(|p| fs::symlink_metadata(p).is_ok_and(|m| vibe_reflink::is_symlink_or_junction(&m)))
    {
        bail!("unsafe cache directory");
    }
    for child in fs::read_dir(root)? {
        spend(budget)?;
        let child = child?;
        if vibe_reflink::is_symlink_or_junction(&fs::symlink_metadata(child.path())?) {
            continue;
        }
        let bytes = size(&child.path(), budget, 0)?;
        total = total.saturating_add(bytes);
        if child.file_type()?.is_dir() {
            sizes.insert(child.file_name().to_string_lossy().into_owned(), bytes);
        }
    }
    Ok((total, sizes))
}
fn spend(budget: &mut usize) -> Result<()> {
    if *budget == 0 {
        bail!("cache metadata scan limit reached");
    }
    *budget -= 1;
    Ok(())
}
fn size(path: &Path, budget: &mut usize, depth: usize) -> Result<u64> {
    let meta = fs::symlink_metadata(path)?;
    if vibe_reflink::is_symlink_or_junction(&meta) {
        return Ok(0);
    }
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Ok(0);
    }
    if depth >= 16 {
        bail!("cache metadata depth limit reached");
    }
    let mut total = 0u64;
    for child in fs::read_dir(path)? {
        spend(budget)?;
        total = total.saturating_add(size(&child?.path(), budget, depth + 1)?);
    }
    Ok(total)
}

#[derive(Deserialize)]
struct Descriptor {
    schema: u32,
    pid: u32,
    settings_dir: std::path::PathBuf,
    confirm_mode: ConfirmMode,
}

pub(super) fn daemon(settings: &Path) -> Daemon {
    let read = || -> Option<Daemon> {
        // Deserialize only public descriptor metadata; the token is ignored.
        let bytes = read_bounded(&settings.join("tg/private/daemon.json"), 16384).ok()??;
        let state: Descriptor = serde_json::from_slice(&bytes).ok()?;
        if state.schema != 1
            || state.pid <= 1
            || state.pid > i32::MAX as u32
            || state.settings_dir != settings.canonicalize().ok()?
        {
            return None;
        }
        let path = settings.join("tg/private/daemon.lock");
        if !regular(&path) {
            return None;
        }
        let file = File::open(path).ok()?;
        let running = matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock));
        if !running {
            return None;
        }
        Some(Daemon {
            running,
            pid: Some(state.pid),
            mode: Some(
                match state.confirm_mode {
                    ConfirmMode::Auto => "auto",
                    ConfirmMode::Gui => "gui",
                    ConfirmMode::Tty => "tty",
                    ConfirmMode::DenyAll => "deny_all",
                }
                .into(),
            ),
            active_sessions: None,
        })
    };
    read().unwrap_or_default()
}
