//! Schema-1 receipt tracking for emitted wrapper binaries, exported OS launchers,
//! and managed scripts (`<settings>/applications/runners.toml`,
//! `PROP-059#launcher-runtime`).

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

/// One wrapper staged under `$VIBE_OUT` during `prepare` (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::StagedWrapper;
/// use vibe_app::{LauncherMode, RunnerSpec};
/// let s = StagedWrapper { step_id: "w".into(), path_rel: "bin/d".into(), mode: LauncherMode::Binary, sha256: "a".repeat(64), spec: RunnerSpec::new("libexec/d") };
/// assert_eq!(s.path_rel, "bin/d");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct StagedWrapper {
    pub step_id: String,
    pub path_rel: String,
    pub mode: LauncherMode,
    pub sha256: String,
    pub spec: RunnerSpec,
}

/// One committed wrapper receipt in `<settings>/applications/runners.toml`
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::{RunnerReceipt, StagedWrapper};
/// use vibe_app::{LauncherMode, RunnerSpec};
/// let s = StagedWrapper { step_id: "w".into(), path_rel: "bin/d".into(), mode: LauncherMode::Script, sha256: "b".repeat(64), spec: RunnerSpec::new("libexec/d") };
/// assert_eq!(RunnerReceipt::from_staged("org.example/d@1.0.0", &s).key, "org.example/d@1.0.0");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct RunnerReceipt {
    pub key: String,
    pub step_id: String,
    pub path_rel: String,
    pub mode: LauncherMode,
    pub sha256: String,
    pub spec: RunnerSpec,
}

impl RunnerReceipt {
    /// Build a committed receipt for installation `key` from a staged wrapper.
    ///
    /// ```
    /// use vibe_app::runners::{RunnerReceipt, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    /// let s = StagedWrapper { step_id: "w".into(), path_rel: "bin/t".into(), mode: LauncherMode::Binary, sha256: "0".repeat(64), spec: RunnerSpec::new("libexec/t") };
    /// assert_eq!(RunnerReceipt::from_staged("org.example/t@1.0.0", &s).step_id, "w");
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

/// One exported OS launcher or system CLI runner receipt in `runners.toml`
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{ExportedRunnerReceipt, LauncherMode, LauncherScope, RunnerSpec};
///
/// let r = ExportedRunnerReceipt {
///     key: "org.example/demo@1.0.0#app".into(),
///     installation_key: "org.example/demo@1.0.0".into(),
///     scope: LauncherScope::System, format: LauncherMode::Binary,
///     sha256: "a".repeat(64), binary_path: "/usr/local/libexec/vibevm/demo".into(),
///     cli_paths: vec!["/usr/local/bin/demo".into()],
///     spec: RunnerSpec::new("/opt/demo/bin/demo"),
/// };
/// assert_eq!(r.scope, LauncherScope::System);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ExportedRunnerReceipt {
    pub key: String,
    pub installation_key: String,
    pub scope: LauncherScope,
    pub format: LauncherMode,
    pub sha256: String,
    pub binary_path: String,
    pub cli_paths: Vec<String>,
    pub spec: RunnerSpec,
}

/// Complete `<settings>/applications/runners.toml` schema-1 ledger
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
///     step_id: "wrap".into(), path_rel: "bin/demo".into(),
///     mode: LauncherMode::Binary, sha256: "c".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// }]);
/// ledger.save_locked(&settings, &lock).unwrap();
/// assert_eq!(RunnersLedger::load(&settings).unwrap(), ledger);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct RunnersLedger {
    pub schema_version: u32,
    pub runners: Vec<RunnerReceipt>,
    pub exported: Vec<ExportedRunnerReceipt>,
}

