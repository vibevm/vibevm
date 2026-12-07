//! Schema-1 receipt tracking for emitted wrapper binaries and managed scripts
//! (`<settings>/applications/runners.toml`, `PROP-059#launcher-runtime`).
//!
//! Receipts are staged in memory during `prepare` and committed atomically under
//! [`MutationLock`] only after payload placement and index publication succeed.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use specmark::spec;
use vibe_exe_runner_kit::{LauncherMode, LauncherScope, RunnerSpec};

use crate::error::StateError;
use crate::error_runners::RunnerError;
use crate::settings::{MutationLock, SettingsRoot, write_atomic};

/// Current schema version of `<settings>/applications/runners.toml`.
pub const RUNNERS_SCHEMA_VERSION: u32 = 1;

/// One wrapper staged under `$VIBE_OUT` during the `prepare` phase before
/// placement (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::StagedWrapper;
/// use vibe_app::{LauncherMode, RunnerSpec};
///
/// let staged = StagedWrapper {
///     step_id: "wrap".into(),
///     path_rel: "bin/demo".into(),
///     mode: LauncherMode::Binary,
///     sha256: "a".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// };
/// assert_eq!(staged.path_rel, "bin/demo");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct StagedWrapper {
    /// Step identifier that produced this wrapper.
    pub step_id: String,
    /// Forward-slash relative path inside `$VIBE_OUT` / `app_root`.
    pub path_rel: String,
    /// Emission format (`Binary` or `Script`).
    pub mode: LauncherMode,
    /// Lowercase 64-character hex SHA-256 of the written wrapper file.
    pub sha256: String,
    /// Complete, lossless specification embedded in the wrapper.
    pub spec: RunnerSpec,
}

/// One committed wrapper receipt persisted in `<settings>/applications/runners.toml`
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::{RunnerReceipt, StagedWrapper};
/// use vibe_app::{LauncherMode, RunnerSpec};
///
/// let staged = StagedWrapper {
///     step_id: "wrap".into(),
///     path_rel: "bin/demo".into(),
///     mode: LauncherMode::Script,
///     sha256: "b".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// };
/// let receipt = RunnerReceipt::from_staged("org.example/demo@1.0.0", &staged);
/// assert_eq!(receipt.key, "org.example/demo@1.0.0");
/// assert_eq!(receipt.mode, LauncherMode::Script);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct RunnerReceipt {
    /// Installation key (`group/name@version`) owning this wrapper.
    pub key: String,
    /// Step identifier that produced this wrapper.
    pub step_id: String,
    /// Forward-slash `app_root`-relative path so receipts survive `vibe storage move`.
    pub path_rel: String,
    /// Emission format (`Binary` or `Script`).
    pub mode: LauncherMode,
    /// Lowercase 64-character hex SHA-256 of the wrapper bytes.
    pub sha256: String,
    /// Complete embedded [`RunnerSpec`].
    pub spec: RunnerSpec,
}

impl RunnerReceipt {
    /// Build a committed receipt for installation `key` from a staged wrapper.
    ///
    /// ```
    /// use vibe_app::runners::{RunnerReceipt, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    ///
    /// let staged = StagedWrapper {
    ///     step_id: "wrap".into(),
    ///     path_rel: "bin/tool".into(),
    ///     mode: LauncherMode::Binary,
    ///     sha256: "0".repeat(64),
    ///     spec: RunnerSpec::new("$exe_dir/../libexec/tool"),
    /// };
    /// let receipt = RunnerReceipt::from_staged("org.example/tool@1.0.0", &staged);
    /// assert_eq!(receipt.step_id, "wrap");
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn from_staged(key: impl Into<String>, staged: &StagedWrapper) -> Self {
        Self {
            key: key.into(),
            step_id: staged.step_id.clone(),
            path_rel: staged.path_rel.clone(),
            mode: staged.mode,
            sha256: staged.sha256.clone(),
            spec: staged.spec.clone(),
        }
    }
}

