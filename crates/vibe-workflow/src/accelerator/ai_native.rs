//! Resolve family tools from the selected manifest and its workspace's installed slots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM");

use super::{Facility, MeasurementState, StackObservation};
use specmark::spec;
use std::path::Path;
use vibe_core::manifest::{LockedPackage, Lockfile, Manifest};
use vibe_core::{PackageKind, PackageRef};
use vibe_safefs::{Pinned, Project};
use vibe_workspace::{Workspace, vibedeps};

const GROUP: &str = "org.vibevm.ai-native";
const PROTOCOL: &str =
    "spec://org.vibevm.ai-native/core-ai-native/mechanisms/BROWNFIELD-PROTOCOL-v0.1";

/// Inspect Rust, TypeScript and Go, in that order. Unresolved families have no
/// commands. Only workspace-relative materializations participate, never PATH,
/// registries or lockfile source URLs. Nothing is installed, run or written.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM")]
pub fn inspect(root: &Path) -> Vec<StackObservation> {
    let selected = Workspace::discover_selected(root).ok();
    inspect_with(selected.as_ref())
}

pub(super) fn inspect_with(
    selected: Option<&vibe_workspace::SelectedWorkspace>,
) -> Vec<StackObservation> {
    let context = selected.and_then(|s| {
        let (_, manifest) = s
            .workspace
            .iter_nodes()
            .find(|(p, _)| *p == s.selected.as_str())?;
        let project = Project::open(&s.workspace.root).ok()?;
        let bytes = project.read_source_bytes("vibe.lock").ok()??;
        let lock = Lockfile::parse_str(std::str::from_utf8(&bytes).ok()?).ok()?;
        Some((manifest, project, lock, s.selected.as_str()))
    });
    [
        ("rust", "latest.json"),
        ("typescript", "latest-typescript.json"),
        ("go", "latest-go.json"),
    ]
    .into_iter()
    .map(|(stack, report)| {
        let name = format!("{stack}-ai-native");
        let mut row = StackObservation {
            stack: stack.into(),
            coordinate: format!("{GROUP}/{name}"),
            version: None,
            available: false,
            facilities: vec![],
            brownfield_protocol: None,
        };
        if let Some((manifest, project, lock, subject)) = &context {
            resolve(&mut row, &name, report, manifest, project, lock, subject);
        }
        row
    })
    .collect()
}

struct Slot<'a> {
    row: &'a LockedPackage,
    manifest: Manifest,
    dir: Pinned,
    record: vibedeps::SlotRecord,
}

fn recorded(
    project: &Project,
    dir: &Pinned,
    record: &vibedeps::SlotRecord,
    path: &str,
) -> Option<Vec<u8>> {
    let witness = record.files.iter().find(|f| f.path == path)?;
    let bytes = project.read_source_bytes_in(dir, path).ok()??;
    (vibedeps::sha256_bytes(&bytes) == witness.sha256).then_some(bytes)
}

fn slot<'a>(
    project: &Project,
    lock: &'a Lockfile,
    kind: PackageKind,
    name: &str,
) -> Option<Slot<'a>> {
    let mut rows = lock
        .packages
        .iter()
        .filter(|r| r.group.as_str() == GROUP && r.name == name);
    let row = rows.next()?;
    if rows.next().is_some() || row.kind != kind || !row.materialization.is_default() {
        return None;
    }
    let path = vibedeps::slot_rel_path(&row.group, name, &row.version);
    let dir = project
        .dir(&path.split('/').collect::<Vec<_>>(), false)
        .ok()?;
    let file = vibedeps::SLOT_RECORD_FILENAME;
    let record = vibedeps::read_slot_record_bytes(
        &dir.join(file),
        &project.read_source_bytes_in(&dir, file).ok()??,
    )
    .ok()?;
    if record.source_hash != row.content_hash {
        return None;
    }
    let bytes = recorded(project, &dir, &record, Manifest::FILENAME)?;
    let manifest = Manifest::parse_str(std::str::from_utf8(&bytes).ok()?).ok()?;
    let p = manifest.package.as_ref()?;
    if p.kind != kind || p.group != row.group || p.name != row.name || p.version != row.version {
        return None;
    }
    Some(Slot {
        row,
        dir,
        record,
        manifest,
    })
}

