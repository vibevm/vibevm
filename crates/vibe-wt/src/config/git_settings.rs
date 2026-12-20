#![deny(unsafe_code)]
//! Workflow preferences are never discovered from a checkout.
use crate::{WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommitMode {
    #[default]
    Staging,
    Changelists,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsOrigin {
    RepoOverride,
    UserL1,
    Default,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitWorkflowSettings {
    pub commit_mode: CommitMode,
    pub origin: SettingsOrigin,
    pub accept_commits_immediately: bool,
    pub accept_message_template: String,
    pub accept_run_hooks: bool,
    pub delete_empty_inactive_on_commit: bool,
}
impl GitWorkflowSettings {
    pub fn accept_message(&self, path: &str) -> String {
        self.accept_message_template
            .replace("{path}", path)
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    }
}
#[derive(Default, Deserialize)]
struct User {
    #[serde(default)]
    vibe: Vibe,
}
#[derive(Default, Deserialize)]
struct Vibe {
    #[serde(default)]
    git: Preferences,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Preferences {
    commit_mode: Option<CommitMode>,
    accept_commits_immediately: Option<bool>,
    accept_message_template: Option<String>,
    accept_run_hooks: Option<bool>,
    delete_empty_inactive_on_commit: Option<bool>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Repo {
    schema: u32,
    #[serde(default)]
    vibe: RepoVibe,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RepoVibe {
    #[serde(default)]
    git: Override,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Override {
    commit_mode: Option<CommitMode>,
}
fn error(path: &Path, e: impl ToString) -> WtError {
    WtError::ConfigParse {
        path: path.into(),
        message: e.to_string(),
    }
}
fn exists(path: &Path, directory: bool) -> WtResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(m)
            if !vibe_reflink::is_symlink_or_junction(&m)
                && if directory { m.is_dir() } else { m.is_file() } =>
        {
            Ok(true)
        }
        Ok(_) => Err(error(path, "unsafe workflow settings path")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(path, e)),
    }
}
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> WtResult<Option<T>> {
    if !exists(path, false)? {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| WtError::io(path, e))?;
    toml::from_str(&raw).map(Some).map_err(|e| error(path, e))
}
fn repo_mode(dir: &Path) -> WtResult<Option<CommitMode>> {
    if !exists(dir, true)? {
        return Ok(None);
    }
    let path = dir.join("settings.toml");
    match read::<Repo>(&path)? {
        None => Ok(None),
        Some(repo) if repo.schema == 1 => Ok(repo.vibe.git.commit_mode),
        _ => Err(error(&path, "unsupported Git settings schema")),
    }
}
/// Pass the explicit L1 file, not a layered or project-local preferences file.
pub fn resolve_git_settings(
    common_dir: &Path,
    user_settings_path: &Path,
) -> WtResult<GitWorkflowSettings> {
    let user = read::<User>(user_settings_path)?
        .unwrap_or_default()
        .vibe
        .git;
    let (commit_mode, origin) = match (repo_mode(&common_dir.join("vwt"))?, user.commit_mode) {
        (Some(mode), _) => (mode, SettingsOrigin::RepoOverride),
        (_, Some(mode)) => (mode, SettingsOrigin::UserL1),
        _ => (CommitMode::Staging, SettingsOrigin::Default),
    };
    Ok(GitWorkflowSettings {
        commit_mode,
        origin,
        accept_commits_immediately: user.accept_commits_immediately.unwrap_or(false),
        accept_message_template: user
            .accept_message_template
            .unwrap_or_else(|| "edit: {path}".into()),
        accept_run_hooks: user.accept_run_hooks.unwrap_or(true),
        delete_empty_inactive_on_commit: user.delete_empty_inactive_on_commit.unwrap_or(true),
    })
}
/// None clears the common override and restores inheritance.
pub fn save_git_settings(common_dir: &Path, mode: Option<CommitMode>) -> WtResult<()> {
    let dir = common_dir.join("vwt");
    if !exists(&dir, true)? {
        fs::create_dir_all(&dir).map_err(|e| WtError::io(&dir, e))?;
        exists(&dir, true)?;
    }
    let lock = dir.join("settings.lock");
    exists(&lock, false)?;
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let guard = options
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock)
        .map_err(|e| WtError::io(&lock, e))?;
    guard.lock().map_err(|e| WtError::io(&lock, e))?;
    repo_mode(&dir)?;
    let path = dir.join("settings.toml");
    if mode.is_some() {
        let data = toml::to_string(&Repo {
            schema: 1,
            vibe: RepoVibe {
                git: Override { commit_mode: mode },
            },
        })
        .map_err(|e| error(&path, e))?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| WtError::io(&dir, e))?;
        tmp.write_all(data.as_bytes())
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|e| WtError::io(&path, e))?;
        tmp.persist(&path)
            .map_err(|e| WtError::io(&path, e.error))?;
    } else if exists(&path, false)? {
        fs::remove_file(&path).map_err(|e| WtError::io(&path, e))?;
    }
    #[cfg(unix)]
    fs::File::open(&dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| WtError::io(&dir, e))?;
    Ok(())
}
pub fn clear_git_settings(common_dir: &Path) -> WtResult<()> {
    save_git_settings(common_dir, None)
}
