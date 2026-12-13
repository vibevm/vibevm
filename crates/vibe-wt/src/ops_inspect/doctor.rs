//! Diagnose the local filesystem, prospective hydration and VibeVM store placement.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{
    RepoContext, ResolvedConfig, WtEnv, WtError, WtResult,
    display::safe_text,
    hydrate::{discover_worktreeinclude_entries, resolve_rule_mode},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};
use vibe_reflink::{LinkMode, filesystem_name, probe_reflink_support, same_volume, volume_id};

#[derive(Serialize)]
pub(crate) struct DoctorReport {
    network: crate::forge::NetRouteSummary,
    repo_root: PathBuf,
    filesystem: String,
    volume_id: u64,
    reflink_supported: bool,
    hydration: Vec<Rule>,
    storage: Option<Storage>,
    recommendations: Vec<String>,
}

#[derive(Serialize)]
struct Rule {
    path: PathBuf,
    example: bool,
    configured_mode: LinkMode,
    effective_mode: &'static str,
    saves_space: bool,
}

fn effective(mode: LinkMode, cow: bool) -> (&'static str, bool) {
    match mode {
        LinkMode::Reflink | LinkMode::Auto if cow => ("reflink (CoW)", true),
        LinkMode::Auto | LinkMode::Copy => ("copy (full copy)", false),
        LinkMode::Reflink => ("reflink (unsupported; would fail)", false),
        LinkMode::Hardlink => ("hardlink (shared files)", true),
        LinkMode::Symlink => ("symlink (shared path)", true),
    }
}

pub(crate) fn run_doctor(cwd: &Path, env: &WtEnv) -> WtResult<DoctorReport> {
    let repo = RepoContext::discover(cwd)?;
    let root = repo.worktree_root.as_deref().unwrap_or(&repo.repo_root);
    let cfg = ResolvedConfig::load(
        &repo,
        repo.worktree_root.as_deref(),
        env,
        &Default::default(),
    )?;
    let filesystem = filesystem_name(root).map_err(|e| WtError::io(root, e))?;
    let cow = match probe_reflink_support(root) {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            ) && same_volume(root, &repo.git_common_dir)? =>
        {
            probe_reflink_support(&repo.git_common_dir)
                .map_err(|e| WtError::io(&repo.git_common_dir, e))?
        }
        result => result.map_err(|e| WtError::io(root, e))?,
    };
    let mut paths: BTreeSet<_> = cfg.hydrate.iter().map(|r| PathBuf::from(&r.path)).collect();
    if repo.worktree_root.is_some() {
        let nested = repo
            .list_worktrees()?
            .into_iter()
            .map(|w| w.path)
            .collect::<Vec<_>>();
        paths.extend(discover_worktreeinclude_entries(&repo, root, &nested)?);
    }
    let example = paths.is_empty();
    if example {
        paths.insert("target/".into());
    }
    let hydration = paths
        .into_iter()
        .map(|path| {
            let configured_mode = resolve_rule_mode(&path, &cfg.hydrate, cfg.default_link_mode);
            let (effective_mode, saves_space) = effective(configured_mode, cow);
            Rule {
                path,
                example,
                configured_mode,
                effective_mode,
                saves_space,
            }
        })
        .collect::<Vec<_>>();
    let storage = storage_report(root, env, cow)?;
    let recommendations = recommendations(&filesystem, cow, &hydration, storage.as_ref());
    let prefs = crate::config::load_user_prefs(env)?;
    Ok(DoctorReport {
        network: crate::forge::resolve_net_route(env, &prefs, env.offline),
        repo_root: root.to_owned(),
        filesystem,
        volume_id: volume_id(root)?.raw(),
        reflink_supported: cow,
        hydration,
        storage,
        recommendations,
    })
}

#[derive(Default, Deserialize)]
struct Libraries {
    // VibeVM writes [[library]]. Also recognize the plural diagnostic input.
    #[serde(default, rename = "library", alias = "libraries")]
    libraries: Vec<Library>,
}
fn select_library(
    libraries: &[Library],
    default: &Path,
    on_volume: impl Fn(&Path) -> bool,
) -> Library {
    libraries
        .iter()
        .find(|l| l.path.is_absolute() && on_volume(&l.path))
        .cloned()
        .unwrap_or_else(|| Library {
            id: "default".into(),
            path: default.to_owned(),
        })
}

