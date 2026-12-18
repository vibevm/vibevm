//! Config wire format and preferences restricted to the user document.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use serde::{Deserializer, Serializer, de::Error};

/// When to reuse source timestamps.
/// ```
/// use vibe_wt::config::SyncSourceMtime;
/// assert_eq!(SyncSourceMtime::default(),SyncSourceMtime::Auto);
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum SyncSourceMtime {
    /// Require a local Cargo cache.
    #[default]
    Auto,
    /// Verify sources regardless of cache type.
    Enabled,
    /// Never change timestamps.
    Disabled,
}
impl Serialize for SyncSourceMtime {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => s.serialize_str("auto"),
            _ => s.serialize_bool(*self == Self::Enabled),
        }
    }
}
impl<'de> Deserialize<'de> for SyncSourceMtime {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Flag(bool),
            Name(String),
        }
        match Value::deserialize(d)? {
            Value::Flag(true) => Ok(Self::Enabled),
            Value::Flag(false) => Ok(Self::Disabled),
            Value::Name(n) if n == "auto" => Ok(Self::Auto),
            _ => Err(D::Error::custom("expected auto, true or false")),
        }
    }
}
#[derive(Serialize, Deserialize)]
struct HydrateRuleWire {
    path: String,
    #[serde(default)]
    mode: LinkMode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cache: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    sync_source_mtime: Option<SyncSourceMtime>,
    #[serde(default)]
    rules: Vec<HydrateRuleWire>,
}
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Hydrate {
    Rules(Vec<HydrateRuleWire>),
    Table(Settings),
}
#[derive(Serialize, Deserialize)]
struct Layer {
    worktree_path_template: Option<String>,
    default_link_mode: Option<LinkMode>,
    port_stride: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sync_source_mtime: Option<SyncSourceMtime>,
    hydrate: Option<Hydrate>,
    #[serde(default)]
    hooks: HooksConfig,
    #[serde(default, rename = "resource", skip_serializing_if = "Vec::is_empty")]
    resources: Vec<ResourceSpec>,
}
impl<'de> Deserialize<'de> for WtConfigLayer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut layer = Layer::deserialize(d)?;
        for r in &mut layer.resources {
            if [&r.name, &r.up, &r.down]
                .iter()
                .any(|s| s.trim().is_empty())
            {
                return Err(D::Error::custom(
                    "resource name, up and down must be nonblank",
                ));
            }
            if r.check.as_ref().is_some_and(|s| s.trim().is_empty()) {
                r.check = None;
            }
        }
        let mut policy = layer.sync_source_mtime;
        let rules = match layer.hydrate {
            None => vec![],
            Some(Hydrate::Rules(r)) => r,
            Some(Hydrate::Table(t)) => {
                if policy.is_some() && t.sync_source_mtime.is_some() {
                    return Err(D::Error::custom(
                        "duplicate sync_source_mtime key in top-level and [hydrate] table",
                    ));
                }
                policy = policy.or(t.sync_source_mtime);
                t.rules
            }
        };
        let (hydrate, hydrate_cache_overrides) = rules
            .into_iter()
            .map(|r| {
                (
                    HydrateRule {
                        path: r.path.clone(),
                        mode: r.mode,
                    },
                    (r.path, r.cache),
                )
            })
            .unzip();
        Ok(Self {
            worktree_path_template: layer.worktree_path_template,
            default_link_mode: layer.default_link_mode,
            port_stride: layer.port_stride,
            hooks: layer.hooks,
            resources: layer.resources,
            sync_source_mtime: policy,
            hydrate,
            hydrate_cache_overrides,
        })
    }
}
impl Serialize for WtConfigLayer {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let rules = self
            .hydrate
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let flags = &self.hydrate_cache_overrides;
                let flag = flags
                    .get(i)
                    .filter(|(p, _)| p == &r.path)
                    .or_else(|| flags.iter().rev().find(|(p, _)| p == &r.path));
                HydrateRuleWire {
                    path: r.path.clone(),
                    mode: r.mode,
                    cache: flag.is_some_and(|(_, v)| *v),
                }
            })
            .collect();
        Layer {
            worktree_path_template: self.worktree_path_template.clone(),
            default_link_mode: self.default_link_mode,
            port_stride: self.port_stride,
            sync_source_mtime: self.sync_source_mtime,
            hydrate: Some(Hydrate::Rules(rules)),
            hooks: self.hooks.clone(),
            resources: self.resources.clone(),
        }
        .serialize(s)
    }
}

