//! Legacy enrollment observes the selected consumer, never the publication catalogue.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
pub(crate) mod fold;
use crate::{
    decision::EffectManifest,
    error::WorkflowErrorCode::{self, *},
    gates::StagedFile,
    state::sha256,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vibe_core::{
    PackageKind,
    manifest::{Lockfile, Manifest},
};
use vibe_safefs::{ChildKind, Pinned, Project};
use vibe_workspace::{installed_flows::installed_flows, vibedeps};
type Result<T> = std::result::Result<T, WorkflowErrorCode>;
const PAIR: [(&str, &str); 2] = [("vibesdd", "1.0.15"), ("working-rules", "1.0.14")];
const STAGE: &str = ".vibe/bridge-rehearsal";
fn bytes(p: &Project, path: &str) -> Result<Vec<u8>> {
    p.read_source_bytes(path)
        .map_err(|_| UnsafePath)?
        .ok_or(PrerequisiteMissing)
}
fn utf8(b: &[u8]) -> Result<&str> {
    std::str::from_utf8(b).map_err(|_| PrerequisiteMissing)
}
fn walk(
    p: &Project,
    dir: &Pinned,
    prefix: &str,
    units: &mut BTreeMap<String, String>,
) -> Result<()> {
    for child in p.child_names(dir).map_err(|_| UnsafePath)? {
        let path = format!("{prefix}/{child}");
        match dir.child_kind(&child).map_err(|_| UnsafePath)? {
            Some(ChildKind::Directory) => walk(
                p,
                &dir.open_child(&child).map_err(|_| UnsafePath)?,
                &path,
                units,
            )?,
            Some(ChildKind::Regular) if child.ends_with(".xml") || child.ends_with(".md") => {
                let raw = bytes(p, &path)?;
                let text = utf8(&raw)?;
                let doc = if child.ends_with(".xml") {
                    vibe_specdoc::from_xml(text)
                } else {
                    vibe_specdoc::from_markdown(text)
                };
                if doc.is_ok_and(|d| !d.sections.is_empty()) {
                    units.insert(path, sha256(&raw));
                }
            }
            Some(ChildKind::Regular) => (),
            _ => return Err(UnsafePath),
        }
    }
    Ok(())
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
pub(crate) fn inventory(p: &Project, base: &str) -> Result<Option<Value>> {
    let raw = bytes(p, "vibe.toml")?;
    let manifest = Manifest::parse_str(utf8(&raw)?).map_err(|_| PrerequisiteMissing)?;
    let process = manifest.project.as_ref().and_then(|n| n.process.as_deref());
    if manifest.project.is_none() || process.is_some() {
        return Ok(None);
    }
    let mut units = BTreeMap::new();
    for kind in ["common", "modules"] {
        if let Some(dir) = p
            .dir_if_present(&["vibevm", "vibespecs", kind])
            .map_err(|_| UnsafePath)?
        {
            walk(p, &dir, &format!("vibevm/vibespecs/{kind}"), &mut units)?;
        }
    }
    if units.is_empty() {
        return Ok(None);
    }
    let lock = bytes(p, "vibe.lock")?;
    Lockfile::parse_str(utf8(&lock)?).map_err(|_| PrerequisiteMissing)?;
    Ok(Some(
        json!({"base_revision":base,"manifest_sha256":sha256(&raw),"lock_sha256":sha256(&lock),"process":process,"units_sha256":sha256(&serde_json::to_vec(&units).map_err(|_| InvalidState)?)}),
    ))
}
// The outside rehearsal writes a sorted path list and full-file hunks in the ignored
// staging area. Neither these inputs nor the ACK can nominate an arbitrary write area.
#[derive(Deserialize)]
struct Hunk {
    replacement: Vec<u8>,
}
fn proposed(p: &Project, file: &StagedFile) -> Result<Vec<u8>> {
    Ok(serde_json::from_slice::<Hunk>(&bytes(p, &file.patch)?)
        .map_err(|_| InvalidState)?
        .replacement)
}
fn identities(lock: &Lockfile) -> Result<Value> {
    let mut ids = Vec::new();
    for (name, version) in PAIR {
        let mut rows = lock
            .packages
            .iter()
            .filter(|r| r.group.as_str() == "org.vibevm.world" && r.name == name);
        let r = rows.next().ok_or(PrerequisiteMissing)?;
        if rows.next().is_some()
            || r.kind != PackageKind::Flow
            || r.version.to_string() != version
            || r.materialization.is_in_place()
        {
            return Err(PrerequisiteMissing);
        }
        ids.push(json!({"coordinate":format!("{}/{name}",r.group),"version":version,"content_hash":r.content_hash}));
    }
    Ok(json!(ids))
}
type Proposal = (Vec<StagedFile>, [(String, String); 2]);
pub(crate) fn proposal(p: &Project) -> Result<Proposal> {
    let paths: Vec<String> = serde_json::from_slice(&bytes(p, &format!("{STAGE}/paths.json"))?)
        .map_err(|_| InvalidState)?;
    let mut files = BTreeMap::new();
    for (i, path) in paths.into_iter().enumerate() {
        crate::decision::valid_path(&path)?;
        let patch = format!("{STAGE}/{i}.json");
        if files
            .insert(path.clone(), StagedFile { path, patch })
            .is_some()
        {
            return Err(InvalidState);
        }
    }
    let read = |name| proposed(p, files.get(name).ok_or(PrerequisiteMissing)?);
    let parse = |b: &[u8]| -> Result<Value> {
        let doc: toml::Table = toml::from_str(utf8(b)?).map_err(|_| InvalidState)?;
        serde_json::to_value(doc).map_err(|_| InvalidState)
    };
    let mut expected = parse(&bytes(p, "vibe.toml")?)?;
    expected["project"]["process"] = "vibesdd".into();
    for (name, v) in PAIR {
        expected["requires"]["packages"][format!("flow:org.vibevm.world/{name}")] =
            format!("={v}").into();
    }
    let manifest = read("vibe.toml")?;
    let lock_bytes = read("vibe.lock")?;
    if parse(&manifest)? != expected {
        return Err(InvalidState);
    }
    let lock = Lockfile::parse_str(utf8(&lock_bytes)?).map_err(|_| InvalidState)?;
    identities(&lock)?;
    let old = Lockfile::parse_str(utf8(&bytes(p, "vibe.lock")?)?).map_err(|_| InvalidState)?;
    for row in &old.packages {
        if !(row.group.as_str() == "org.vibevm.world" && PAIR.iter().any(|(n, _)| row.name == *n))
            && !lock.packages.iter().any(|r| {
                r.group == row.group
                    && r.name == row.name
                    && r.version == row.version
                    && r.content_hash == row.content_hash
            })
        {
            return Err(InvalidState);
        }
    }
    for path in files.keys() {
        let slot = old.packages.iter().chain(&lock.packages).any(|r| {
            path.starts_with(&format!(
                "{}/",
                vibedeps::slot_rel_path(&r.group, &r.name, &r.version)
            ))
        });
        let skill = [".agents", ".claude", ".opencode", ".qwen"]
            .iter()
            .any(|a| path.starts_with(&format!("{a}/skills/")));
        if !slot
            && !skill
            && !matches!(
                path.as_str(),
                "vibe.toml"
                    | "vibe.lock"
                    | "AGENTS.md"
                    | "CLAUDE.md"
                    | "GEMINI.md"
                    | "vibevm/vibespecs/boot/STATIC.xml"
                    | "vibevm/vibespecs/boot/STATIC.md"
                    | "vibevm/vibespecs/boot/.vibe-boot-artifacts.lock"
                    | "vibevm/vibespecs/boot/INDEX.md"
            )
        {
            return Err(UnsafePath);
        }
    }
    Ok((
        files.into_values().collect(),
        [
            ("vibe.toml".into(), sha256(&manifest)),
            ("vibe.lock".into(), sha256(&lock_bytes)),
        ],
    ))
}
pub(crate) fn installed(p: &Project, effect: &EffectManifest, base: &str) -> Result<Value> {
    if effect.base_revision != base {
        return Err(StaleApproval);
    }
    for f in &effect.fold {
        if p.read_source_bytes(&f.path)
            .map_err(|_| UnsafePath)?
            .as_deref()
            .map(sha256)
            != f.after
        {
            return Err(StaleApproval);
        }
    }
    let manifest = bytes(p, "vibe.toml")?;
    let lock = bytes(p, "vibe.lock")?;
    let resolved = Lockfile::parse_str(utf8(&lock)?).map_err(|_| StaleApproval)?;
    let installed = identities(&resolved)?;
    let flows = installed_flows(p).map_err(|_| PrerequisiteMissing)?;
    for (name, _) in PAIR {
        let flow = flows
            .iter()
            .find(|f| f.coordinate == format!("org.vibevm.world/{name}"))
            .ok_or(PrerequisiteMissing)?;
        let record = p
            .read_source_bytes_in(&flow.root, vibedeps::SLOT_RECORD_FILENAME)
            .map_err(|_| UnsafePath)?
            .ok_or(PrerequisiteMissing)?;
        let record = vibedeps::read_slot_record_bytes(flow.root.path(), &record)
            .map_err(|_| StaleApproval)?;
        let row = resolved
            .packages
            .iter()
            .find(|r| r.group.as_str() == "org.vibevm.world" && r.name == name)
            .ok_or(StaleApproval)?;
        if record.source_hash != row.content_hash {
            return Err(StaleApproval);
        }
        for f in record.files {
            if p.read_source_bytes_in(&flow.root, &f.path)
                .map_err(|_| UnsafePath)?
                .as_deref()
                .map(sha256)
                .as_ref()
                != Some(&f.sha256)
            {
                return Err(StaleApproval);
            }
        }
        if name == "vibesdd" && !flow.manifest.processes.iter().any(|r| r.name == "vibesdd") {
            return Err(PrerequisiteMissing);
        }
    }
    Ok(
        json!({"manifest_sha256":sha256(&manifest),"lock_sha256":sha256(&lock),"installed":installed}),
    )
}
