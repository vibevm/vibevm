//! Read-only, domain-local consumer adoption diagnosis.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");
mod evidence;
mod import;
pub(crate) mod tree;
use crate::tracks::import_dialect::{ImportPreview, PreviewContext};
use crate::{error::WorkflowErrorCode, model::WorkflowTrack};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tree::{Domain, Partition, Tree, cargo_workspace_matches, cargo_workspace_members, ignored};
use vibe_core::{
    PackageKind,
    manifest::{LockedPackage, Manifest, SpecFormat, dialect_rows, mount_directory},
};
use vibe_safefs::{ChildKind, Project};
use vibe_workspace::vibedeps;
pub(crate) const SDD_GROUP: &str = "org.vibevm.sdd";
pub(crate) const LEGACY_GROUP: &str = "org.vibevm.world";
pub(crate) fn is_vibesdd_group(group: &str) -> bool {
    group == SDD_GROUP || group == LEGACY_GROUP
}

#[derive(Debug, Serialize)]
pub struct Diagnosis {
    pub schema: u32,
    pub project_binding: String,
    pub mixed: bool,
    pub domains: Vec<DomainRow>,
}
#[derive(Debug, Default, Serialize)]
pub struct DomainRow {
    pub domain: String,
    pub level: String,
    pub witnesses: Vec<String>,
    pub missing: Vec<String>,
    pub published: Vec<String>,
    pub installed: Vec<String>,
    pub project_process: Option<String>,
    #[serde(skip)]
    pub active_changes: Option<Vec<String>>,
    pub change_overrides: BTreeMap<String, String>,
    pub health: Vec<Measurement>,
    pub snapshot: Option<crate::slop::SlopSnapshot>,
    pub routes: Vec<WorkflowTrack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import_preview: Option<ImportPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopt_preview: Option<crate::tracks::adopt::ObservationSidecar>,
}
#[derive(Debug, Serialize)]
pub struct Measurement {
    pub scope: String,
    pub witness: Option<String>,
    pub count: Option<u64>,
    pub denominator: Option<u64>,
}
impl Measurement {
    fn new(scope: &str, observation: Option<(String, u64, u64)>) -> Self {
        let (witness, counts) = observation.map(|(w, c, d)| (w, (c, d))).unzip();
        let (count, denominator) = counts.unzip();
        Self {
            scope: scope.into(),
            witness,
            count,
            denominator,
        }
    }
}
pub(crate) fn join(root: &str, rel: &str) -> String {
    if rel == "." || rel.is_empty() {
        root.into()
    } else if root.is_empty() {
        rel.into()
    } else {
        format!("{root}/{rel}")
    }
}
fn local<'a>(root: &str, path: &'a str) -> Option<&'a str> {
    if root.is_empty() {
        Some(path)
    } else {
        path.strip_prefix(root)?.strip_prefix('/')
    }
}
impl DomainRow {
    fn new(root: &str) -> Self {
        Self {
            domain: if root.is_empty() { "." } else { root }.into(),
            level: "unknown".into(),
            health: vec![Measurement::new("unresolved-host-edges", None)],
            ..Self::default()
        }
    }
    fn external(&mut self, markers: Vec<(&str, Vec<String>)>) {
        let levels: BTreeSet<_> = markers.iter().map(|r| r.0).collect();
        self.level = if levels.len() == 1 {
            markers[0].0.into()
        } else {
            self.missing.push("conflicting dialect evidence".into());
            "unknown".into()
        };
        self.witnesses.extend(markers.into_iter().flat_map(|m| m.1));
    }
    fn finish(&mut self) {
        use WorkflowTrack::*;
        let route = match self.level.as_str() {
            "L6" => Some(Upgrade),
            "L5" => Some(Bridge),
            "L4a" | "L4b" | "L4c" => Some(Import),
            "L3" | "L2" | "L1" | "L0b" | "L0a" => Some(Adopt),
            _ => None,
        };
        self.routes = route.into_iter().chain([Deslop]).collect();
        for v in [
            &mut self.witnesses,
            &mut self.missing,
            &mut self.published,
            &mut self.installed,
        ] {
            v.sort();
            v.dedup();
        }
    }
}