fn matches(edge: &PackageRef, row: &LockedPackage) -> bool {
    edge.group.as_ref() == Some(&row.group)
        && edge.name == row.name
        && edge.kind.is_none_or(|k| k == row.kind)
        && edge.version.matches(&row.version)
}

fn declared(manifest: &Manifest, row: &LockedPackage) -> bool {
    let req = &manifest.requires;
    req.packages.iter().any(|e| matches(e, row))
        || req
            .path_packages
            .iter()
            .map(|p| (&p.group, &p.name, p.kind, &p.version))
            .chain(
                req.git_packages
                    .iter()
                    .map(|p| (&p.group, &p.name, p.kind, &p.version)),
            )
            .any(|(g, n, k, v)| {
                g == &row.group
                    && n == row.name.as_str()
                    && k.is_none_or(|k| k == row.kind)
                    && v.as_ref().is_none_or(|v| v.matches(&row.version))
            })
}

fn edge(parent: &Slot<'_>, child: &Slot<'_>, exact: bool) -> bool {
    let requested = &parent.manifest.requires.packages;
    let pinned = &parent.row.dependencies;
    let permits = |e: &PackageRef| matches(e, child.row) && (!exact || e.version.is_exact_pin());
    requested.iter().any(permits)
        && pinned
            .iter()
            .any(|e| matches(e, child.row) && e.version.is_exact_pin())
}

fn resolve(
    row: &mut StackObservation,
    name: &str,
    report: &str,
    manifest: &Manifest,
    project: &Project,
    lock: &Lockfile,
    subject: &str,
) -> Option<()> {
    let family_row = lock
        .packages
        .iter()
        .find(|r| r.group.as_str() == GROUP && r.name == name)?;
    if !declared(manifest, family_row) {
        return None;
    }
    let family = slot(project, lock, PackageKind::Stack, name)?;
    let lang = slot(project, lock, PackageKind::Lang, &format!("{name}-lang"))?;
    let mcp = slot(project, lock, PackageKind::Mcp, &format!("{name}-mcp"))?;
    let core = slot(project, lock, PackageKind::Flow, "core-ai-native")?;
    if !edge(&family, &lang, true)
        || !edge(&family, &mcp, true)
        || !edge(&mcp, &lang, true)
        || !edge(&lang, &core, false)
    {
        return None;
    }
    row.version = Some(family.row.version.to_string());
    row.available = true;
    if ["xml", "md"].iter().any(|ext| {
        let path = format!("vibevm/vibespecs/mechanisms/BROWNFIELD-PROTOCOL-v0.1.{ext}");
        recorded(project, &core.dir, &core.record, &path).is_some()
    }) {
        row.brownfield_protocol = Some(PROTOCOL.into());
    }
    // These releases share the verified CLI contract. Unknown releases can
    // resolve as packages without inheriting commands from a different release.
    if !matches!(
        lang.row.version.to_string().as_str(),
        "1.0.12" | "1.0.13" | "1.0.15" | "1.0.16"
    ) {
        return Some(());
    }
    for (facility, args) in [
        ("health", "health"),
        ("conform", "conform check"),
        ("tripwire", "tripwire"),
        ("fast-loop", "fast-loop"),
        ("codemod", "codemod"),
        ("tcg", "validate"),
    ] {
        let suffix = if facility == "tcg" { "-tcg" } else { "" };
        let bin = format!("{name}{suffix}");
        if !lang.manifest.binaries.iter().any(|b| b.name == bin) {
            continue;
        }
        row.facilities.push(Facility {
            name: facility.into(),
            argv: std::iter::once(bin)
                .chain(args.split_whitespace().map(String::from))
                .collect(),
            subject: subject.into(),
            source: (facility == "health").then(|| format!("discipline/health/{report}")),
            state: MeasurementState::Unknown,
            value: None,
            source_sha256: None,
            subject_revision: None,
        });
    }
    Some(())
}