impl Default for RunnersLedger {
    fn default() -> Self {
        Self {
            schema_version: RUNNERS_SCHEMA_VERSION,
            runners: Vec::new(),
            exported: Vec::new(),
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
    /// assert!(ledger.runners.is_empty() && ledger.exported.is_empty());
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

    /// Replace all wrapper receipts belonging to installation `key` with `staged`.
    ///
    /// ```
    /// use vibe_app::runners::{RunnersLedger, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_for_key("org.example/a@1.0.0", &[StagedWrapper {
    ///     step_id: "wrap".into(), path_rel: "bin/a".into(),
    ///     mode: LauncherMode::Binary, sha256: "d".repeat(64),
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

    /// Remove all wrapper receipts belonging to installation `key`; returns `true` if any changed.
    ///
    /// ```
    /// use vibe_app::runners::{RunnersLedger, StagedWrapper};
    /// use vibe_app::{LauncherMode, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_for_key("org.example/a@1.0.0", &[StagedWrapper {
    ///     step_id: "wrap".into(), path_rel: "bin/a".into(),
    ///     mode: LauncherMode::Script, sha256: "e".repeat(64),
    ///     spec: RunnerSpec::new("$exe_dir/../libexec/a"),
    /// }]);
    /// assert!(ledger.remove_for_key("org.example/a@1.0.0"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn remove_for_key(&mut self, key: &str) -> bool {
        let before = self.runners.len();
        self.runners.retain(|receipt| receipt.key != key);
        self.runners.len() != before
    }

    /// Replace all exported OS launcher and system CLI receipts in the ledger.
    ///
    /// ```
    /// use vibe_app::runners::RunnersLedger;
    /// use vibe_app::{ExportedRunnerReceipt, LauncherMode, LauncherScope, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_exported(vec![ExportedRunnerReceipt {
    ///     key: "org.example/a@1.0.0#app".into(), installation_key: "org.example/a@1.0.0".into(),
    ///     scope: LauncherScope::User, format: LauncherMode::Binary, sha256: "1".repeat(64),
    ///     binary_path: "/tmp/a".into(), cli_paths: Vec::new(), spec: RunnerSpec::new("/opt/a"),
    /// }]);
    /// assert_eq!(ledger.exported.len(), 1);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn replace_exported(&mut self, exported: Vec<ExportedRunnerReceipt>) {
        self.exported = exported;
    }

    /// Remove all exported runner receipts owned by `installation_key`.
    ///
    /// ```
    /// use vibe_app::runners::RunnersLedger;
    /// use vibe_app::{ExportedRunnerReceipt, LauncherMode, LauncherScope, RunnerSpec};
    ///
    /// let mut ledger = RunnersLedger::default();
    /// ledger.replace_exported(vec![ExportedRunnerReceipt {
    ///     key: "org.example/a@1.0.0#app".into(), installation_key: "org.example/a@1.0.0".into(),
    ///     scope: LauncherScope::User, format: LauncherMode::Binary, sha256: "2".repeat(64),
    ///     binary_path: "/tmp/a".into(), cli_paths: Vec::new(), spec: RunnerSpec::new("/opt/a"),
    /// }]);
    /// assert!(ledger.remove_exported_for_installation("org.example/a@1.0.0"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn remove_exported_for_installation(&mut self, installation_key: &str) -> bool {
        let before = self.exported.len();
        self.exported
            .retain(|receipt| receipt.installation_key != installation_key);
        self.exported.len() != before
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
        self.save_under_held_lock(settings)
    }

    pub(crate) fn save_under_held_lock(&self, settings: &SettingsRoot) -> Result<(), RunnerError> {
        let path = settings.runners_path();
        let text = render_toml(self, &path)?;
        write_atomic(&path, text.as_bytes()).map_err(|err| map_state_error(&path, err))
    }
}

/// Commit staged wrapper receipts for `key` under `lock` after placement succeeds.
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
/// commit_staged_locked(&settings, "org.example/demo@1.0.0", &[StagedWrapper {
///     step_id: "wrap".into(), path_rel: "bin/demo".into(),
///     mode: LauncherMode::Binary, sha256: "f".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// }], &lock).unwrap();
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

