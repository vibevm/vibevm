//! Translate provider metadata and a verified staged tree to an ordinary app source.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH");
use super::{protocol::valid_name, *};
use crate::{PackageCoordinate, ResolvedPackage};
use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::Path,
};
use vibe_core::manifest::Manifest;
fn invalid() -> io::Error {
    io::Error::other("unsafe or missing staged file")
}
fn relative(s: &str) -> bool {
    !s.is_empty()
        && s.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && !c.ends_with(['.', ' '])
                && !c.contains(['\\', ':', '$', '*', '?', '"', '<', '>', '|'])
                && !c.chars().any(char::is_control)
                && !matches!(
                    c.split('.')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
                )
                && !["COM", "LPT"].iter().any(|prefix| {
                    c.to_ascii_uppercase()
                        .strip_prefix(prefix)
                        .and_then(|s| s.split('.').next())
                        .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
                })
        })
}
fn local(s: &str) -> Option<&str> {
    s.strip_prefix("$app_root/").filter(|p| relative(p))
}
impl BoundProviderClient {
    pub(super) fn validate_item(&self, r: &ProviderResolvedItem) -> Result<(), ProviderError> {
        if r.provider_id != self.cfg.provider_id
            || r.provider_package != self.cfg.provider_package
            || r.namespace_group != self.cfg.namespace_group
            || valid_name(&r.name).is_err()
            || !relative(&r.name)
            || r.name.contains('/')
            || r.commands.is_empty()
        {
            return Err(self.fail("invalid provider package binding"));
        }
        let mut names = BTreeSet::new();
        for c in &r.commands {
            if c.name.is_empty()
                || !c.name.as_bytes()[0].is_ascii_alphanumeric()
                || !c
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                || !relative(&c.name)
                || !names.insert(c.name.to_ascii_lowercase())
            {
                return Err(self.fail("invalid or duplicate command name"));
            }
            if local(&c.executable).is_none()
                && !matches!(
                    c.executable.as_str(),
                    "command:python3" | "command:python" | "command:sh" | "command:node"
                )
            {
                return Err(self.fail("unsafe command executable"));
            }
            if c.args
                .iter()
                .any(|a| a.contains('\0') || a.contains('$') && local(a).is_none())
            {
                return Err(self.fail("invalid command argument template"));
            }
        }
        Ok(())
    }
    pub fn stage_resolved_package(
        &self,
        r: &ProviderResolvedItem,
        platform: &str,
        arch: &str,
        offline: bool,
        on_progress: Option<&dyn Fn(ProviderProgressEvent)>,
    ) -> Result<ResolvedPackage, ProviderError> {
        if offline {
            return Err(ProviderError::Offline {
                provider_id: self.cfg.provider_id.clone(),
            });
        }
        self.validate_item(r)?;
        let err = |e: io::Error| ProviderError::op(&self.cfg.provider_id, e);
        let home = self.settings.path().join("providers");
        fs::create_dir_all(&home).map_err(err)?;
        let tmp = tempfile::tempdir_in(&home).map_err(err)?;
        let payload = tmp.path().join("payload");
        fs::create_dir(&payload).map_err(err)?;
        let payload = payload.canonicalize().map_err(err)?;
        let reply=self.rpc(json!({"op":"install","external_id":r.external_id,"name":r.name,"version":r.version,"stage_dir":payload,"offline":false}),false,on_progress)?;
        let staged = tree(&payload).map_err(err)?;
        let mut executables = BTreeSet::new();
        let files: BTreeSet<_> = staged
            .iter()
            .filter(|(_, dir)| !*dir)
            .map(|(p, _)| p.as_str())
            .collect();
        let declared: Vec<String> = serde_json::from_value(reply["installed_files"].clone())
            .map_err(|_| self.fail("missing installed_files"))?;
        if declared.iter().any(|p| !files.contains(p.as_str())) {
            return Err(self.fail("provider claimed missing staged files"));
        }
        for c in &r.commands {
            for file in c
                .args
                .iter()
                .filter_map(|s| local(s))
                .chain(local(&c.executable))
            {
                if !files.contains(file) {
                    return Err(self.fail("missing staged launcher file"));
                }
            }
            if let Some(file) = local(&c.executable) {
                executables.insert(file);
            }
        }
        let source = tmp.path().join("source");
        fs::create_dir(&source).map_err(err)?;
        let archive = source.join("payload.tar.gz");
        let mut tar = tar::Builder::new(GzEncoder::new(
            fs::File::create(&archive).map_err(err)?,
            Compression::default(),
        ));
        for (p, dir) in &staged {
            let mut header = tar::Header::new_gnu();
            header.set_mode(if *dir || executables.contains(p.as_str()) {
                0o755
            } else {
                0o644
            });
            header.set_entry_type(if *dir {
                tar::EntryType::Directory
            } else {
                tar::EntryType::Regular
            });
            if *dir {
                header.set_size(0);
                tar.append_data(&mut header, p, io::empty()).map_err(err)?;
            } else {
                let file = fs::File::open(payload.join(p)).map_err(err)?;
                header.set_size(file.metadata().map_err(err)?.len());
                tar.append_data(&mut header, p, file).map_err(err)?;
            }
        }
        tar.into_inner()
            .map_err(err)?
            .finish()
            .map_err(err)?
            .flush()
            .map_err(err)?;
        let mut sha = Sha256::new();
        io::copy(&mut fs::File::open(&archive).map_err(err)?, &mut sha).map_err(err)?;
        let hash = format!("{:x}", sha.finalize());
        let launchers:Vec<_>=r.commands.iter().enumerate().map(|(i,c)|json!({"id":c.name,"name":c.name,"kind":if c.gui{"gui"}else{"command"},"executable":c.executable,"args":c.args,"default":i==0})).collect();
        let cmds: Vec<_> = r
            .commands
            .iter()
            .map(|c| json!({"name":c.name,"launcher":c.name}))
            .collect();
        let mut package =
            json!({"kind":"app","group":r.namespace_group,"name":r.name,"version":r.version});
        if let Some(s) = &r.description {
            package["description"] = json!(s)
        }
        if let Some(s) = &r.license {
            package["license"] = json!(s)
        }
        let doc = json!({"package":package,"application":{"id":r.name},"installer_options":[{"id":"provider","name":r.title.as_deref().unwrap_or(&r.name),"platform":platform,"platform_name":platform,"arch":arch,"launchers":launchers,"public_commands":cmds,"installation":{"type":"tar_gz","source":"payload.tar.gz","sha256":hash}}]});
        let text = toml::to_string(&doc).map_err(|_| self.fail("invalid synthetic manifest"))?;
        fs::write(source.join(Manifest::FILENAME), &text).map_err(err)?;
        let manifest = Manifest::read(source.join(Manifest::FILENAME))
            .map_err(|e| ProviderError::op(&self.cfg.provider_id, e))?;
        let parent = home
            .join("sources")
            .join(&self.cfg.provider_id)
            .join(&r.name);
        fs::create_dir_all(&parent).map_err(err)?;
        let dest = parent.join(format!("v{}", r.version));
        if let Err(e) = fs::rename(&source, &dest) {
            if !dest.is_dir() {
                return Err(err(e));
            }
            let mut old = Sha256::new();
            io::copy(
                &mut fs::File::open(dest.join("payload.tar.gz")).map_err(err)?,
                &mut old,
            )
            .map_err(err)?;
            if fs::read(dest.join(Manifest::FILENAME)).map_err(err)? != text.as_bytes()
                || format!("{:x}", old.finalize()) != hash
            {
                return Err(self.fail("retained source differs for the same version"));
            }
        }
        crate::from_manifest(
            manifest,
            dest,
            PackageCoordinate {
                group: r.namespace_group.to_string(),
                name: r.name.clone(),
                version: r.version.to_string(),
            },
        )
        .map_err(|e| ProviderError::op(&self.cfg.provider_id, e))
    }
}
fn tree(root: &Path) -> io::Result<Vec<(String, bool)>> {
    let mut result = Vec::new();
    let mut pending = vec![String::new()];
    while let Some(p) = pending.pop() {
        // Joining an empty component adds a trailing slash on Unix, which would
        // dereference a replacement symlink before symlink_metadata sees it.
        let path = if p.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&p)
        };
        let m = fs::symlink_metadata(path)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return Err(invalid());
            }
        }
        if m.is_dir() {
            for child in fs::read_dir(root.join(&p))? {
                let name = child?.file_name().into_string().map_err(|_| invalid())?;
                if !relative(&name) {
                    return Err(invalid());
                }
                pending.push(if p.is_empty() {
                    name
                } else {
                    format!("{p}/{name}")
                })
            }
        } else if !m.is_file() || p.is_empty() {
            return Err(invalid());
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() != 1 {
                    return Err(invalid());
                }
            }
        }
        if !p.is_empty() {
            result.push((p, m.is_dir()));
        }
    }
    result.sort();
    Ok(result)
}
