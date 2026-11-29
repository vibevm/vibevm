use super::npm::{Reader, verify_sri_sha512};
use anyhow::{Context, Result, bail, ensure};
use semver::{Version, VersionReq};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{Read, Write},
    path::Path,
};
use vibe_core::remap::ArtifactKind;

fn compatible(raw: &str, v: &Version) -> Result<bool> {
    let mut yes = false;
    for branch in raw.split("||") {
        let s = branch.trim();
        ensure!(!s.is_empty(), "empty npm dependency range");
        if let Ok(exact) = Version::parse(s.trim_start_matches('=')) {
            yes |= exact == *v;
            continue;
        }
        let normalized = s
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let req = VersionReq::parse(&normalized).context("unsupported npm range")?;
        yes |= v.pre.is_empty() && req.matches(v);
    }
    Ok(yes)
}
fn allowed(v: &Value, key: &str, target: &str) -> Result<bool> {
    let Some(list) = v.get(key) else {
        return Ok(true);
    };
    let list = list.as_array().context("invalid npm target constraint")?;
    let mut positive = false;
    let mut matched = false;
    for item in list {
        let s = item.as_str().context("invalid npm target constraint")?;
        if s.strip_prefix('!') == Some(target) {
            return Ok(false);
        }
        if !s.starts_with('!') {
            positive = true;
            matched |= s == target || s == "any";
        }
    }
    Ok(!positive || matched)
}
fn checked_name(name: &str) -> Result<()> {
    let pieces: Vec<_> = name.trim_start_matches('@').split('/').collect();
    ensure!(
        pieces.len() == if name.starts_with('@') { 2 } else { 1 }
            && !name.starts_with("@@")
            && pieces.iter().all(|p| !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
                && vibe_safefs::classify_component(p).is_none()),
        "invalid npm package name"
    );
    Ok(())
}
fn deps(v: &Value) -> Result<BTreeMap<String, (String, bool)>> {
    let mut result = BTreeMap::new();
    for (key, optional) in [("dependencies", false), ("optionalDependencies", true)] {
        if let Some(items) = v.get(key) {
            for (name, range) in items.as_object().context("invalid npm dependency table")? {
                checked_name(name)?;
                result.insert(
                    name.clone(),
                    (
                        range
                            .as_str()
                            .context("invalid npm dependency range")?
                            .into(),
                        optional,
                    ),
                );
            }
        }
    }
    Ok(result)
}
#[derive(Default)]
struct Files {
    files: BTreeMap<String, (Vec<u8>, u32)>,
    paths: BTreeMap<String, (String, bool)>,
    total: usize,
}
impl Files {
    fn insert(&mut self, path: String, bytes: Vec<u8>, mode: u32) -> Result<()> {
        vibe_safefs::split_relative(&path)?;
        let mut prefix = String::new();
        for c in path.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(c);
            let dir = prefix != path;
            let id = vibe_safefs::path_identity_key(&prefix);
            if let Some((old, d)) = self.paths.get(&id) {
                ensure!(
                    dir && *d && old == &prefix,
                    "duplicate or conflicting bundle path"
                );
            } else {
                self.paths.insert(id, (prefix.clone(), dir));
            }
        }
        self.total += bytes.len();
        ensure!(
            self.total <= 512 * 1024 * 1024 && self.files.len() < 100000,
            "npm bundle size limit exceeded"
        );
        self.files.insert(path, (bytes, mode));
        Ok(())
    }
    fn unpack(&mut self, bytes: &[u8], where_: &str, name: &str, ver: &Version) -> Result<Value> {
        let mut pack = tar::Archive::new(flate2::read::MultiGzDecoder::new(bytes));
        let mut metadata = None;
        let mut seen = BTreeMap::new();
        for entry in pack.entries()? {
            let mut e = entry?;
            let raw = e.path_bytes();
            let path = std::str::from_utf8(&raw)?.trim_end_matches('/');
            let t = e.header().entry_type();
            ensure!(t.is_file() || t.is_dir(), "unsupported npm tar member");
            vibe_safefs::split_relative(path)?;
            ensure!(
                seen.insert(vibe_safefs::path_identity_key(path), path.to_owned())
                    .is_none(),
                "duplicate npm archive entry"
            );
            if path == "package" && t.is_dir() {
                continue;
            }
            let rel = path
                .strip_prefix("package/")
                .context("invalid npm tar root")?;
            ensure!(
                !rel.split('/')
                    .any(|c| c.eq_ignore_ascii_case("node_modules")),
                "undeclared bundled dependency"
            );
            if t.is_dir() {
                continue;
            }
            ensure!(e.size() <= 64 * 1024 * 1024, "npm archive member too large");
            let mode = if e.header().mode()? & 0o111 != 0 {
                0o755
            } else {
                0o644
            };
            let dest = format!("{where_}/{rel}");
            let is_meta = rel == "package.json";
            let mut buf = Vec::new();
            e.read_to_end(&mut buf)?;
            if is_meta {
                let v: Value = serde_json::from_slice(&buf)?;
                ensure!(
                    v["name"] == name && v["version"] == ver.to_string(),
                    "npm tarball identity mismatch"
                );
                metadata = Some(v);
            }
            self.insert(dest, buf, mode)?;
        }
        metadata.context("npm archive lacks package/package.json")
    }
    fn finish(self) -> Result<Vec<u8>> {
        let gz = flate2::GzBuilder::new()
            .mtime(0)
            .operating_system(255)
            .write(Vec::new(), flate2::Compression::default());
        let mut archive = tar::Builder::new(gz);
        for (path, (bytes, mode)) in self.files {
            let mut h = tar::Header::new_gnu();
            h.set_uid(0);
            h.set_gid(0);
            h.set_mtime(0);
            h.set_mode(mode);
            h.set_size(bytes.len() as u64);
            h.set_cksum();
            archive.append_data(&mut h, path, bytes.as_slice())?;
        }
        Ok(archive.into_inner()?.finish()?)
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    reader: &Reader<'_>,
    registry: &str,
    package: &str,
    version: &Version,
    root: &Value,
    target: (&str, &str),
    node_range: &str,
    scratch: &Path,
) -> Result<String> {
    checked_name(package)?;
    let (platform, arch) = target;
    let os = match platform {
        "macos" => "darwin",
        "windows" => "win32",
        "linux" => "linux",
        _ => bail!("unsupported npm target"),
    };
    let cpu = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => bail!("unsupported npm architecture"),
    };
    let mut queue = VecDeque::from([(
        package.to_owned(),
        version.clone(),
        root.clone(),
        "package".to_string(),
    )]);
    let mut installed =
        BTreeMap::from([("package".to_string(), (package.to_owned(), version.clone()))]);
    let mut files = Files::default();
    let mut receipts = BTreeMap::new();
    let mut docs = BTreeMap::new();
    while let Some((name, v, data, path)) = queue.pop_front() {
        ensure!(
            installed.len() <= 4096 && path.len() < 4096,
            "npm dependency graph limit exceeded"
        );
        let integrity = data["dist"]["integrity"]
            .as_str()
            .context("missing npm SRI integrity")?;
        let bytes = reader.get(
            data["dist"]["tarball"]
                .as_str()
                .context("missing npm tarball URL")?,
            ArtifactKind::AppInput,
        )?;
        let hash = verify_sri_sha512(&bytes, integrity)?;
        let meta = files.unpack(&bytes, &path, &name, &v)?;
        if path == "package" {
            ensure!(
                meta.pointer("/engines/node").and_then(Value::as_str) == Some(node_range),
                "npm bundle node_range mismatch"
            );
        }
        receipts.insert(
            (name.clone(), v.clone()),
            json!({"name":name,"version":v,"integrity":integrity,"sha256":hash}),
        );
        let declarations = deps(&data)?;
        ensure!(
            declarations == deps(&meta)?,
            "npm dependency declaration disagrees with verified package"
        );
        for (dep, (range, optional)) in declarations {
            if !docs.contains_key(&dep) {
                let raw = reader.get(
                    &format!("{registry}/{}", dep.replace('/', "%2F")),
                    ArtifactKind::TemplateIndex,
                )?;
                docs.insert(dep.clone(), serde_json::from_slice::<Value>(&raw)?);
            }
            let doc = docs.get(&dep).context("missing npm metadata")?;
            let mut best = None;
            for (raw, row) in doc["versions"]
                .as_object()
                .context("missing npm versions")?
            {
                if let Ok(v) = Version::parse(raw)
                    && compatible(&range, &v)?
                    && best.as_ref().is_none_or(|(b, _)| &v > b)
                {
                    best = Some((v, row));
                }
            }
            let (v, row) = best.with_context(|| format!("cannot resolve {dep}@{range}"))?;
            if !allowed(row, "os", os)? || !allowed(row, "cpu", cpu)? {
                if optional {
                    continue;
                }
                bail!("unsupported required npm dependency {dep}");
            }
            let wanted = (dep.clone(), v.clone());
            let top = format!("node_modules/{dep}");
            let mut ancestor = path.as_str();
            let matched = loop {
                let probe = format!("{ancestor}/node_modules/{dep}");
                if let Some(existing) = installed.get(&probe) {
                    break existing == &wanted;
                }
                if let Some((parent, _)) = ancestor.rsplit_once("/node_modules/") {
                    ancestor = parent;
                } else {
                    break installed.get(&top) == Some(&wanted);
                }
            };
            if matched {
                continue;
            }
            let dest = if installed.contains_key(&top) {
                format!("{path}/node_modules/{dep}")
            } else {
                top
            };
            ensure!(
                installed.insert(dest.clone(), wanted).is_none(),
                "conflicting npm dependency placement"
            );
            queue.push_back((dep, v, row.clone(), dest));
        }
    }
    let desc = json!({"schema":1,"package":package,"version":version,"platform":platform,"arch":arch,"node_range":node_range,"ignore_scripts":true,"packages":receipts.into_values().collect::<Vec<_>>()});
    files.insert(
        "vibe-npm-bundle.json".into(),
        serde_json::to_vec(&desc)?,
        0o644,
    )?;
    let bytes = files.finish()?;
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let dir = scratch.join("npm-verified");
    std::fs::create_dir_all(&dir)?;
    std::fs::File::create(dir.join(&hash))?.write_all(&bytes)?;
    Ok(hash)
}
