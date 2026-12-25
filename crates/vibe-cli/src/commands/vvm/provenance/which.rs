//! Resolve members only inside the selected execution or instance.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-019#provenance");

use super::super::store::{
    INDEX_BINARY_NAME, JSONSLUG_BINARY_NAME, VIBEMUX_BINARY_NAME, VWT_BINARY_NAME,
};
use super::{InstallRecord, RunningIdentity, VersionStore, VvmError, resolve_source_path};
use anyhow::Result;
use std::path::{Path, PathBuf};
use vibe_publish::release_manifest::DistributionComponentName;

pub(super) fn which_resolution(
    store: &VersionStore,
    running: Option<&RunningIdentity>,
    active: Option<&InstallRecord>,
    component: &str,
    cwd: Option<&Path>,
) -> Result<(PathBuf, Option<String>)> {
    if let Some(RunningIdentity::Source(source)) = running {
        let path = match component {
            "vibe" => source.executable.clone(),
            "vibemux" => source.executable.with_file_name(VIBEMUX_BINARY_NAME),
            "jsonslug" => source.executable.with_file_name(JSONSLUG_BINARY_NAME),
            "vwt" => source.executable.with_file_name(VWT_BINARY_NAME),
            "vibe-index" => source.executable.with_file_name(INDEX_BINARY_NAME),
            "source" => source.source.clone(),
            other => return Err(VvmError::UnknownWhich(other.to_string()).into()),
        };
        return Ok((require_member(component, path)?, None));
    }
    let record = match running {
        Some(RunningIdentity::Installed(record)) => Some(record),
        _ => active,
    };
    let selector = record.map(|record| record.selector().to_string());
    let path = match component {
        "vibe" => {
            let record = record.ok_or(VvmError::NoActiveVersion)?;
            store.binary_path(&record.version_id(), record.instance)
        }
        "vibemux" => {
            let record = record.ok_or(VvmError::NoActiveVersion)?;
            store.component_binary_path(
                &record.version_id(),
                record.instance,
                &DistributionComponentName::Vibemux,
            )
        }
        "jsonslug" => {
            let record = record.ok_or(VvmError::NoActiveVersion)?;
            store.component_binary_path(
                &record.version_id(),
                record.instance,
                &DistributionComponentName::Jsonslug,
            )
        }
        "vwt" => {
            let record = record.ok_or(VvmError::NoActiveVersion)?;
            store.vwt_binary_path(&record.version_id(), record.instance)
        }
        "vibe-index" => {
            let record = record.ok_or(VvmError::NoActiveVersion)?;
            store.index_binary_path(&record.version_id(), record.instance)
        }
        "source" => resolve_source_path(store, record, None, cwd).ok_or(VvmError::NoSource)?,
        other => return Err(VvmError::UnknownWhich(other.to_string()).into()),
    };
    Ok((require_member(component, path)?, selector))
}

fn require_member(component: &str, path: PathBuf) -> Result<PathBuf> {
    let present = if component == "source" {
        path.is_dir()
    } else {
        path.is_file()
    };
    if !present {
        return Err(VvmError::MissingWhich {
            component: component.to_string(),
            path: path.display().to_string(),
        }
        .into());
    }
    Ok(path)
}
