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

/// Publish complete, checkout-specific bytes; concurrent readers never see a partial lane.
fn write_lane(source_root: &Path, target_dir: &Path) -> Result<(PathBuf, String)> {
    use std::io::Write;
    use vibe_safefs::{ChildKind, Project};
    let key = vibe_workspace::user_project::stealth::checkout_key(target_dir)?;
    let project = Project::open(source_root)?;
    let relative = vibe_core::layout::current_boot_dir().join("local");
    let parts = relative
        .iter()
        .map(|p| p.to_str().context("invalid boot path"))
        .collect::<Result<Vec<_>>>()?;
    let local = project.dir(&parts, true)?;
    let local_dir = local.path();
    let ignore = ".gitignore";
    match local.child_kind(ignore)? {
        None => {
            let mut temp = tempfile::NamedTempFile::new_in(local_dir)?;
            temp.write_all(LOCAL_GITIGNORE.as_bytes())?;
            if let Err(e) = temp.persist_noclobber(local.join(ignore))
                && e.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
        }
        Some(ChildKind::Regular) => (),
        Some(_) => anyhow::bail!("invalid boot/local/.gitignore"),
    }
    let lane_path = local.join(&format!("STEALTH-BOOT-{key}.md"));
    let body = render_stealth_redirect(source_root, Some(target_dir));
    let mut temp = tempfile::NamedTempFile::new_in(local_dir)?;
    temp.write_all(body.as_bytes())?;
    temp.persist(&lane_path)?;
    Ok((lane_path, body))
}

fn launch_native_selection<T>(
    lane_path: &Path,
    before_launch: impl FnOnce() -> Result<()>,
    launch: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    before_launch()?;
    launch(lane_path)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn deliver(
    launcher: &super::launchers::Launcher,
    source_root: &Path,
    target_dir: &Path,
    native_selection: Option<super::super::native::hermes_selected::Selection>,
    selected: &super::prompt::Selected,
    carrier: AgyCarrierMode,
    settings: &Path,
    rest: &[String],
    before_native_launch: impl FnOnce() -> Result<()>,
    exec: impl FnOnce(
        HarnessKind,
        &[String],
        &[vibe_workspace::system_prompt::EnvAssignment],
        &[&str],
    ) -> Result<super::ChildOutcome>,
) -> Result<super::ChildOutcome> {
    let (lane_path, lane_bytes) = write_lane(source_root, target_dir)?;
    if let Some(selection) = native_selection {
        return launch_native_selection(&lane_path, before_native_launch, |p| {
            selection.launch(Some(p))
        });
    }
    if matches!(launcher.kind, HarnessKind::Pi | HarnessKind::Hermes) {
        let (program, standing) = launcher
            .command
            .split_first()
            .context("empty native Pi launcher")?;
        let program = super::super::program::locate(program)?;
        let mut arguments = standing.to_vec();
        arguments.extend_from_slice(rest);
        let prepared = if launcher.kind == HarnessKind::Hermes {
            super::super::native::prepare_hermes(
                settings, &program, &lane_path, target_dir, &arguments,
            )?
        } else {
            super::super::native::prepare_pi(
                settings, &program, &lane_path, target_dir, &arguments,
            )?
        };
        return exec(launcher.kind, &prepared.command, &[], &[]);
    }
    let node_id = selected
        .manifest
        .consumer_node()
        .map(|n| n.name.to_owned())
        .unwrap_or_else(|| selected.node_rel.clone());
    let (composed, agy) = compose_flags(
        launcher.kind,
        &node_id,
        &lane_path,
        &lane_bytes,
        carrier,
        settings,
    )?;
    if let Some(profile) = &composed.profile {
        super::write_profile(profile)?;
    }
    let mut command: Vec<String> = launcher.command.clone();
    command.extend(composed.flags.iter().cloned());
    command.extend(rest.iter().cloned());
    if let Some((plan, bytes)) = agy {
        vibe_workspace::system_prompt::agy::materialize_agy_carrier(
            &plan,
            &agent_path(settings.into()),
            &bytes,
        )?;
    }
    let scrub = if composed.env.is_empty() {
        super::scrub(launcher.kind)
    } else {
        Vec::new()
    };
    exec(launcher.kind, &command, &composed.env, &scrub)
}

/// Compose launch flags for delivering the checkout-specific lane through the harness's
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    #[test]
    fn native_hook_follows_lane_publication_and_precedes_launch() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("source");
        let target = tmp.path().join("target");
        fs::create_dir(&source)?;
        fs::create_dir(&target)?;
        let (lane, _) = write_lane(&source, &target)?;
        let calls = Cell::new(0);
        launch_native_selection(
            &lane,
            || {
                assert!(lane.is_file());
                assert!(
                    lane.file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .starts_with("STEALTH-BOOT-")
                );
                calls.set(calls.get() + 1);
                Ok(())
            },
            |p| {
                assert_eq!(calls.get(), 1);
                assert_eq!(p, lane);
                calls.set(2);
                Ok(())
            },
        )?;
        assert_eq!(calls.get(), 2);
        let launched = Cell::new(false);
        let result = launch_native_selection(
            &lane,
            || anyhow::bail!("baseline refused"),
            |_| {
                launched.set(true);
                Ok(())
            },
        );
        assert!(result.is_err());
        assert!(!launched.get());
        Ok(())
    }

    #[test]
    fn non_native_delivery_executes_once_after_lane_publication() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("source");
        let target = tmp.path().join("target");
        fs::create_dir(&source)?;
        fs::create_dir(&target)?;
        fs::write(
            source.join("vibe.toml"),
            "[project]\nname=\"test\"\nversion=\"0.1.0\"\n",
        )?;
        let selected = super::super::prompt::select(&source, None)?;
        let launcher = super::super::launchers::Launcher {
            name: "probe".into(),
            kind: HarnessKind::Claude,
            command: vec!["probe".into()],
            config_dir: Default::default(),
            harness_version: Default::default(),
            source: Default::default(),
        };
        let calls = Cell::new(0);
        let out = deliver(
            &launcher,
            &source,
            &target,
            None,
            &selected,
            AgyCarrierMode::default(),
            tmp.path(),
            &[],
            || panic!("native hook on exec route"),
            |_, _, _, _| {
                let local = source
                    .join(vibe_core::layout::current_boot_dir())
                    .join("local");
                assert!(fs::read_dir(local)?.any(|e| {
                    e.unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with("STEALTH-BOOT-")
                }));
                calls.set(calls.get() + 1);
                Ok(super::super::ChildOutcome::from_code(0))
            },
        )?;
        assert_eq!(out.code, 0);
        assert_eq!(calls.get(), 1);
        Ok(())
    }
}
