//! Required bundle members and their exact Cargo compiler artifacts.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use vibe_publish::DistributionComponentName;

pub(super) const COMPONENTS: [DistributionComponentName; 6] = [
    DistributionComponentName::Vibe,
    DistributionComponentName::VibeIndex,
    DistributionComponentName::VibeAppProxy,
    DistributionComponentName::Vwt,
    DistributionComponentName::Jsonslug,
    DistributionComponentName::Vibemux,
];

#[derive(Deserialize)]
struct CargoMessage {
    reason: String,
    #[serde(default)]
    target: Option<CargoTarget>,
    #[serde(default)]
    executable: Option<PathBuf>,
}

#[derive(Deserialize)]
struct CargoTarget {
    name: String,
    kind: Vec<String>,
}

pub(in crate::dist) fn select_binaries(stdout: &[u8]) -> Result<BTreeMap<String, PathBuf>> {
    let mut selected = BTreeMap::new();
    for line in stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let Ok(message) = serde_json::from_slice::<CargoMessage>(line) else {
            continue;
        };
        if message.reason != "compiler-artifact" {
            continue;
        }
        let Some(target) = message.target else {
            continue;
        };
        let Some(executable) = message.executable else {
            continue;
        };
        if !target.kind.iter().any(|kind| kind == "bin")
            || !(target.name == "vibe-installer"
                || COMPONENTS.iter().any(|name| name.as_str() == target.name))
        {
            continue;
        }
        if let Some(previous) = selected.insert(target.name.clone(), executable.clone())
            && previous != executable
        {
            bail!(
                "Cargo reported two executable paths for `{}`: `{}` and `{}`",
                target.name,
                previous.display(),
                executable.display()
            );
        }
    }
    for required in COMPONENTS.iter().map(DistributionComponentName::as_str) {
        let path = selected
            .get(required)
            .with_context(|| format!("Cargo emitted no compiler-artifact for `{required}`"))?;
        if !path.is_file() {
            bail!(
                "Cargo reported `{required}` at `{}`, but no file exists there",
                path.display()
            );
        }
    }
    Ok(selected)
}
