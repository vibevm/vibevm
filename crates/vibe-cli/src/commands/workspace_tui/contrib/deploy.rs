//! Immutable, preflighted deployment plans. Confirmation is not Write-Gate approval.
mod confirmation;
mod execution;
mod targets;
#[cfg(test)]
mod tests;

use super::super::tui_store::contrib::{MessageMode, PublishSettings, PublishTarget};
use anyhow::{Result, ensure};
pub(in crate::commands::workspace_tui) use confirmation::{DeployConfirmation, DeployDecision};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fmt,
    path::{Path, PathBuf},
};
use vibe_core::manifest::{Manifest, RegistrySection};

#[derive(Clone)]
pub(in crate::commands::workspace_tui) struct DeployRequest {
    pub package_id: String,
    pub directory: PathBuf,
    pub settings: PublishSettings,
    /// Ephemeral editor text: never persisted to contributor settings.
    pub inline_text: String,
}

#[derive(Debug)]
pub(in crate::commands::workspace_tui) struct DeployValidation {
    pub package_id: Option<String>,
    pub message: String,
}
impl fmt::Display for DeployValidation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for DeployValidation {}

#[derive(Clone)]
pub(in crate::commands::workspace_tui) struct DeployPlan {
    pub groups: Vec<DeployGroup>,
    requests: Vec<DeployRequest>,
}

#[derive(Clone)]
pub(in crate::commands::workspace_tui) struct DeployGroup {
    pub label: String,
    pub packages: Vec<DeployPackage>,
    pub min_ms: u64,
    pub max_ms: u64,
    pub new_meta: bool,
    target: targets::Destination,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::commands::workspace_tui) struct DeployPackage {
    pub package_id: String,
    pub coordinate: String,
    pub version: String,
    directory: PathBuf,
    settings: PublishSettings,
    message: Option<String>,
    message_file: Option<PathBuf>,
    image: Option<PathBuf>,
    input_digest: Vec<u8>,
}

impl DeployPlan {
    /// Callers supply only staged requests, with package -> area -> cached-local fallback resolved.
    pub fn build(requests: Vec<DeployRequest>) -> Result<Self, DeployValidation> {
        if requests.is_empty() || requests.len() > 256 {
            return Err(invalid(
                None,
                "Stage between 1 and 256 packages before deploying",
            ));
        }
        let mut groups: Vec<DeployGroup> = Vec::new();
        let mut ids = HashSet::new();
        for request in &requests {
            let id = Some(request.package_id.clone());
            if !ids.insert(&request.package_id) {
                return Err(invalid(id, "A package was selected more than once"));
            }
            let mut selected = request.settings.targets.clone();
            if selected.is_empty() && !request.settings.target_alias.trim().is_empty() {
                selected.push(PublishTarget::Spot {
                    alias: request.settings.target_alias.clone(),
                });
            }
            if selected.is_empty() {
                return Err(invalid(
                    id,
                    "No publish target. Press [e] to configure this package",
                ));
            }
            let package = prepare(request).map_err(|_| invalid(id.clone(),
                "Package or publish inputs are invalid; check vibe.toml, cover, message and delay settings"))?;
            let mut seen = Vec::new();
            for choice in selected {
                if seen.contains(&choice) {
                    continue;
                }
                seen.push(choice.clone());
                let target = targets::resolve(&choice, &package.directory)
                    .map_err(|message| invalid(id.clone(), message))?;
                if target.is_spot()
                    && let Some(image) = &package.image
                {
                    let raw = target
                        .registry()
                        .spot
                        .as_ref()
                        .is_some_and(|s| s.carrier.is_some());
                    crate::commands::tg_message::validate_image_file(image, raw).map_err(|_| {
                        invalid(id.clone(), "Cover is invalid for this Spot destination")
                    })?;
                }
                if !target.is_spot() && spot_options(&request.settings, &request.inline_text) {
                    return Err(invalid(
                        id,
                        "Cover, captions, ZIP, new META and delete-old require a Spot target",
                    ));
                }
                if let Some(group) = groups.iter_mut().find(|g| g.target == target) {
                    if target.is_spot()
                        && (group.min_ms != request.settings.min_ms
                            || group.max_ms != request.settings.max_ms
                            || group.new_meta != request.settings.new_meta)
                    {
                        return Err(invalid(
                            id,
                            "Packages for one Spot target must share delay bounds and new-META policy",
                        ));
                    }
                    if group
                        .packages
                        .iter()
                        .any(|p| p.coordinate == package.coordinate && p.version == package.version)
                    {
                        return Err(invalid(
                            id,
                            "The same package coordinate/version would be sent twice to one target",
                        ));
                    }
                    group.packages.push(package.clone());
                } else {
                    groups.push(DeployGroup {
                        label: target.label(),
                        target,
                        packages: vec![package.clone()],
                        min_ms: request.settings.min_ms,
                        max_ms: request.settings.max_ms,
                        new_meta: request.settings.new_meta,
                    });
                }
            }
        }
        Ok(Self { groups, requests })
    }