/// The complete `<settings>/applications/runners.toml` schema-1 ledger
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::{RUNNERS_SCHEMA_VERSION, RunnersLedger, StagedWrapper};
/// use vibe_app::{LauncherMode, RunnerSpec, SettingsRoot};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(dir.path());
/// let lock = settings.lock().unwrap();
/// let mut ledger = RunnersLedger::load(&settings).unwrap();
/// assert_eq!(ledger.schema_version, RUNNERS_SCHEMA_VERSION);
/// ledger.replace_for_key("org.example/demo@1.0.0", &[StagedWrapper {
///     step_id: "wrap".into(),
///     path_rel: "bin/demo".into(),
///     mode: LauncherMode::Binary,
///     sha256: "c".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// }]);
/// ledger.save_locked(&settings, &lock).unwrap();
/// assert_eq!(RunnersLedger::load(&settings).unwrap(), ledger);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct RunnersLedger {
    /// Ledger schema version (always [`RUNNERS_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Recorded wrapper receipts across installations.
    pub runners: Vec<RunnerReceipt>,
}

impl Default for RunnersLedger {
    fn default() -> Self {
        Self {
            schema_version: RUNNERS_SCHEMA_VERSION,
            runners: Vec::new(),
        }
    }
}

impl RunnersLedger {
    /// Load `<settings>/applications/runners.toml`; an absent file is an empty schema-1 ledger.
    ///
    /// ```
    /// use vibe_app::SettingsRoot;
    /// use vibe_app::runners::RunnersLedger;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let ledger = RunnersLedger::load(&SettingsRoot::new(dir.path())).unwrap();
    /// assert!(ledger.runners.is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn load(settings: &SettingsRoot) -> Result<Self, RunnerError> {
        let path = settings.runners_path();
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(source) => {
                return Err(RunnerError::ReceiptIo {
                    action: "reading",
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        parse_toml(&raw, &path)
    }

    /// Replace all receipts belonging to installation `key` with `staged`.
    ///
    /// ```
    /// use vibe_app::runners::{RunnersLedger, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_for_key("org.example/a@1.0.0", &[StagedWrapper {
    ///     step_id: "wrap".into(),
    ///     path_rel: "bin/a".into(),
    ///     mode: LauncherMode::Binary,
    ///     sha256: "d".repeat(64),
    ///     spec: RunnerSpec::new("$exe_dir/../libexec/a"),
    /// }]);
    /// assert_eq!(ledger.runners.len(), 1);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn replace_for_key(&mut self, key: &str, staged: &[StagedWrapper]) {
        self.runners.retain(|receipt| receipt.key != key);
        for item in staged {
            self.runners.push(RunnerReceipt::from_staged(key, item));
        }
    }

    /// Remove all receipts belonging to installation `key`; returns `true` if any were removed.
    ///
    /// ```
    /// use vibe_app::runners::{RunnersLedger, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_for_key("org.example/a@1.0.0", &[StagedWrapper {
    ///     step_id: "wrap".into(),
    ///     path_rel: "bin/a".into(),
    ///     mode: LauncherMode::Script,
    ///     sha256: "e".repeat(64),
    ///     spec: RunnerSpec::new("$exe_dir/../libexec/a"),
    /// }]);
    /// assert!(ledger.remove_for_key("org.example/a@1.0.0"));
    /// assert!(!ledger.remove_for_key("org.example/a@1.0.0"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn remove_for_key(&mut self, key: &str) -> bool {
        let before = self.runners.len();
        self.runners.retain(|receipt| receipt.key != key);
        self.runners.len() != before
    }