/// Local history policy from the trusted user file only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HistoryPrefs {
    pub enabled: bool,
    pub retention_days: u32,
    pub max_bytes: u64,
    pub max_save_bytes: u64,
    pub max_delete_binary_bytes: u64,
    pub binary_quota_percent: u8,
    pub include_gitignored: bool,
}

impl Default for HistoryPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 30,
            max_bytes: 1_073_741_824,
            max_save_bytes: 10 * 1024 * 1024,
            max_delete_binary_bytes: 10 * 1024 * 1024,
            binary_quota_percent: 25,
            include_gitignored: false,
        }
    }
}

impl HistoryPrefs {
    fn validate(&self, path: &std::path::Path) -> WtResult<()> {
        let requirement = if self.retention_days == 0 {
            "retention_days must be at least 1"
        } else if self.max_bytes < 1_048_576 {
            "max_bytes must be at least 1048576"
        } else if self.max_save_bytes < 1024 {
            "max_save_bytes must be at least 1024"
        } else if self.binary_quota_percent > 100 {
            "binary_quota_percent must not exceed 100"
        } else {
            return Ok(());
        };
        Err(WtError::ConfigParse {
            path: path.to_owned(),
            message: format!("history.{requirement}"),
        })
    }
}

/// Preferences from the trusted user file only.
/// ```
/// use vibe_wt::config::UserPrefs;
/// assert_eq!(UserPrefs::default().trash_retention_secs,86400);
/// ```
#[derive(Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct UserPrefs {
    pub history: HistoryPrefs,
    pub lifetime_default: String,
    pub lifetime_auto_prune: bool,
    pub lifetime_sleep_after_secs: Option<u64>,
    /// Time to keep removed worktrees.
    pub undo_history_secs: u64,
    pub trash_retention_secs: u64,
    /// Explicit user timestamp preference, before repository overrides.
    pub sync_source_mtime: Option<SyncSourceMtime>,
    pub net_https_proxy: Option<String>,
    pub net_ca_bundle: Option<std::path::PathBuf>,
}
impl std::fmt::Debug for UserPrefs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserPrefs")
            .field("history", &self.history)
            .field("lifetime_default", &self.lifetime_default)
            .field("lifetime_auto_prune", &self.lifetime_auto_prune)
            .field("lifetime_sleep_after_secs", &self.lifetime_sleep_after_secs)
            .field("undo_history_secs", &self.undo_history_secs)
            .field("trash_retention_secs", &self.trash_retention_secs)
            .field("sync_source_mtime", &self.sync_source_mtime)
            .field(
                "net_https_proxy",
                &self
                    .net_https_proxy
                    .as_deref()
                    .map(crate::forge::redact_proxy_url),
            )
            .field("net_ca_bundle", &self.net_ca_bundle)
            .finish()
    }
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            history: HistoryPrefs::default(),
            undo_history_secs: crate::ops_journal::DEFAULT_UNDO_HISTORY_SECS,
            trash_retention_secs: 86_400,
            lifetime_default: "merged".to_owned(),
            lifetime_auto_prune: false,
            lifetime_sleep_after_secs: None,
            net_https_proxy: None,
            net_ca_bundle: None,

            sync_source_mtime: None,
        }
    }
}