#[derive(Clone, Deserialize)]
struct Library {
    id: String,
    path: PathBuf,
}

#[derive(Serialize)]
pub(crate) struct Storage {
    library_id: String,
    library_path: PathBuf,
    filesystem: String,
    pub(crate) same_volume: bool,
    effective_mode: &'static str,
    warning: Option<String>,
}

pub(crate) fn storage_report(root: &Path, env: &WtEnv, cow: bool) -> WtResult<Option<Storage>> {
    let Some(settings) = &env.vibe_settings else {
        return Ok(None);
    };
    let config_file = settings.join("storage.toml");
    let config: Libraries = match fs::read_to_string(&config_file) {
        Ok(data) => toml::from_str(&data).map_err(|e| WtError::ConfigParse {
            path: config_file.clone(),
            message: e.to_string(),
        })?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Libraries::default(),
        Err(e) => return Err(WtError::io(config_file, e)),
    };
    let mut default_path = settings.join("opt");
    if !default_path.exists() {
        default_path = settings.clone();
    }
    let selected = select_library(&config.libraries, &default_path, |p| {
        same_volume(root, p).unwrap_or(false)
    });
    let same_volume = same_volume(root, &selected.path)?;
    let existing = selected
        .path
        .ancestors()
        .find(|a| a.exists())
        .unwrap_or(&selected.path);
    let filesystem = filesystem_name(existing).map_err(|e| WtError::io(existing, e))?;
    let warning = (!same_volume).then(|| {
        let mut sibling = root.parent().unwrap_or(root).join("vibe-library");
        if !vibe_reflink::same_volume(root,&sibling).unwrap_or(false) { sibling = root.join(".vibe-library"); }
        format!("vibedeps cannot use reflink or hardlink across volumes. Add a same-volume library to {}:\n[[library]]\nid = \"worktrees\"\npath = {}", safe_text(&config_file.to_string_lossy()), toml::Value::String(sibling.to_string_lossy().into_owned()))
    });
    Ok(Some(Storage {
        library_id: selected.id,
        library_path: selected.path,
        filesystem,
        same_volume,
        effective_mode: if !same_volume {
            "copy (full copy)"
        } else if cow {
            "reflink (CoW)"
        } else {
            "hardlink (read-only CAS)"
        },
        warning,
    }))
}

fn recommendations(
    filesystem: &str,
    cow: bool,
    rules: &[Rule],
    storage: Option<&Storage>,
) -> Vec<String> {
    let mut tips = Vec::new();
    if !cow {
        let fs = if cfg!(windows) {
            "a Windows Dev Drive (ReFS)"
        } else if cfg!(target_os = "macos") {
            "APFS"
        } else {
            "XFS (reflink=1) or Btrfs"
        };
        tips.push(format!(
            "For CoW on mutable build directories such as target/, use {fs}."
        ));
        if storage.is_some_and(|s| s.same_volume) {
            tips.push(
                "VibeVM packages already share space via read-only hardlinks on this volume."
                    .into(),
            );
        }
        tips.push(if cfg!(windows) { "For immutable directories, use hardlink or symlink (an unprivileged NTFS junction)." } else { "For immutable directories, use hardlink or symlink." }.into());
    } else if storage.is_some_and(|s| s.same_volume) {
        tips.push(if rules.iter().all(|r| matches!(r.configured_mode,LinkMode::Reflink | LinkMode::Auto)) { "Copy-on-write cloning is active for both build artifacts and VibeVM packages." } else { "Copy-on-write cloning is available for build artifacts and VibeVM packages; explicit hydration modes take precedence." }.into());
    }
    if filesystem == "zfs" {
        if cow {
            tips.push("On Linux, OpenZFS 2.2.7+ supports FICLONE with feature@block_cloning enabled. Without FIEMAP, `vwt df` counts allocated blocks (st_blocks) and may count cloned blocks more than once. Use `zpool get bclonesaved <pool>` for pool-wide savings.".into());
        } else {
            tips.push("For CoW on Linux with OpenZFS 2.2.7+, check `zpool get feature@block_cloning <pool>`.".into());
        }
    }
    if let Some(warning) = storage.and_then(|s| s.warning.as_ref()) {
        tips.push(format!(
            "{warning}\nAlternatively, use --link-mode symlink for immutable packages."
        ));
    }
    tips
}

