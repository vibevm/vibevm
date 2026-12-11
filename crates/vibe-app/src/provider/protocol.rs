//! Versioned requests and installation-bound responses.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);
use super::{
    transport::{CliTransport, MALFORMED, PROTOCOL},
    *,
};
use crate::{Index, SettingsRoot, Storage, TemplateVars, app_root, resolve_launcher};
use semver::{Version, VersionReq};
use serde_json::{Value, json};
use specmark::spec;
use std::{fs, path::Path};
use vibe_core::manifest::{PackageProviderDecl, ProviderRegistryConfig, ProviderTransportDecl};

pub(super) fn launcher_id(decl: &PackageProviderDecl) -> Result<&str, ProviderError> {
    match &decl.transport {
        ProviderTransportDecl::Cli { launcher } => Ok(launcher),
        other => Err(ProviderError::UnsupportedTransport {
            provider_id: decl.id.clone(),
            transport: if matches!(other, ProviderTransportDecl::Http { .. }) {
                "http"
            } else {
                "grpc"
            }
            .into(),
        }),
    }
}
#[derive(Debug)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct BoundProviderClient {
    pub(super) settings: SettingsRoot,
    pub(super) cfg: ProviderRegistryConfig,
    transport: CliTransport,
}
impl BoundProviderClient {
    pub fn open(
        settings: &SettingsRoot,
        cfg: &ProviderRegistryConfig,
        enabled: bool,
    ) -> Result<Self, ProviderError> {
        let id = &cfg.provider_id;
        if !enabled {
            return Err(ProviderError::Disabled {
                provider_id: id.clone(),
            });
        }
        let fail = |m: &str| ProviderError::op(id, m);
        let index = Index::load(settings).map_err(|e| ProviderError::op(id, e))?;
        let app = index
            .installations
            .get(&cfg.provider_package)
            .filter(|a| a.package.key() == cfg.provider_package)
            .ok_or_else(|| fail("provider installation missing"))?;
        let path = registry_sync::declarations_path(settings, &cfg.provider_package);
        let declarations: Vec<PackageProviderDecl> = serde_json::from_slice(
            &fs::read(path).map_err(|_| fail("provider declarations unavailable"))?,
        )
        .map_err(|_| fail("invalid provider declaration record"))?;
        let decl = declarations
            .iter()
            .find(|d| {
                d.id == *id && d.namespace_group == cfg.namespace_group && d.protocol == PROTOCOL
            })
            .ok_or_else(|| fail("installed provider declaration does not match registry"))?;
        let launcher = launcher_id(decl)?;
        let l = app
            .launchers
            .iter()
            .find(|l| l.id == launcher)
            .ok_or_else(|| fail("installed provider launcher missing"))?;
        let storage = Storage::load(settings).map_err(|e| ProviderError::op(id, e))?;
        let vars = TemplateVars {
            app_root: app_root(app, &storage).map_err(|e| ProviderError::op(id, e))?,
            vibe_home: settings.path().into(),
            project_root: None,
        };
        let launcher = resolve_launcher(l, &vars)
            .map_err(|_| fail("installed launcher cannot be resolved"))?;
        Ok(Self {
            cfg: cfg.clone(),
            settings: settings.clone(),
            transport: CliTransport {
                launcher,
                runtime: settings.path().join("providers/runtime").join(id),
            },
        })
    }
    pub(super) fn fail(&self, msg: &str) -> ProviderError {
        ProviderError::op(&self.cfg.provider_id, msg)
    }
    pub(super) fn rpc(
        &self,
        req: Value,
        offline: bool,
        cb: Option<&dyn Fn(ProviderProgressEvent)>,
    ) -> Result<Value, ProviderError> {
        self.transport.call(&self.cfg.provider_id, req, offline, cb)
    }
    pub fn info(&self, offline: bool) -> Result<ProviderInfo, ProviderError> {
        let v = self.rpc(json!({"op":"info"}), offline, None)?;
        let info: ProviderInfo = serde_json::from_value(v).map_err(|_| self.fail(MALFORMED))?;
        if info.provider_id != self.cfg.provider_id {
            return Err(self.fail("provider identity mismatch"));
        }
        Ok(info)
    }
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        offline: bool,
    ) -> Result<Vec<ProviderSearchHit>, ProviderError> {
        let v = self.rpc(
            json!({"op":"search","query":query,"limit":limit}),
            offline,
            None,
        )?;
        let hits = v["hits"].as_array().ok_or_else(|| self.fail(MALFORMED))?;
        let mut result = Vec::new();
        for mut h in hits.iter().take(limit).cloned() {
            let obj = h.as_object_mut().ok_or_else(|| self.fail(MALFORMED))?;
            obj.insert("group".into(), json!(self.cfg.namespace_group));
            let hit: ProviderSearchHit =
                serde_json::from_value(h).map_err(|_| self.fail(MALFORMED))?;
            valid_name(&hit.name).map_err(|_| self.fail("invalid package name"))?;
            result.push(hit);
        }
        Ok(result)
    }
    pub fn versions(&self, query: &str, offline: bool) -> Result<Vec<Version>, ProviderError> {
        let v = self.rpc(json!({"op":"versions","query":query}), offline, None)?;
        valid_name(v["name"].as_str().ok_or_else(|| self.fail(MALFORMED))?)
            .map_err(|_| self.fail(MALFORMED))?;
        serde_json::from_value(v["versions"].clone()).map_err(|_| self.fail(MALFORMED))
    }
    pub fn resolve(
        &self,
        query: &str,
        version_req: Option<&VersionReq>,
        platform: &str,
        arch: &str,
        offline: bool,
    ) -> Result<ProviderResolvedItem, ProviderError> {
        let mut v=self.rpc(json!({"op":"resolve","query":query,"version_req":version_req,"platform":platform,"arch":arch}),offline,None)?;
        if v.get("namespace_group")
            .is_some_and(|group| *group != json!(self.cfg.namespace_group))
        {
            return Err(self.fail("namespace mismatch"));
        }
        v["provider_id"] = json!(self.cfg.provider_id);
        v["provider_package"] = json!(self.cfg.provider_package);
        v["namespace_group"] = json!(self.cfg.namespace_group);
        let item: ProviderResolvedItem =
            serde_json::from_value(v).map_err(|_| self.fail(MALFORMED))?;
        self.validate_item(&item)?;
        if version_req.is_some_and(|req| !req.matches(&item.version)) {
            return Err(self.fail("provider returned an unrequested version"));
        }
        Ok(item)
    }
    pub fn notify_uninstall(
        &self,
        record: &ProviderInstallationRecord,
        app_root: &Path,
    ) -> Result<(), ProviderError> {
        if record.provider_id != self.cfg.provider_id
            || record.namespace_group != self.cfg.namespace_group
            || record.provider_package.split_once('@').map(|x| x.0)
                != self.cfg.provider_package.split_once('@').map(|x| x.0)
            || !app_root.is_absolute()
        {
            return Err(self.fail("uninstall binding mismatch"));
        }
        self.rpc(json!({"op":"uninstall","external_id":record.external_id,"name":record.name,"version":record.version,"app_root":app_root}),false,None)?;
        Ok(())
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderInfo {
    pub provider_id: String,
    pub title: String,
    pub capabilities: Vec<String>,
}
pub(super) fn valid_name(name: &str) -> Result<(), ()> {
    name.parse::<vibe_core::PackageName>()
        .map(|_| ())
        .map_err(|_| ())
}