    /// Atomically persist `<settings>/applications/runners.toml` under `lock`.
    ///
    /// ```
    /// use vibe_app::SettingsRoot;
    /// use vibe_app::runners::RunnersLedger;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let settings = SettingsRoot::new(dir.path());
    /// let lock = settings.lock().unwrap();
    /// RunnersLedger::default().save_locked(&settings, &lock).unwrap();
    /// assert!(settings.runners_path().is_file());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn save_locked(
        &self,
        settings: &SettingsRoot,
        lock: &MutationLock,
    ) -> Result<(), RunnerError> {
        let path = settings.runners_path();
        lock.require_home(settings)
            .map_err(|err| map_state_error(&path, err))?;
        let text = render_toml(self, &path)?;
        write_atomic(&path, text.as_bytes()).map_err(|err| map_state_error(&path, err))
    }
}

/// Commit staged wrapper receipts for `key` under `lock` after placement succeeds.
///
/// Leaves `<settings>/applications/runners.toml` untouched when `staged` is empty
/// and no ledger file exists yet.
///
/// ```
/// use vibe_app::runners::{RunnersLedger, StagedWrapper, commit_staged_locked};
/// use vibe_app::{LauncherMode, RunnerSpec, SettingsRoot};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(dir.path());
/// let lock = settings.lock().unwrap();
/// commit_staged_locked(&settings, "org.example/demo@1.0.0", &[], &lock).unwrap();
/// assert!(!settings.runners_path().exists());
/// commit_staged_locked(
///     &settings,
///     "org.example/demo@1.0.0",
///     &[StagedWrapper {
///         step_id: "wrap".into(),
///         path_rel: "bin/demo".into(),
///         mode: LauncherMode::Binary,
///         sha256: "f".repeat(64),
///         spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
///     }],
///     &lock,
/// )
/// .unwrap();
/// assert_eq!(RunnersLedger::load(&settings).unwrap().runners.len(), 1);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn commit_staged_locked(
    settings: &SettingsRoot,
    key: &str,
    staged: &[StagedWrapper],
    lock: &MutationLock,
) -> Result<(), RunnerError> {
    if staged.is_empty() && !settings.runners_path().exists() {
        return Ok(());
    }
    let mut ledger = RunnersLedger::load(settings)?;
    ledger.replace_for_key(key, staged);
    ledger.save_locked(settings, lock)
}

/// Remove receipts for a retired installation `key` under `lock` when a ledger exists.
///
/// ```
/// use vibe_app::runners::{RunnersLedger, StagedWrapper, commit_staged_locked, remove_key_locked};
/// use vibe_app::{LauncherMode, RunnerSpec, SettingsRoot};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(dir.path());
/// let lock = settings.lock().unwrap();
/// commit_staged_locked(
///     &settings,
///     "org.example/demo@1.0.0",
///     &[StagedWrapper {
///         step_id: "wrap".into(),
///         path_rel: "bin/demo".into(),
///         mode: LauncherMode::Binary,
///         sha256: "1".repeat(64),
///         spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
///     }],
///     &lock,
/// )
/// .unwrap();
/// remove_key_locked(&settings, "org.example/demo@1.0.0", &lock).unwrap();
/// assert!(RunnersLedger::load(&settings).unwrap().runners.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn remove_key_locked(
    settings: &SettingsRoot,
    key: &str,
    lock: &MutationLock,
) -> Result<(), RunnerError> {
    if !settings.runners_path().exists() {
        return Ok(());
    }
    let mut ledger = RunnersLedger::load(settings)?;
    if ledger.remove_for_key(key) {
        ledger.save_locked(settings, lock)?;
    }
    Ok(())
}

/// Wire form of [`RunnersLedger`] with scalar fields ordered before subtables
/// so TOML serialization never emits a value after a table.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireLedger {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    runner: Vec<WireReceipt>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireReceipt {
    key: String,
    step_id: String,
    path_rel: String,
    mode: LauncherMode,
    sha256: String,
    spec: WireSpec,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireSpec {
    target: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    args: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    env_unset: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    path_prepend: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    working_directory: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    target_relative: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cwd_relative: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    gui: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launcher_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vibe_home: Option<String>,
    #[serde(default)]
    scope: LauncherScope,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env_set: BTreeMap<String, String>,
}