impl DoctorReport {
    pub(crate) fn human(&self) -> String {
        let mut out = format!(
            "Worktree doctor\n\nRepository  {}\nFilesystem  {} (volume {})\nReflink     {}\n\nHydration on this volume\n",
            safe_text(&self.repo_root.to_string_lossy()),
            safe_text(&self.filesystem),
            self.volume_id,
            if self.reflink_supported {
                "supported"
            } else {
                "not supported"
            }
        );
        for r in &self.hydration {
            let _ = writeln!(
                out,
                "  {}{}: {} -> {}",
                safe_text(&r.path.to_string_lossy()),
                if r.example { " (example)" } else { "" },
                r.configured_mode,
                r.effective_mode
            );
        }
        out.push_str("\nVibeVM package storage\n");
        if let Some(s) = &self.storage {
            let _ = writeln!(
                out,
                "  {}: {}\n  {}, {} volume -> {}",
                safe_text(&s.library_id),
                safe_text(&s.library_path.to_string_lossy()),
                safe_text(&s.filesystem),
                if s.same_volume { "same" } else { "different" },
                s.effective_mode
            );
        } else {
            out.push_str("  No settings directory configured.\n");
        }
        let net = &self.network;
        out.push_str("\nNetwork route\n");
        out.push_str(if net.offline {
            "  Mode        offline (remote requests disabled)\n"
        } else if net.http_enabled {
            "  HTTP        enabled (standalone TLS)\n"
        } else {
            "  HTTP        disabled\n"
        });
        let proxy = match &net.proxy_url_redacted {
            Some(url) => format!("{} ({})", safe_text(url), safe_text(&net.proxy_source)),
            None => safe_text(&net.proxy_source).to_string(),
        };
        let _ = writeln!(
            out,
            "  Proxy       {proxy}{}",
            if net.no_proxy_active {
                "; NO_PROXY active"
            } else {
                ""
            }
        );
        out.push_str("  TLS trust   system roots");
        if let Some(path) = &net.ca_bundle {
            let _ = write!(
                out,
                " + {} ({})",
                safe_text(&path.to_string_lossy()),
                safe_text(&net.ca_source)
            );
        }
        let clis = if net.available_forge_clis.is_empty() {
            "none on PATH".to_owned()
        } else {
            net.available_forge_clis.join(", ")
        };
        let _ = writeln!(
            out,
            "\n  Forge CLIs  {}\n  Note        {}",
            safe_text(&clis),
            safe_text(&net.external_tools_note)
        );
        if !self.recommendations.is_empty() {
            out.push_str("\nRecommendations\n");
        }
        for tip in &self.recommendations {
            let _ = writeln!(out, "  {tip}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefer_first_matching_library_or_default() {
        let tmp = tempfile::tempdir().unwrap();
        let library = |id: &str| Library {
            id: id.into(),
            path: tmp.path().join(id),
        };
        let libs = [
            library("off-volume"),
            library("local"),
            library("also-local"),
        ];
        let default = tmp.path().join("opt");
        assert_eq!(
            select_library(&libs, &default, |p| p != libs[0].path).id,
            "local"
        );
        assert_eq!(select_library(&libs, &default, |_| false).path, default);
    }

    #[test]
    fn strict_clone_does_not_predict_copy_and_explicit_modes_override_cow() {
        assert_eq!(
            effective(LinkMode::Reflink, false),
            ("reflink (unsupported; would fail)", false)
        );
        let r = Rule {
            path: "target/".into(),
            example: false,
            configured_mode: LinkMode::Copy,
            effective_mode: "copy (full copy)",
            saves_space: false,
        };
        let store = Storage {
            library_id: "default".into(),
            library_path: "opt".into(),
            filesystem: "test".into(),
            same_volume: true,
            effective_mode: "reflink (CoW)",
            warning: None,
        };
        assert!(
            recommendations("xfs", true, &[r], Some(&store))[0]
                .contains("explicit hydration modes")
        );
        for filesystem in ["ext4", "NTFS"] {
            let tips = recommendations(filesystem, false, &[], Some(&store));
            assert!(tips.iter().any(|tip| tip.contains("read-only hardlinks")));
            assert!(tips.iter().any(|tip| tip.contains("target/")));
        }
        let zfs = recommendations("zfs", true, &[], None);
        assert!(
            zfs.iter()
                .any(|tip| tip.contains("FICLONE") && tip.contains("zpool get bclonesaved"))
        );
    }
}