/// Remove wrapper receipts for a retired installation `key` under `lock` when a ledger exists.
///
/// ```
/// use vibe_app::runners::{RunnersLedger, StagedWrapper, commit_staged_locked, remove_key_locked};
/// use vibe_app::{LauncherMode, RunnerSpec, SettingsRoot};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(dir.path());
/// let lock = settings.lock().unwrap();
/// commit_staged_locked(&settings, "org.example/demo@1.0.0", &[StagedWrapper {
///     step_id: "wrap".into(), path_rel: "bin/demo".into(),
///     mode: LauncherMode::Binary, sha256: "1".repeat(64),
///     spec: RunnerSpec::new("$exe_dir/../libexec/demo"),
/// }], &lock).unwrap();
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireLedger {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    runner: Vec<WireReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exported: Vec<WireExportedReceipt>,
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
struct WireExportedReceipt {
    key: String,
    installation_key: String,
    scope: LauncherScope,
    format: LauncherMode,
    sha256: String,
    binary_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cli_paths: Vec<String>,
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
    fn from(s: &RunnerSpec) -> Self {
        Self {
            target: s.target.clone(),
            args: s.args.clone(),
            env_unset: s.env_unset.clone(),
            path_prepend: s.path_prepend.clone(),
            working_directory: s.working_directory.clone(),
            target_relative: s.target_relative,
            cwd_relative: s.cwd_relative,
            gui: s.gui,
            icon_hint: s.icon_hint.clone(),
            launcher_key: s.launcher_key.clone(),
            vibe_home: s.vibe_home.clone(),
            scope: s.scope,
            env_set: s.env_set.clone(),
        }
    }
}

impl From<WireSpec> for RunnerSpec {
    fn from(w: WireSpec) -> Self {
        Self {
            target: w.target,
            args: w.args,
            env_set: w.env_set,
            env_unset: w.env_unset,
            path_prepend: w.path_prepend,
            working_directory: w.working_directory,
            target_relative: w.target_relative,
            cwd_relative: w.cwd_relative,
            gui: w.gui,
            icon_hint: w.icon_hint,
            launcher_key: w.launcher_key,
            vibe_home: w.vibe_home,
            scope: w.scope,
        }
    }
}

fn validate_entry(
    path: &Path,
    kind: &str,
    key: &str,
    target_path: &str,
    sha256: &str,
    spec: &RunnerSpec,
) -> Result<(), RunnerError> {
    let invalid = |reason: String| RunnerError::ReceiptInvalid {
        path: path.display().to_string(),
        reason,
    };
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid(format!(
            "{kind} `{key}` (`{target_path}`) has invalid sha256 `{sha256}`"
        )));
    }
    spec.validate().map_err(|err| {
        invalid(format!(
            "{kind} `{key}` (`{target_path}`) has invalid spec: {err}"
        ))
    })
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
    let runners = wire
        .runner
        .into_iter()
        .map(|e| {
            let spec: RunnerSpec = e.spec.into();
            validate_entry(path, "runner", &e.key, &e.path_rel, &e.sha256, &spec)?;
            Ok(RunnerReceipt {
                key: e.key,
                step_id: e.step_id,
                path_rel: e.path_rel,
                mode: e.mode,
                sha256: e.sha256,
                spec,
            })
        })
        .collect::<Result<Vec<_>, RunnerError>>()?;
    let exported = wire
        .exported
        .into_iter()
        .map(|e| {
            let spec: RunnerSpec = e.spec.into();
            validate_entry(
                path,
                "exported runner",
                &e.key,
                &e.binary_path,
                &e.sha256,
                &spec,
            )?;
            Ok(ExportedRunnerReceipt {
                key: e.key,
                installation_key: e.installation_key,
                scope: e.scope,
                format: e.format,
                sha256: e.sha256,
                binary_path: e.binary_path,
                cli_paths: e.cli_paths,
                spec,
            })
        })
        .collect::<Result<Vec<_>, RunnerError>>()?;
    Ok(RunnersLedger {
        schema_version: wire.schema_version,
        runners,
        exported,
    })
}

fn render_toml(ledger: &RunnersLedger, path: &Path) -> Result<String, RunnerError> {
    let wire = WireLedger {
        schema_version: ledger.schema_version,
        runner: ledger
            .runners
            .iter()
            .map(|e| WireReceipt {
                key: e.key.clone(),
                step_id: e.step_id.clone(),
                path_rel: e.path_rel.clone(),
                mode: e.mode,
                sha256: e.sha256.clone(),
                spec: WireSpec::from(&e.spec),
            })
            .collect(),
        exported: ledger
            .exported
            .iter()
            .map(|e| WireExportedReceipt {
                key: e.key.clone(),
                installation_key: e.installation_key.clone(),
                scope: e.scope,
                format: e.format,
                sha256: e.sha256.clone(),
                binary_path: e.binary_path.clone(),
                cli_paths: e.cli_paths.clone(),
                spec: WireSpec::from(&e.spec),
            })
            .collect(),
    };
    toml::to_string_pretty(&wire).map_err(|err| RunnerError::ReceiptInvalid {
        path: path.display().to_string(),
        reason: err.to_string(),
    })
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