    pub fn meta_updates(&self) -> usize {
        self.groups.iter().filter(|g| g.target.is_spot()).count()
    }

    pub fn package_count(&self) -> usize {
        self.requests.len()
    }

    /// Rebuild the whole plan before the first dispatch, including destination bindings.
    pub fn revalidate(&self) -> Result<()> {
        let fresh = Self::build(self.requests.clone())?;
        ensure!(
            fresh.groups.len() == self.groups.len(),
            "Deployment changed; confirm a new plan"
        );
        for (old, new) in self.groups.iter().zip(&fresh.groups) {
            ensure!(
                old.target == new.target
                    && old.packages == new.packages
                    && old.min_ms == new.min_ms
                    && old.max_ms == new.max_ms
                    && old.new_meta == new.new_meta,
                "Deployment changed; confirm a new plan"
            );
        }
        Ok(())
    }

    pub(in crate::commands::workspace_tui) fn run_task(
        self,
        root: &Path,
        offline: bool,
        context: &mut dyn FnMut() -> crate::output::Context,
    ) -> Result<()> {
        execution::run(self, root, offline, context)
    }
}

fn invalid(package_id: Option<String>, message: impl Into<String>) -> DeployValidation {
    DeployValidation {
        package_id,
        message: message.into(),
    }
}

fn spot_options(settings: &PublishSettings, text: &str) -> bool {
    settings.zip
        || settings.delete_old
        || settings.new_meta
        || !settings.image.is_empty()
        || !text.is_empty()
        || (settings.message_source == MessageMode::File && !settings.message_file.is_empty())
}

fn prepare(request: &DeployRequest) -> Result<DeployPackage> {
    let settings = &request.settings;
    ensure!(
        !settings.delete_old || settings.replace,
        "delete-old requires replace"
    );
    ensure!(
        settings.min_ms <= settings.max_ms && settings.max_ms <= 60_000,
        "The batch backend supports ordered delay bounds up to 60000 ms"
    );
    let directory = request.directory.canonicalize()?;
    let manifest_bytes = std::fs::read(directory.join("vibe.toml"))?;
    let manifest = Manifest::read(directory.join("vibe.toml"))?;
    let meta = manifest.require_package()?;
    let mut digest = Sha256::new();
    digest.update(&manifest_bytes);
    let image = input_path(&directory, &settings.image)?;
    if let Some(path) = &image {
        // Both normal cover and raw-thumbnail limits are checked again by the backend.
        digest.update(crate::commands::tg_message::validate_image_file(
            path, false,
        )?);
    }
    let message_file = if settings.message_source == MessageMode::File {
        input_path(&directory, &settings.message_file)?
    } else {
        None
    };
    if settings.message_source == MessageMode::File {
        ensure!(message_file.is_some(), "Select a message file");
    }
    let message = (settings.message_source == MessageMode::Text && !request.inline_text.is_empty())
        .then(|| request.inline_text.clone());
    crate::commands::tg_message::load(message.as_deref(), message_file.as_deref())?;
    if let Some(path) = &message_file {
        digest.update(std::fs::read(path)?);
    }
    Ok(DeployPackage {
        package_id: request.package_id.clone(),
        coordinate: format!("{}/{}", meta.group, meta.name),
        version: meta.version.to_string(),
        directory,
        settings: settings.clone(),
        message,
        message_file,
        image,
        input_digest: digest.finalize().to_vec(),
    })
}

fn input_path(base: &Path, value: &str) -> Result<Option<PathBuf>> {
    if value.is_empty() {
        return Ok(None);
    }
    let path = base.join(value).canonicalize()?;
    ensure!(path.is_file(), "Expected a regular input file");
    Ok(Some(path))
}

impl DeployGroup {
    pub fn batch_manifest(&self) -> serde_json::Value {
        serde_json::json!({"items": self.packages.iter().map(|p| serde_json::json!({
            "package_dir": p.directory, "cover": p.image,
            "message": p.message, "message_file": p.message_file,
            "replace": p.settings.replace, "delete_old": p.settings.delete_old,
            "zip": p.settings.zip
        })).collect::<Vec<_>>()})
    }
}