fn resolve_domain<'a>(project: &Project, raw: &'a str) -> Result<&'a str, WorkflowErrorCode> {
    use WorkflowErrorCode::{PrerequisiteMissing, UnsafePath};
    if raw == "." {
        return Ok("");
    }
    let (parents, leaf) = vibe_safefs::split_relative(raw).map_err(|_| UnsafePath)?;
    if parents
        .iter()
        .chain(std::iter::once(&leaf))
        .any(|seg| ignored(seg) || crate::slop::excluded(seg))
    {
        return Err(UnsafePath);
    }
    let refs: Vec<&str> = parents.iter().map(String::as_str).collect();
    let Some(parent) = project.dir_if_present(&refs).map_err(|_| UnsafePath)? else {
        return Err(PrerequisiteMissing);
    };
    match parent.child_kind(&leaf).map_err(|_| UnsafePath)? {
        Some(ChildKind::Directory) => Ok(raw),
        Some(ChildKind::Link | ChildKind::Special) => Err(UnsafePath),
        None | Some(ChildKind::Regular) => Err(PrerequisiteMissing),
    }
}

/// Observe exactly the supplied consumer and its nested domains, without starting a route.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
pub fn diagnose(root: &Path) -> Result<Diagnosis, WorkflowErrorCode> {
    diagnose_domain(root, None)
}
/// Observe a consumer or one validated relative domain, without starting a route.
/// ```
/// use std::path::Path;
/// use vibe_workflow::{diagnose::diagnose_domain, error::WorkflowErrorCode};
/// assert!(matches!(diagnose_domain(Path::new("."), Some("../escape")), Err(WorkflowErrorCode::UnsafePath)));
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
pub fn diagnose_domain(root: &Path, domain: Option<&str>) -> Result<Diagnosis, WorkflowErrorCode> {
    let project = Project::open(root).map_err(|_| WorkflowErrorCode::UnsafePath)?;
    diagnose_held_domain(&project, domain)
}
/// Diagnose a consumer using its existing workspace grant.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub fn diagnose_held(project: &Project) -> Result<Diagnosis, WorkflowErrorCode> {
    diagnose_held_domain(project, None)
}
/// Diagnose a consumer or one validated relative domain using its existing workspace grant.
/// ```
/// use std::path::Path;
/// use vibe_workflow::{diagnose::diagnose_held_domain, error::WorkflowErrorCode};
/// if let Ok(p) = vibe_safefs::Project::open(Path::new(".")) {
///     assert!(matches!(diagnose_held_domain(&p, Some("../escape")), Err(WorkflowErrorCode::UnsafePath)));
/// }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
pub fn diagnose_held_domain(
    project: &Project,
    domain: Option<&str>,
) -> Result<Diagnosis, WorkflowErrorCode> {
    use WorkflowErrorCode::UnsafePath;
    if !project.original_ancestry_matches() {
        return Err(UnsafePath);
    }
    let selected = domain.map(|raw| resolve_domain(project, raw)).transpose()?;
    let dir = project.root_dir().map_err(|_| UnsafePath)?;
    let mut tree = Tree::default();
    tree.walk(project, &dir, "");
    let mut roots = BTreeSet::from([String::new()]);
    let mut native = BTreeMap::new();
    let mut cargo_dirs = BTreeSet::new();
    let mut other_triggers = BTreeSet::new();
    for path in &tree.files {
        let (base, name) = path.rsplit_once('/').unwrap_or(("", path));
        if name == "Cargo.toml" {
            cargo_dirs.insert(base.to_owned());
        } else if matches!(
            name,
            "vibe.toml" | "package.json" | "go.mod" | "pyproject.toml"
        ) {
            other_triggers.insert(base.to_owned());
            roots.insert(base.into());
        }
        if let Some(cohort) = crate::tracks::adopt::cohort_marker(path) {
            other_triggers.insert(cohort.to_owned());
            roots.insert(cohort.into());
        }
        if name == "vibe.toml" {
            native.insert(
                base.to_owned(),
                project
                    .read_source_bytes(path)
                    .ok()
                    .flatten()
                    .and_then(|b| Manifest::parse_str(std::str::from_utf8(&b).ok()?).ok()),
            );
        }
    }
    for d in &tree.dirs {
        for cand in ["/openspec", "/.specify", "/.kiro/specs"]
            .into_iter()
            .filter_map(|s| d.strip_suffix(s))
            .filter(|c| !tree.markers(c).is_empty())
        {
            other_triggers.insert(cand.to_owned());
            roots.insert(cand.to_owned());
        }
    }
    let workspaces: BTreeMap<_, _> = cargo_dirs
        .iter()
        .filter_map(|r| Some((r.clone(), cargo_workspace_members(project, r)?)))
        .collect();
    for dir in cargo_dirs {
        if dir.is_empty() || other_triggers.contains(&dir) {
            roots.insert(dir);
            continue;
        }
        let folded = workspaces.iter().any(|(ws_root, (members, exclude))| {
            ws_root != &dir
                && local(ws_root, &dir)
                    .is_some_and(|rel| cargo_workspace_matches(rel, members, exclude))
        });
        if !folded {
            roots.insert(dir);
        }
    }
    let mut mounts: BTreeMap<String, Vec<(&str, Vec<String>)>> = BTreeMap::new();
    let mut bindings = BTreeMap::<_, Vec<_>>::new();
    let mut boundaries = roots.clone();
    for (base, m) in native.iter().filter_map(|(b, m)| Some((b, m.as_ref()?))) {
        for (selector, dialect) in dialect_rows(m) {
            let source = join(base, selector.selector().path());
            let mount = join(base, &mount_directory(&dialect.mount));
            let level = match dialect.dialect.as_str() {
                "openspec" => "L4a",
                "speckit" => "L4b",
                "kiro" => "L4c",
                _ => "unknown",
            };
            let physical = if source == *base {
                tree.markers(base)
                    .into_iter()
                    .find(|r| r.0 == level)
                    .map(|r| r.1)
                    .unwrap_or_default()
            } else if tree.dirs.contains(&source) {
                vec![source.clone()]
            } else {
                vec![]
            };
            let effective = if physical.is_empty() {
                "unknown"
            } else {
                level
            };
            let key = if source == *base { &mount } else { &source }.clone();
            let marker = source == *base && level == "L4a";
            let directory = join(&source, if marker { "openspec" } else { "." });
            bindings
                .entry(key.clone())
                .or_default()
                .push((directory, dialect));
            mounts.entry(key).or_default().push((
                effective,
                [vec![join(base, "vibe.toml"), source.clone()], physical].concat(),
            ));
            if source != *base {
                boundaries.insert(source);
            }
            boundaries.insert(mount);
        }
    }
    let partition = Partition::build(&tree, &boundaries);
    let preview_ctx = PreviewContext::default();
    let root_row = |base: &str, markers: Vec<(&str, Vec<String>)>| {
        let d = Domain {
            project,
            root: base,
            tree: &tree,
            boundaries: &boundaries,
            partition: &partition,
        };
        let mut row = DomainRow::new(base);
        row.missing.extend(d.errors().map(str::to_owned));
        if row.missing.is_empty() {
            row.active_changes = Some(
                d.files()
                    .filter_map(|(path, rel)| {
                        let id = rel
                            .strip_prefix("vibevm/vibespecs/changes/")?
                            .strip_suffix("/change.toml")?;
                        let dir = path.strip_suffix("/change.toml")?;
                        (!id.contains('/') && !tree.files.contains(&format!("{dir}/closure.toml")))
                            .then(|| id.to_owned())
                    })
                    .collect(),
            );
        }
        if row.missing.is_empty() {
            if let Some(m) = native.get(base) {
                row.witnesses.push(join(base, "vibe.toml"));
                if let Some(m) = m {
                    evidence::native(&d, m, &mut row);
                } else {
                    row.missing.push("invalid consumer manifest".into());
                }
            } else if !markers.is_empty() {
                row.external(markers.clone());
            } else {
                row.level = d.source_level(&mut row).into();
            }
            import::attach(
                &d,
                &mut row,
                &markers,
                |source| bindings.values().flatten().any(|(s, _)| s == source),
                &preview_ctx,
            );
        }
        crate::tracks::adopt::attach(project, base, &tree.files, &mut row);
        catalog(&d, &mut row);
        row.finish();
        row
    };
    let mount_row = |id: &str, m: Vec<(&str, Vec<String>)>| {
        let mut row = DomainRow::new(id);
        row.external(m);
        if matches!(row.level.as_str(), "L4a" | "L4b" | "L4c")
            && let Some([(source, d)]) = bindings.get(id).map(Vec::as_slice)
        {
            let domain = Domain {
                project,
                root: source,
                tree: &tree,
                boundaries: &boundaries,
                partition: &partition,
            };
            import::preview(
                &domain,
                &mut row,
                source,
                Some((&d.dialect, &d.edition)),
                &preview_ctx,
            );
        }
        if row.level == "unknown" && row.missing.is_empty() {
            row.missing.push("unconfirmed dialect declaration".into());
        }
        row.finish();
        row
    };
    let scoped = native.len() + mounts.len();
    let mounted = !mounts.is_empty();
    let mut domains = Vec::new();
    if let Some(target) = selected {
        if !native.contains_key(target)
            && let Some(mut m) = mounts.remove(target)
        {
            if roots.contains(target) {
                m.extend(tree.markers(target));
            }
            domains.push(mount_row(target, m));
        } else {
            domains.push(root_row(target, tree.markers(target)));
        }
    } else {
        for base in &roots {
            let markers = tree.markers(base);
            if !native.contains_key(base) && mounts.contains_key(base) {
                mounts.entry(base.clone()).or_default().extend(markers);
                continue;
            }
            domains.push(root_row(base, markers));
        }
        for (id, m) in mounts {
            domains.push(mount_row(&id, m));
        }
    }
    if domains.len() <= 1 {
        if let Some(row) = domains.first_mut() {
            crate::slop::attach(project, row);
        }
    } else {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let workers = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
            .min(domains.len());
        let names: Vec<&str> = domains.iter().map(|d| d.domain.as_str()).collect();
        let results: Vec<_> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    s.spawn(|| {
                        std::iter::from_fn(|| {
                            let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let &name = names.get(idx)?;
                            Some((idx, crate::slop::snapshot_held(project, name, "")))
                        })
                        .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        for (idx, res) in results.into_iter().flatten() {
            if let Some(row) = domains.get_mut(idx) {
                match res {
                    Ok(snapshot) => row.snapshot = Some(snapshot),
                    Err(code) => row.missing.push(format!("slop snapshot: {code}")),
                }
            }
        }
    }
    domains.sort_by(|a, b| a.domain.cmp(&b.domain));
    let mixed = selected.is_none()
        && (scoped > 1
            || mounted && domains.len() > 1
            || domains.windows(2).any(|s| s[0].level != s[1].level));
    if !project.original_ancestry_matches() {
        return Err(UnsafePath);
    }
    Ok(Diagnosis {
        schema: 1,
        project_binding: crate::tracks::selection::project_binding(project)?,
        mixed,
        domains,
    })
}

fn catalog(d: &Domain<'_>, row: &mut DomainRow) {
    if !d.tree.dirs.contains(&join(d.root, "vibevm")) {
        return;
    }
    for group in [SDD_GROUP, LEGACY_GROUP] {
        let base = join(d.root, &format!("vibevm/vibepacks/{group}/vibesdd"));
        let Ok(dir) = d.project.dir(&base.split('/').collect::<Vec<_>>(), false) else {
            continue;
        };
        for version in d.project.child_names(&dir).unwrap_or_default() {
            let path = format!("{base}/{version}/vibe.toml");
            if d.text(&path)
                .and_then(|s| Manifest::parse_str(&s).ok()?.package)
                .is_some_and(|p| {
                    p.group.as_str() == group
                        && p.name == "vibesdd"
                        && p.kind == PackageKind::Flow
                        && version == format!("v{}", p.version)
                })
            {
                row.published.push(path);
            }
        }
    }
}

/// Recompute the immutable source digest from held reads; the record's claim by itself is not a content binding.
fn installed(
    project: &Project,
    row: &LockedPackage,
    found: &mut Vec<String>,
    footprint: &mut BTreeMap<String, Option<String>>,
) -> Option<bool> {
    let base = vibedeps::slot_rel_path(&row.group, "vibesdd", &row.version);
    if row.materialization.is_in_place() {
        return None;
    }
    let dir = project
        .dir(&base.split('/').collect::<Vec<_>>(), false)
        .ok()?;
    let read = |path: &str| project.read_source_bytes_in(&dir, path).ok().flatten();
    let file = vibedeps::SLOT_RECORD_FILENAME;
    let record = vibedeps::read_slot_record_bytes(&dir.join(file), &read(file)?).ok()?;
    if record.source_hash != row.content_hash {
        return Some(false);
    }
    let mut digest = Sha256::new();
    let mut payload = BTreeMap::new();
    for f in &record.files {
        let bytes = read(&f.path)?;
        if vibedeps::sha256_bytes(&bytes) != f.sha256 {
            return Some(false);
        }
        payload.insert(f.path.as_str(), bytes);
    }
    let expected = match record.spec_format {
        SpecFormat::Mixed => row.content_hash.as_str(),
        _ => record.derived_hash.as_deref()?,
    };
    let mut files: Vec<_> = record.files.iter().map(|f| f.path.as_str()).collect();
    // Legacy source hashes use path components; transformed slots use record order.
    if matches!(record.spec_format, SpecFormat::Mixed) && expected.starts_with("sha256:") {
        files.sort_by(|a, b| Path::new(a).cmp(Path::new(b)));
    }
    for path in files {
        for part in [path.as_bytes(), &[0], payload.get(path)?.as_slice(), &[0]] {
            digest.update(part);
        }
    }
    (format!("sha256:{:x}", digest.finalize()) == expected).then_some(())?;
    for f in &record.files {
        let file = format!("{base}/{}", f.path);
        for parent in Path::new(&file)
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(&base))
        {
            footprint.insert(parent.to_str()?.to_owned(), None);
        }
        footprint.insert(file, Some(f.sha256.clone()));
    }
    let m = Manifest::parse_str(std::str::from_utf8(payload.get("vibe.toml")?).ok()?).ok()?;
    let p = m.package?;
    if p.group != row.group || p.name != row.name || p.kind != row.kind || p.version != row.version
    {
        return Some(false);
    }
    let [process] = m
        .processes
        .iter()
        .filter(|p| p.name == "vibesdd")
        .collect::<Vec<_>>()[..]
    else {
        return Some(false);
    };
    let body = std::str::from_utf8(payload.get(process.path.as_str())?).ok()?;
    vibe_dialect::process::authored::parse("vibesdd", body, Some(&[])).ok()?;
    found.push(format!("{base}/{}", process.path));
    let mut current = !m.skills.is_empty();
    for skill in m.skills {
        let prefix = format!("{}/", skill.path.to_str()?);
        let owned: Vec<_> = payload
            .iter()
            .filter_map(|(p, b)| Some((p.strip_prefix(&prefix)?, b)))
            .collect();
        if !owned.iter().any(|(p, _)| *p == "SKILL.md") {
            current = false;
            continue;
        }
        let mut matched = false;
        for agent in [".agents", ".claude", ".opencode", ".qwen"] {
            let dest = format!("{agent}/skills/{}", skill.name);
            let Some(skill_dir) = project
                .dir_if_present(&dest.split('/').collect::<Vec<_>>())
                .ok()?
            else {
                continue;
            };
            let mut ok = true;
            for (p, b) in &owned {
                if project.read_source_bytes_in(&skill_dir, p).ok()?.as_ref() != Some(*b) {
                    ok = false;
                }
            }
            if ok {
                matched = true;
                found.push(format!("{dest}/SKILL.md"));
            } else {
                current = false;
            }
        }
        current &= matched;
    }
    Some(current)
}
