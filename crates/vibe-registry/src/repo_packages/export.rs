//! Export through the same private staging and validation path as ordinary packing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use super::invalid;
use crate::{
    RegistryError,
    spot::accounts::SpotStorageLayout,
    vibepkg::{PackedVibepkg, pack_vibepkg, private_stage},
};
use std::path::Path;
use vibe_core::{
    GlobalRegistryConfig, Group,
    manifest::{RegistryType, RepoEntryDecl},
    spot::SpotAccessFile,
};
use vibe_safefs::Project;
#[allow(clippy::too_many_arguments)]
pub fn export_spot_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    repo_alias: &str,
    group: &Group,
    pkg_name: &str,
    version: &semver::Version,
    description: Option<&str>,
    out_file: &Path,
    force: bool,
) -> Result<PackedVibepkg, RegistryError> {
    let fail = || invalid("cannot export enrolled Spot repository");
    let cfg = GlobalRegistryConfig::load_from(reg_path).map_err(|_| fail())?;
    let s = cfg
        .registries
        .iter()
        .find(|r| r.name == repo_alias && r.r#type == Some(RegistryType::Spot))
        .and_then(|r| r.spot.as_ref())
        .ok_or_else(fail)?;
    let repo = s.repo_id.as_deref().ok_or_else(fail)?;
    let layout = SpotStorageLayout::from_settings_dir(settings_dir);
    let temp = private_stage().map_err(|_| fail())?;
    let project = Project::open(temp.path()).map_err(|_| fail())?;
    let mut decl = RepoEntryDecl {
        alias: repo_alias.into(),
        registry_type: RegistryType::Spot,
        url: None,
        index_url: None,
        carrier: s.carrier,
        repo_id: s.repo_id.clone(),
        depth: s.depth,
        access_file: None,
    };
    if let Some(key) = &s.key_ref {
        let rec = layout.read_key_record(key).map_err(|_| fail())?;
        if rec.repo_id != repo || rec.key_ref != *key {
            return Err(fail());
        }
        let mut access = SpotAccessFile {
            schema: 1,
            protocol: "vibe-spot-access/1".into(),
            repo_id: repo.into(),
            name: Some(repo_alias.into()),
            registry: s.registry.clone(),
            data: s.data.clone(),
            depth: s.depth,
            required_features: vec![],
            key_b64: rec.key_b64,
            invite: rec.invite,
        };
        for endpoint in std::iter::once(&mut access.registry).chain(access.data.iter_mut()) {
            if endpoint.url.as_deref() == Some(&crate::spot::spot_telegram_locator(repo)) {
                endpoint.url = Some(access.invite.as_ref().ok_or_else(fail)?.0.clone());
            }
        }
        access.validate().map_err(|_| fail())?;
        let file = "spot-access.json";
        crate::vibepkg::publish(
            &temp.path().join(file),
            &serde_json::to_vec(&access).map_err(|_| fail())?,
            false,
        )?;
        decl.access_file = Some(file.into());
    } else {
        let url = s.registry.url.as_deref().ok_or_else(fail)?;
        decl.url = Some(if url == crate::spot::spot_telegram_locator(repo) {
            layout.plain_invite(repo_alias, repo).map_err(|_| fail())?
        } else {
            url.into()
        });
    }
    #[derive(serde::Serialize)]
    struct Meta<'a> {
        group: &'a Group,
        name: &'a str,
        version: &'a semver::Version,
        kind: &'a str,
        description: &'a str,
    }
    #[derive(serde::Serialize)]
    struct Doc<'a> {
        package: Meta<'a>,
        repository: Vec<RepoEntryDecl>,
    }
    let doc = Doc {
        package: Meta {
            group,
            name: pkg_name,
            version,
            kind: "repo",
            description: description.unwrap_or("Spot repository"),
        },
        repository: vec![decl],
    };
    let text = toml::to_string(&doc).map_err(|_| fail())?;
    project
        .write_atomic_with_mode("vibe.toml", text.as_bytes(), Some(0o600))
        .map_err(|_| fail())?;
    pack_vibepkg(temp.path(), out_file, force)
}
