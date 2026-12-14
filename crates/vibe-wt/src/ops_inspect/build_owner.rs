//! Passive Cargo target and installed compiler evidence.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use crate::{WtEnv, git::canonicalize_with_parents as canon};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
};
use vibe_reflink::is_symlink_or_junction as linked;

/// How the selected build directory was located.
/// ```
/// assert_eq!(vibe_wt::ops_inspect::BuildOwnerKind::Mbx.as_str(),"mbx");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum BuildOwnerKind {
    None,
    LocalDir,
    ExternalSymlink,
    Mbx,
    CargoTargetDir,
}
impl BuildOwnerKind {
    /// Stable wire spelling.
    /// ```
    /// assert_eq!(vibe_wt::ops_inspect::BuildOwnerKind::LocalDir.as_str(),"local-dir");
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::LocalDir => "local-dir",
            Self::ExternalSymlink => "external-symlink",
            Self::Mbx => "mbx",
            Self::CargoTargetDir => "cargo-target-dir",
        }
    }
    pub(super) fn rank(self) -> u8 {
        match self {
            Self::Mbx => 3,
            Self::ExternalSymlink => 2,
            Self::CargoTargetDir => 1,
            _ => 0,
        }
    }
}
/// Build evidence without executing the toolchain.
/// ```
/// let _:Option<vibe_wt::ops_inspect::BuildOwnerSummary>=None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct BuildOwnerSummary {
    pub kind: BuildOwnerKind,
    pub target_path: Option<PathBuf>,
    pub is_external: bool,
    pub wrapper: Option<String>,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_config_path: Option<PathBuf>,
    pub hydration_note: Option<String>,
}
fn read(path: &Path, kib: u64) -> Option<String> {
    let m = fs::symlink_metadata(path).ok()?;
    let limit = kib * 1024;
    if !m.is_file() || linked(&m) || m.len() > limit {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() as u64 <= limit).then_some(s)
}
fn config(path: &Path) -> Option<toml::Value> {
    toml::from_str(&read(path, 64)?).ok()
}
fn missing(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err_and(|e| e.kind() == ErrorKind::NotFound)
}
/// Resolve environment and project overrides before inspecting the default target.
/// ```
/// let _ = vibe_wt::ops_inspect::detect_build_owner_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn detect_build_owner_readonly(worktree_root: &Path, env: &WtEnv) -> BuildOwnerSummary {
    use BuildOwnerKind as K;
    let root = canon(worktree_root);
    let mut cfg = root.join(".cargo/config.toml");
    if missing(&cfg) {
        cfg.set_file_name("config");
    }
    let doc = config(&cfg);
    let setting = |key: &str| doc.as_ref()?.get("build")?.get(key)?.as_str();
    let wrapper = (env.sccache_dir.is_some()
        || [env.rustc_wrapper.as_deref(), setting("rustc-wrapper")]
            .into_iter()
            .flatten()
            .any(|w| w.to_ascii_lowercase().contains("sccache")))
    .then(|| "sccache".into());
    let override_dir = env.mbx_root.as_deref().or(env.cargo_target_dir.as_deref());
    let target = root.join("target");
    let mut source_config_path = None;
    let mbx = |p: &Path| p.iter().any(|s| s.eq_ignore_ascii_case("mbx"));
    let (kind, target_path) =
        if let Some(dir) = override_dir.or_else(|| setting("target-dir").map(Path::new)) {
            if override_dir.is_none() {
                source_config_path = Some(cfg);
            }
            let p = canon(&root.join(dir));
            let k = if p.starts_with(&root) {
                K::LocalDir
            } else if env.mbx_root.is_some() || mbx(&p) {
                K::Mbx
            } else {
                K::CargoTargetDir
            };
            (k, Some(p))
        } else {
            match fs::symlink_metadata(&target) {
                Ok(m) if linked(&m) => match fs::read_link(&target) {
                    Ok(raw) => {
                        let p = canon(&root.join(raw));
                        let k = if mbx(&p) {
                            K::Mbx
                        } else if p.starts_with(&root) {
                            K::LocalDir
                        } else {
                            K::ExternalSymlink
                        };
                        (k, Some(p))
                    }
                    Err(_) => (K::None, None),
                },
                Ok(m) if m.is_dir() => (K::LocalDir, Some(target)),
                _ => (K::None, None),
            }
        };
    let is_external = kind.rank() > 0;
    BuildOwnerSummary{kind,target_path,is_external,wrapper,label:kind.as_str().into(),source_config_path,hydration_note:is_external.then(||"external build directory; verify multiple worktrees do not share this target concurrently".into())}
}
fn normalize_rustc_release_token(raw: &str) -> Option<String> {
    let line = raw.lines().next()?.trim_ascii();
    let t = line
        .strip_prefix("rustc ")
        .unwrap_or(line)
        .split_ascii_whitespace()
        .next()?;
    (t.as_bytes().first()?.is_ascii_digit()
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b)))
    .then(|| t.to_owned())
}
fn channel(root: &Path, home: &Path, env: &WtEnv) -> Option<String> {
    if let Some(s) = &env.rustup_toolchain {
        return Some(s.clone());
    }
    let toml = root.join("rust-toolchain.toml");
    if !missing(&toml) {
        return Some(
            config(&toml)?
                .get("toolchain")?
                .get("channel")?
                .as_str()?
                .into(),
        );
    }
    let plain = root.join("rust-toolchain");
    if !missing(&plain) {
        return Some(read(&plain, 64)?.trim().into());
    }
    let settings = config(&home.join("settings.toml"))?;
    let best = settings
        .get("overrides")
        .and_then(|v| v.as_table())
        .and_then(|t| {
            t.iter()
                .filter(|(p, _)| root.starts_with(p))
                .max_by_key(|(p, _)| p.len())
        })
        .map(|(_, v)| v);
    Some(
        best.or_else(|| settings.get("default_toolchain"))?
            .as_str()?
            .into(),
    )
}
fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}
fn toolchain(home: &Path, c: &str) -> Option<PathBuf> {
    if c.len() > 128
        || !c
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || !matches!(
            Path::new(c).components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        )
    {
        return None;
    }
    let base = home.join("toolchains");
    if !real_dir(&base) {
        return None;
    }
    let prefix = format!("{c}-");
    let mut matches = Vec::new();
    for child in fs::read_dir(&base).ok()? {
        let child = child.ok()?;
        let p = child.path();
        if !real_dir(&p) {
            continue;
        }
        if child.file_name() == c {
            matches = vec![p];
            break;
        }
        if child.file_name().to_string_lossy().starts_with(&prefix) {
            matches.push(p)
        }
    }
    let [p] = matches.as_slice() else { return None };
    let child = p.canonicalize().ok()?;
    child
        .starts_with(base.canonicalize().ok()?)
        .then_some(child)
}
fn active(child: &Path) -> Option<String> {
    let mut p = child.to_owned();
    for segment in ["lib", "rustlib", "multirust-channel-manifest.toml"] {
        p.push(segment);
        if missing(&p) {
            let mut fallback = child.to_owned();
            for part in ["share", "doc", "rust"] {
                fallback.push(part);
                if !real_dir(&fallback) {
                    return None;
                }
            }
            return normalize_rustc_release_token(&read(&fallback.join("VERSION"), 64)?);
        }
        if segment != "multirust-channel-manifest.toml" && !real_dir(&p) {
            return None;
        }
    }
    let doc: toml::Value = toml::from_str(&read(&p, 512)?).ok()?;
    normalize_rustc_release_token(doc.get("pkg")?.get("rustc")?.get("version")?.as_str()?)
}
/// Compare unambiguous release evidence, never running rustc.
/// ```
/// let _ = vibe_wt::ops_inspect::detect_rustc_drift_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn detect_rustc_drift_readonly(
    worktree_root: &Path,
    target_dir: &Path,
    env: &WtEnv,
) -> Option<String> {
    let info: serde_json::Value =
        serde_json::from_str(&read(&target_dir.join(".rustc_info.json"), 256)?).ok()?;
    let mut built = None;
    for raw in info
        .get("outputs")?
        .as_object()?
        .values()
        .filter_map(|v| v.get("stdout")?.as_str())
        .filter(|s| s.starts_with("rustc "))
    {
        let token = normalize_rustc_release_token(raw)?;
        if built.as_ref().is_some_and(|b| b != &token) {
            return None;
        }
        built = Some(token);
    }
    let built = built?;
    let home = env
        .rustup_home
        .clone()
        .or_else(|| Some(env.home.as_ref()?.join(".rustup")))?;
    let active = active(&toolchain(
        &home,
        &channel(&canon(worktree_root), &home, env)?,
    )?)?;
    (built!=active).then(||format!("built with rustc {built}, active toolchain is rustc {active}; run `vwt sleep` to clear stale build cache"))
}