/// Read preferences without consulting a repository.
/// ```
/// use vibe_wt::{env::WtEnv,config::load_user_prefs};
/// assert_eq!(load_user_prefs(&WtEnv::empty()).unwrap().sync_source_mtime,None);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn load_user_prefs(env: &WtEnv) -> WtResult<UserPrefs> {
    #[derive(Deserialize)]
    struct Undo {
        history: Option<String>,
    }
    #[derive(Deserialize)]
    struct Trash {
        retention: Option<String>,
    }
    #[derive(Deserialize)]
    struct Net {
        https_proxy: Option<String>,
        ca_bundle: Option<std::path::PathBuf>,
    }
    #[derive(Deserialize)]
    struct Lifetime {
        default: Option<String>,
        auto_prune: Option<bool>,
        sleep_after: Option<String>,
    }
    #[derive(Deserialize)]
    struct UserDoc {
        #[serde(default)]
        history: HistoryPrefs,
        lifetime: Option<Lifetime>,
        net: Option<Net>,
        trash: Option<Trash>,
        undo: Option<Undo>,
        #[serde(flatten)]
        layer: WtConfigLayer,
    }
    let mut prefs = UserPrefs::default();
    if let Some(path) = env.user_config_path()
        && let Some(doc) = read_optional::<UserDoc>(&path)?
    {
        doc.history.validate(&path)?;
        prefs.history = doc.history;
        if let Some(lt) = doc.lifetime {
            let duration = |field: &str, value: &str| {
                crate::ops_remove::parse_duration_secs(value.trim())
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| WtError::ConfigParse {
                        path: path.clone(),
                        message: format!("invalid lifetime.{field}: {value:?}"),
                    })
            };
            if let Some(raw) = lt.default {
                let value = raw.trim();
                if !matches!(value, "merged" | "agent-exit" | "pr-closed" | "manual") {
                    duration("default", value)?;
                }
                prefs.lifetime_default = value.into();
            }
            prefs.lifetime_auto_prune = lt.auto_prune.unwrap_or(false);
            prefs.lifetime_sleep_after_secs = lt
                .sleep_after
                .map(|raw| duration("sleep_after", &raw))
                .transpose()?;
        }
        if let Some(net) = doc.net {
            prefs.net_https_proxy = net
                .https_proxy
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            prefs.net_ca_bundle = net.ca_bundle.filter(|p| !p.as_os_str().is_empty());
        }
        prefs.sync_source_mtime = doc.layer.sync_source_mtime;
        if let Some(raw) = doc.trash.and_then(|t| t.retention) {
            prefs.trash_retention_secs =
                crate::ops_remove::parse_duration_secs(&raw).map_err(|e| WtError::ConfigParse {
                    path: path.clone(),
                    message: e.to_string(),
                })?;
        }
        if let Some(raw) = doc.undo.and_then(|u| u.history) {
            prefs.undo_history_secs =
                crate::ops_remove::parse_duration_secs(&raw).map_err(|e| WtError::ConfigParse {
                    path,
                    message: e.to_string(),
                })?;
        }
    }
    Ok(prefs)
}

#[cfg(test)]
mod history_tests {
    use super::*;

    fn load(doc: &str) -> WtResult<HistoryPrefs> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, doc).unwrap();
        let mut env = WtEnv::empty();
        env.config_path = Some(path);
        Ok(load_user_prefs(&env)?.history)
    }

    #[test]
    fn defaults_and_partial_override() {
        let defaults = HistoryPrefs {
            enabled: true,
            retention_days: 30,
            max_bytes: 1 << 30,
            max_save_bytes: 10_485_760,
            max_delete_binary_bytes: 10_485_760,
            binary_quota_percent: 25,
            include_gitignored: false,
        };
        assert_eq!(load_user_prefs(&WtEnv::empty()).unwrap().history, defaults);
        assert_eq!(load("[undo]\nhistory = \"1d\"").unwrap(), defaults);
        assert_eq!(
            load("[history]\nenabled = false").unwrap(),
            HistoryPrefs {
                enabled: false,
                ..defaults
            }
        );
    }

    #[test]
    fn all_overrides_at_valid_boundaries() {
        let prefs = load(
            "[history]
            enabled = false
            retention_days = 1
            max_bytes = 1048576
            max_save_bytes = 1024
            max_delete_binary_bytes = 0
            binary_quota_percent = 100
            include_gitignored = true",
        )
        .unwrap();
        assert_eq!(
            prefs,
            HistoryPrefs {
                enabled: false,
                retention_days: 1,
                max_bytes: 1_048_576,
                max_save_bytes: 1024,
                max_delete_binary_bytes: 0,
                binary_quota_percent: 100,
                include_gitignored: true,
            }
        );
    }

    #[test]
    fn refuse_invalid_limits() {
        for entry in [
            "retention_days = 0",
            "max_bytes = 1048575",
            "max_save_bytes = 1023",
            "binary_quota_percent = 101",
            "max_delete_binary_bytes = -1",
            "enabled = 1",
        ] {
            assert!(
                matches!(
                    load(&format!("[history]\n{entry}")),
                    Err(WtError::ConfigParse { .. })
                ),
                "{entry}"
            );
        }
    }
}