impl From<&RunnerSpec> for WireSpec {
    fn from(spec: &RunnerSpec) -> Self {
        Self {
            target: spec.target.clone(),
            args: spec.args.clone(),
            env_unset: spec.env_unset.clone(),
            path_prepend: spec.path_prepend.clone(),
            working_directory: spec.working_directory.clone(),
            target_relative: spec.target_relative,
            cwd_relative: spec.cwd_relative,
            gui: spec.gui,
            icon_hint: spec.icon_hint.clone(),
            launcher_key: spec.launcher_key.clone(),
            vibe_home: spec.vibe_home.clone(),
            scope: spec.scope,
            env_set: spec.env_set.clone(),
        }
    }
}

impl From<WireSpec> for RunnerSpec {
    fn from(wire: WireSpec) -> Self {
        Self {
            target: wire.target,
            args: wire.args,
            env_set: wire.env_set,
            env_unset: wire.env_unset,
            path_prepend: wire.path_prepend,
            working_directory: wire.working_directory,
            target_relative: wire.target_relative,
            cwd_relative: wire.cwd_relative,
            gui: wire.gui,
            icon_hint: wire.icon_hint,
            launcher_key: wire.launcher_key,
            vibe_home: wire.vibe_home,
            scope: wire.scope,
        }
    }
}

fn parse_toml(raw: &str, path: &Path) -> Result<RunnersLedger, RunnerError> {
    let invalid = |reason: String| RunnerError::ReceiptInvalid {
        path: path.display().to_string(),
        reason,
    };
    let wire: WireLedger = toml::from_str(raw).map_err(|err| invalid(err.to_string()))?;
    if wire.schema_version != RUNNERS_SCHEMA_VERSION {
        return Err(invalid(format!(
            "unsupported schema_version {}; expected {RUNNERS_SCHEMA_VERSION}",
            wire.schema_version
        )));
    }
    let mut runners = Vec::with_capacity(wire.runner.len());
    for entry in wire.runner {
        if !is_hex_sha256(&entry.sha256) {
            return Err(invalid(format!(
                "runner `{}` (`{}`) has invalid sha256 `{}`",
                entry.key, entry.path_rel, entry.sha256
            )));
        }
        let spec: RunnerSpec = entry.spec.into();
        spec.validate().map_err(|err| {
            invalid(format!(
                "runner `{}` (`{}`) has invalid spec: {err}",
                entry.key, entry.path_rel
            ))
        })?;
        runners.push(RunnerReceipt {
            key: entry.key,
            step_id: entry.step_id,
            path_rel: entry.path_rel,
            mode: entry.mode,
            sha256: entry.sha256,
            spec,
        });
    }
    Ok(RunnersLedger {
        schema_version: wire.schema_version,
        runners,
    })
}

fn render_toml(ledger: &RunnersLedger, path: &Path) -> Result<String, RunnerError> {
    let wire = WireLedger {
        schema_version: ledger.schema_version,
        runner: ledger
            .runners
            .iter()
            .map(|entry| WireReceipt {
                key: entry.key.clone(),
                step_id: entry.step_id.clone(),
                path_rel: entry.path_rel.clone(),
                mode: entry.mode,
                sha256: entry.sha256.clone(),
                spec: WireSpec::from(&entry.spec),
            })
            .collect(),
    };
    toml::to_string_pretty(&wire).map_err(|err| RunnerError::ReceiptInvalid {
        path: path.display().to_string(),
        reason: err.to_string(),
    })
}

fn is_hex_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn map_state_error(path: &Path, err: StateError) -> RunnerError {
    match err {
        StateError::Io { action, source, .. } => RunnerError::ReceiptIo {
            action,
            path: path.display().to_string(),
            source,
        },
        other => RunnerError::ReceiptInvalid {
            path: path.display().to_string(),
            reason: other.to_string(),
        },
    }
}
