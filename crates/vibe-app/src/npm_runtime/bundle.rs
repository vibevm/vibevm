use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Default)]
pub(super) struct Scan {
    descriptor: Option<Vec<u8>>,
    paths: BTreeMap<String, (String, bool)>,
    fault: Option<String>,
}
impl Scan {
    pub(super) fn observe<R: Read>(&mut self, e: &mut tar::Entry<'_, R>) -> Result<(), String> {
        let raw = e.path_bytes();
        let path = std::str::from_utf8(&raw).unwrap_or("");
        let typ = e.header().entry_type();
        let path = if typ.is_dir() {
            path.strip_suffix('/').unwrap_or(path)
        } else {
            path
        };
        if self.fault.is_none() {
            self.fault = self.check_path(path, typ).err();
        }
        if path == "vibe-npm-bundle.json" {
            if self.descriptor.is_some() || !typ.is_file() || e.size() > 4 * 1024 * 1024 {
                return Err("invalid or duplicate npm bundle descriptor".into());
            }
            let mut bytes = Vec::new();
            e.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            self.descriptor = Some(bytes);
        }
        Ok(())
    }
    fn check_path(&mut self, p: &str, t: tar::EntryType) -> Result<(), String> {
        if !t.is_dir() && !t.is_file() {
            return Err("non-regular npm bundle member".into());
        }
        vibe_safefs::split_relative(p).map_err(|e| e.to_string())?;
        if !(p == "vibe-npm-bundle.json"
            || p == "package"
            || p.starts_with("package/")
            || p == "node_modules"
            || p.starts_with("node_modules/"))
        {
            return Err("invalid bundle layout".into());
        }
        let mut prefix = String::new();
        for c in p.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(c);
            let directory = prefix != p || t.is_dir();
            let id = vibe_safefs::path_identity_key(&prefix);
            if let Some((old, d)) = self.paths.get(&id) {
                if *old != prefix || !*d || !directory {
                    return Err("conflicting npm bundle path".into());
                }
            } else {
                self.paths.insert(id, (prefix.clone(), directory));
            }
        }
        Ok(())
    }
    pub(super) fn finish(
        self,
        opt: &InstallerOptionDecl,
        b: &NpmRuntimeDecl,
    ) -> Result<(), String> {
        let Some(bytes) = self.descriptor else {
            return if b.bundle {
                Err("missing npm bundle descriptor".into())
            } else {
                Ok(())
            };
        };
        if let Some(err) = self.fault {
            return Err(err);
        }
        let d: Descriptor = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if d.schema != 1
            || !d.ignore_scripts
            || d.package != b.package
            || d.version != b.version
            || d.node_range != b.node_range
            || d.platform != opt.platform
            || d.arch != opt.arch
        {
            return Err("npm bundle descriptor disagrees with runtime binding or target".into());
        }
        let mut root = false;
        let mut previous = None;
        for r in &d.packages {
            if r.name.is_empty()
                || semver::Version::parse(&r.version).is_err()
                || r.sha256.len() != 64
                || !r.sha256.bytes().all(|x| x.is_ascii_hexdigit())
                || !r.integrity.split_ascii_whitespace().any(valid_sha512)
            {
                return Err("invalid npm bundle package receipt".into());
            }
            let key = (&r.name, &r.version);
            if previous.is_some_and(|p| p >= key) {
                return Err("unordered or duplicate npm bundle receipts".into());
            }
            previous = Some(key);
            root |= r.name == d.package && r.version == d.version;
        }
        if !root {
            return Err("missing npm bundle root receipt".into());
        }
        Ok(())
    }
}
fn valid_sha512(s: &str) -> bool {
    let Some(enc) = s.strip_prefix("sha512-").and_then(|v| v.strip_suffix("==")) else {
        return false;
    };
    enc.len() == 86
        && enc
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        && enc.ends_with(['A', 'Q', 'g', 'w'])
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    schema: u32,
    package: String,
    version: String,
    platform: String,
    arch: String,
    node_range: String,
    ignore_scripts: bool,
    packages: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    name: String,
    version: String,
    integrity: String,
    sha256: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn authenticated_bundle_requires_descriptor_target_and_safe_members() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bundle.tgz");
        let base = json!({"schema":1,"ignore_scripts":true,"platform":"linux","arch":"x86_64","package":"test-package","version":"1.0.0","node_range":">=22.0.0","packages":[{"name":"test-package","version":"1.0.0","sha256":"a".repeat(64),"integrity":format!("sha512-{}==","A".repeat(86))}]});
        for case in [
            "valid", "missing", "platform", "arch", "scripts", "link", "tampered",
        ] {
            let mut desc = base.clone();
            match case {
                "platform" => desc["platform"] = json!("windows"),
                "arch" => desc["arch"] = json!("aarch64"),
                "scripts" => desc["ignore_scripts"] = json!(false),
                _ => {}
            }
            let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
                Vec::new(),
                flate2::Compression::default(),
            ));
            let mut add = |name: &str, bytes: Vec<u8>| {
                let mut h = tar::Header::new_gnu();
                h.set_size(bytes.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                tar.append_data(&mut h, name, bytes.as_slice()).unwrap();
            };
            add(
                "package/package.json",
                serde_json::to_vec(
                    &json!({"name":"test-package","version":"1.0.0","engines":{"node":">=22.0.0"}}),
                )
                .unwrap(),
            );
            if case != "missing" {
                add("vibe-npm-bundle.json", desc.to_string().into_bytes());
            }
            if case == "link" {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_size(0);
                h.set_mode(0o777);
                tar.append_link(&mut h, "package/link", "target").unwrap();
            }
            let bytes = tar.into_inner().unwrap().finish().unwrap();
            std::fs::write(&path, &bytes).unwrap();
            let hash = if case == "tampered" {
                "a".repeat(64)
            } else {
                format!("{:x}", Sha256::digest(&bytes))
            };
            let mut opt = super::super::tests::option(&hash);
            opt.npm_runtime.as_mut().unwrap().bundle = true;
            let result = verify_npm_runtime_archive(&opt, opt.npm_runtime.as_ref().unwrap(), &path);
            assert_eq!(result.is_ok(), case == "valid", "{case}: {result:?}");
        }
        assert!(
            Scan::default()
                .check_path("package/../outside", tar::EntryType::Regular)
                .is_err()
        );
    }
}
