//! Native adoption, installed material, revision-bound resolution and fact health.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");
use super::*;
use progress_core::{
    evidence::{Evidence, EvidenceProvider, TerminalCounts},
    model::State,
    parse::parse_document,
    terminal::{fact_address, fact_marker, resolve_terminal},
};
use ring::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::Component,
    process::Command,
};
use vibe_core::{PackageKind, manifest::Lockfile};
use vibe_workspace::vibedeps;
const SPECS: &str = "vibevm/vibespecs";
#[derive(Default)]
struct Health {
    counts: Option<(String, u64, u64)>,
    evidence: BTreeMap<String, Evidence>,
}
impl EvidenceProvider for Health {
    fn evidence_for(&self, unit: &str) -> Option<Evidence> {
        self.evidence.get(unit).cloned()
    }
}
fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "core.untrackedCache=false"])
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}
fn revision(root: &Path) -> Option<String> {
    let status = ["status", "--porcelain=v1", "-z", "-uall", "--", "."];
    if !git(root, &status)?.is_empty()
        || git(root, &["ls-files", "-v", "-z", "--", "."])?
            .split(|b| *b == 0)
            .any(|s| !s.is_empty() && !s.starts_with(b"H "))
    {
        return None;
    }
    let head = git(root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    Some(String::from_utf8(head).ok()?.trim_end().into())
}
fn matches_git_blob_oid(kind: &str, mode: u32, oid: &str, bytes: &[u8]) -> bool {
    if kind != "blob" || !matches!(mode, 0o100644 | 0o100755) {
        return false;
    }
    let header = format!("blob {}\0", bytes.len());
    match oid.len() {
        40 => {
            let mut ctx = Context::new(&SHA1_FOR_LEGACY_USE_ONLY);
            ctx.update(header.as_bytes());
            ctx.update(bytes);
            let d = ctx.finish();
            d.as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                == oid
        }
        64 => {
            let mut hasher = Sha256::new();
            hasher.update(header.as_bytes());
            hasher.update(bytes);
            format!("{:x}", hasher.finalize()) == oid
        }
        _ => false,
    }
}
fn health(
    d: &Domain<'_>,
    project: &Project,
    rev: &str,
    manifest: &str,
    lock: Option<&str>,
    derived: &BTreeMap<String, Option<String>>,
) -> Option<Health> {
    let root = project.root_path();
    let config = project.read_source_bytes("specmap.toml").ok()??;
    let cfg: toml::Table = toml::from_str(std::str::from_utf8(&config).ok()?).ok()?;
    let prefix = format!("spec://{}/", cfg.get("namespace")?.as_str()?);
    let safe = |s: &str| {
        Path::new(s)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            && !s.contains(['\\', ':'])
            && d.owns(&join(d.root, s))
    };
    let keys = [
        "scan_roots",
        "spec_roots",
        "root_spec_docs",
        "schema_roots",
        "schema_vocabulary",
    ];
    let mut root_scan = false;
    for key in keys {
        if let Some(v) = cfg.get(key) {
            let paths = v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]);
            for p in paths {
                let p = p.as_str()?.trim_end_matches("/*");
                if key == "scan_roots" && p == "." {
                    root_scan = true;
                } else if !safe(p) || p.split('/').any(ignored) {
                    return None;
                }
            }
        }
    }
    if let Some(ext) = cfg.get("external_specs") {
        for e in ext.as_array()? {
            let path = e.get("root")?.as_str()?;
            if !safe(path) || derived.get(path) != Some(&None) {
                return None;
            }
        }
    }
    let (map, w) = vibe_trace::docscan::observed_host_map(root).ok()?;
    if w.incomplete {
        return None;
    }
    let tree = git(root, &["ls-tree", "-r", "-t", "-z", rev, "--", "."])?;
    let mut entries = BTreeMap::new();
    for row in tree.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (fields, name) = std::str::from_utf8(row).ok()?.split_once('\t')?;
        let mut f = fields.split(' ');
        let mode = u32::from_str_radix(f.next()?, 8).ok()?;
        entries.insert(name, (mode, f.next()?, f.next()?));
    }
    let matches_blob = |p: &str, bytes: &[u8]| -> bool {
        entries
            .get(p)
            .is_some_and(|&(mode, kind, oid)| matches_git_blob_oid(kind, mode, oid, bytes))
    };
    if !matches_blob("specmap.toml", &config) || !matches_blob("vibe.toml", manifest.as_bytes()) {
        return None;
    }
    if let Some(lock) = lock
        && !matches_blob("vibe.lock", lock.as_bytes())
    {
        return None;
    }
    let metadata = |p: &Path| root_scan && (p.starts_with(".git") || p.starts_with(".vibe"));
    let mut children = BTreeMap::<&Path, BTreeSet<&Path>>::new();
    for (p, seen) in &w.membership {
        let s = p.to_str()?;
        if metadata(p)
            || (root_scan && s.is_empty() && *seen == root.metadata().ok()?.file_type().into())
        {
            continue;
        }
        if !safe(s)
            || d.tree.errors.iter().any(|e| {
                let path = join(d.root, s);
                path == *e || local(e, &path).is_some()
            })
        {
            return None;
        }
        match std::fs::symlink_metadata(root.join(p)) {
            Ok(m)
                if (m.is_dir() || m.is_file())
                    && *seen == m.file_type().into()
                    && ((root_scan
                        && m.is_dir()
                        && !entries.contains_key(s)
                        && !derived.contains_key(s))
                        || derived.get(s).is_some_and(|v| v.is_none() == m.is_dir())
                        || entries.get(s).is_some_and(|(mode, _, _)| {
                            matches!(mode, 0o040000) == m.is_dir()
                        })) =>
            {
                children.entry(p.parent()?).or_default().insert(p);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && !entries.contains_key(s)
                    && !derived.contains_key(s)
                    && format!("{seen:?}") == "Absent" => {}
            _ => return None,
        }
    }
    let mut by_parent = HashMap::<&Path, BTreeSet<&Path>>::new();
    let all = entries
        .keys()
        .map(Path::new)
        .chain(derived.keys().map(Path::new));
    for p in all.filter(|p| !metadata(p)) {
        if let Some(parent) = p.parent() {
            by_parent.entry(parent).or_default().insert(p);
        }
    }
    let empty = BTreeSet::<&Path>::new();
    let mut dirs = BTreeSet::new();
    for dir in &w.directories {
        if metadata(dir) {
            continue;
        }
        if !dirs.insert(dir) && !root_scan {
            return None;
        }
        let segs: Vec<_> = dir
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<_>>()?;
        let held = project.dir(&segs, false).ok()?;
        let got: BTreeSet<_> = project
            .child_names(&held)
            .ok()?
            .into_iter()
            .map(|n| dir.join(n))
            .filter(|p| !metadata(p))
            .collect();
        let recorded = children.get(dir.as_path()).unwrap_or(&empty);
        let tracked = by_parent.get(dir.as_path()).unwrap_or(&empty);
        if got.iter().map(|p| p.as_path()).collect::<BTreeSet<_>>() != *recorded
            || !tracked.is_subset(recorded)
            || (!root_scan && tracked != recorded)
        {
            return None;
        }
    }
    let mut verified_blobs = HashSet::<(&str, &str, Option<u32>)>::new();
    for b in &w.blobs {
        let p = b.path.to_str()?;
        let key = (p, b.sha256.as_str(), b.mode);
        if verified_blobs.contains(&key) {
            continue;
        }
        let bytes = project.read_source_bytes(p).ok()??;
        if !safe(p)
            || vibedeps::sha256_bytes(&bytes) != b.sha256
            || !match derived.get(p) {
                Some(Some(hash)) => *hash == b.sha256,
                _ => b.mode? == entries.get(p)?.0 && matches_blob(p, &bytes),
            }
        {
            return None;
        }
        verified_blobs.insert(key);
    }
    let (mut h, mut total, mut missing, mut units) = (Health::default(), 0, 0, BTreeMap::new());
    for u in map.specUnits.iter().filter(|u| u.uri.starts_with(&prefix)) {
        if units
            .insert(&u.uri, format!("{}#{}", u.file, u.anchor))
            .is_some()
        {
            return None;
        }
    }
    for edge in map.edges.iter().filter(|e| e.uri.starts_with(&prefix)) {
        total += 1;
        if let Some(key) = units.get(&edge.uri) {
            let ev = h.evidence.entry(key.clone()).or_default();
            match serde_json::to_value(&edge.verb).ok()?.as_str()? {
                "implements" => ev.implements += 1,
                "verifies" => ev.verifies += 1,
                _ => {}
            }
        } else {
            missing += 1;
        }
    }
    if total > 0 {
        h.counts = Some((join(d.root, "specmap.toml"), missing, total));
    }
    Some(h)
}

pub(super) fn native(d: &Domain<'_>, manifest: &Manifest, row: &mut DomainRow) {
    if manifest.consumer_node().is_none() {
        row.missing.push("consumer project".into());
        return;
    }
    row.project_process = manifest.default_process().map(str::to_owned);
    let parts: Vec<_> = d.root.split_terminator('/').collect();
    let Ok(project) = d.project.subproject(&parts) else {
        return;
    };
    let root = project.root_path();
    let reqs = &manifest.requires;
    let is_sdd = |name: &str, g: &str| name == "vibesdd" && is_vibesdd_group(g);
    let requirements: Vec<_> = reqs
        .packages
        .iter()
        .filter(|r| {
            r.group
                .as_ref()
                .is_some_and(|g| is_sdd(&r.name, g.as_str()))
        })
        .collect();
    let has_specmap = d.tree.files.contains(&join(d.root, "specmap.toml"));
    let need_rev = !requirements.is_empty() || has_specmap;
    let rev = need_rev.then(|| revision(root)).flatten();
    let man = d.text(&join(d.root, "vibe.toml"));
    let lock = d.text(&join(d.root, "vibe.lock"));
    let parsed = lock.as_deref().and_then(|s| Lockfile::parse_str(s).ok());
    let pins: Vec<_> = parsed
        .iter()
        .flat_map(|l| &l.packages)
        .filter(|p| is_sdd(&p.name, p.group.as_str()))
        .collect();
    let mut paths = Vec::new();
    let mut footprint = BTreeMap::new();
    let snapshot = |paths: &mut Vec<_>, footprint: &mut BTreeMap<_, _>| match pins.as_slice() {
        [p] if p.kind == PackageKind::Flow => installed(&project, p, paths, footprint),
        _ => None,
    };
    let current = snapshot(&mut paths, &mut footprint);
    let mut h = rev
        .as_deref()
        .and_then(|r| health(d, &project, r, man.as_deref()?, lock.as_deref(), &footprint))
        .unwrap_or_default();
    let mut again = Vec::new();
    let mut after = BTreeMap::new();
    let stable = need_rev
        && snapshot(&mut again, &mut after) == current
        && after == footprint
        && again == paths
        && man == d.text(&join(d.root, "vibe.toml"))
        && lock == d.text(&join(d.root, "vibe.lock"))
        && rev == revision(root)
        && man
            .as_deref()
            .and_then(|s| Manifest::parse_str(s).ok())
            .as_ref()
            == Some(manifest);
    if !stable || (lock.is_none() && d.tree.files.contains(&join(d.root, "vibe.lock"))) {
        h = Health::default();
    }
    row.health[0] = Measurement::new("unresolved-host-edges", h.counts.clone());
    row.installed = paths.into_iter().map(|p| join(d.root, &p)).collect();
    let specs = join(d.root, SPECS);
    let old = "1.0.14".parse().ok();
    let first = "1.0.15".parse().ok();
    let level = match requirements.as_slice() {
        [] if d.tree.dirs.contains(&specs)
            && reqs.path_packages.iter().all(|p| p.name != "vibesdd")
            && reqs.git_packages.iter().all(|p| p.name != "vibesdd") =>
        {
            row.witnesses.push(specs);
            "L5"
        }
        [req] if req.kind.is_none_or(|k| k == PackageKind::Flow) && stable => {
            if old.as_ref().is_some_and(|v| req.version.matches(v))
                && first.as_ref().is_some_and(|v| !req.version.matches(v))
            {
                "L6"
            } else {
                match pins.as_slice() {
                    [] if parsed.is_some() => "L6",
                    [p] if req.group.as_ref() != Some(&p.group)
                        || !req.version.matches(&p.version)
                        || first.as_ref().is_some_and(|v| p.version < *v)
                        || current == Some(false) =>
                    {
                        "L6"
                    }
                    [_] if current == Some(true)
                        && row.project_process.as_deref() == Some("vibesdd")
                        && h.counts.as_ref().is_some_and(|c| c.1 == 0)
                        && old.as_ref().is_some_and(|v| !req.version.matches(v)) =>
                    {
                        "L7"
                    }
                    _ => "unknown",
                }
            }
        }
        _ => "unknown",
    };
    row.level = level.into();
    if level == "L7" {
        row.witnesses.push(join(d.root, "specmap.toml"));
    }
    if level == "unknown" {
        row.missing
            .push("incomplete or conflicting native adoption evidence".into());
    }
    if matches!(level, "L6" | "L7") && parsed.is_some() {
        row.witnesses.push(join(d.root, "vibe.lock"));
        row.witnesses.extend(row.installed.clone());
    }
    for (path, rel) in d.files() {
        if let Some(id) = rel
            .strip_prefix("vibevm/vibespecs/changes/")
            .and_then(|p| p.strip_suffix("/change.toml"))
            && !id.contains('/')
            && let Some(p) = d
                .text(path)
                .and_then(|s| toml::from_str::<toml::Table>(&s).ok())
                .and_then(|t| Some(t.get("metadata")?.get("process")?.as_str()?.to_owned()))
        {
            row.change_overrides.insert(id.into(), p);
        }
    }
    if matches!(level, "L5" | "L6" | "L7") {
        facts(d, &h, row);
    }
}

fn facts(d: &Domain<'_>, h: &Health, row: &mut DomainRow) {
    let mut counts = TerminalCounts::default();
    let mut void = 0;
    let mut invalid = Vec::new();
    let mut seen = BTreeSet::new();
    let mut complete = d.tree.dirs.contains(&join(d.root, SPECS));
    for (path, rel) in d.files().filter(|(_, r)| {
        r.starts_with("vibevm/vibespecs/") && (r.ends_with(".md") || r.ends_with(".xml"))
    }) {
        let doc = (|| {
            let raw = d.text(path)?;
            let (stem, ext) = rel.rsplit_once('.')?;
            if !seen.insert(stem.to_owned()) {
                return None;
            }
            let text = if ext == "xml" { xml_facts(&raw)? } else { raw };
            Some(parse_document(rel, &text))
        })();
        let Some(doc) = doc else {
            complete = false;
            continue;
        };
        if doc.issues.iter().any(|i| {
            i.severity == progress_core::doc::Severity::Error && !i.message.contains("void fact")
        }) {
            complete = false;
        }
        for f in doc.blocks.iter().flat_map(|b| &b.facts) {
            let Some(addr) = fact_address(&doc, f) else {
                continue;
            };
            let marker = fact_marker(&doc, f);
            if marker.is_some_and(|m| m.state == State::Void) {
                void += 1;
                if f.requirements.is_some() {
                    invalid.push(join(d.root, &addr));
                }
                continue;
            }
            if let Some(m) = marker {
                counts.observe(resolve_terminal(&addr, m, f.requirements.as_ref(), h).outcome);
            } else if f.requirements.is_none() {
                counts.unclassified += 1;
            } else {
                complete = false;
            }
        }
    }
    let total = (counts.classified + counts.unclassified + void) as u64;
    for (name, count) in [
        ("classified", counts.classified),
        ("terminal", counts.terminal),
        ("pending", counts.pending),
        ("unclassified", counts.unclassified),
        ("void", void),
        ("invalid-requires-on-void", invalid.len()),
    ] {
        row.health.push(Measurement::new(
            name,
            complete.then(|| (join(d.root, SPECS), count as u64, total)),
        ));
    }
    for fact in invalid {
        row.health
            .push(Measurement::new("requires-on-void", Some((fact, 1, 1))));
    }
}

/// Extract fact-owned annotations, not prose resembling markup. Keep invalid void
/// requirements intact for progress-core (the strict native converter rejects them).
fn xml_facts(mut text: &str) -> Option<String> {
    let mut out = String::new();
    let mut stack = Vec::new();
    let mut rooted = false;
    let mut scratch = String::new();
    while let Some((_, tail)) = text.split_once('<') {
        text = tail;
        if let Some(rest) = [("!--", "-->"), ("![CDATA[", "]]>"), ("?", "?>")]
            .into_iter()
            .find_map(|(o, c)| text.strip_prefix(o).map(|s| s.split_once(c)))
        {
            text = rest?.1;
            continue;
        }
        let end = text
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
            .unwrap_or(text.len());
        if let Some(s) = text.strip_prefix('/') {
            let (name, rest) = s.split_once('>')?;
            if stack.pop() != Some(name.trim()) {
                return None;
            }
            text = rest;
            continue;
        }
        let name = text.get(..end)?;
        if name.is_empty() || name.starts_with('!') {
            return None;
        }
        if stack.is_empty() {
            if rooted || name != "spec" {
                return None;
            }
            rooted = true;
        }
        let tail = &text[end..];
        if name != "fact"
            && let Some(after) = tail.strip_prefix('>')
        {
            text = after;
            stack.push(name);
            continue;
        }
        if name != "fact"
            && let Some(after) = tail.strip_prefix("/>")
        {
            text = after;
            continue;
        }
        let slice = tail.get(..tag_end(tail)?)?;
        scratch.clear();
        scratch.push_str("<status");
        scratch.push_str(slice);
        let attrs = progress_core::element::lex_element(&scratch, 0)?;
        if !attrs.errors.is_empty() {
            return None;
        }
        text = &text[end + attrs.tag_len - "<status".len()..];
        let attr = |k: &str| {
            attrs
                .attrs
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        if attr("fact") == Some("true") || name == "fact" {
            let id = if name == "fact" { attr("id")? } else { name };
            out.push_str(&format!("@fact:{id} fact"));
            if let Some(r) = attr("requires") {
                out.push_str(&format!(" @requires:{r}"));
            }
            if let Some(s) = attr("status") {
                out.push_str(&format!(" @status:{s}"));
            }
            out.push_str("\n\n");
        }
        if !attrs.self_closing {
            stack.push(name);
        }
    }
    (rooted && stack.is_empty()).then_some(out)
}
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            None if c == '>' => return Some(i + 1),
            _ => {}
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_git_blob_oid_checks_sha1_sha256_and_rejects_non_blobs() {
        let sha1 = "b6fc4c620b67d95f953a5c1c1230aaab5db5a1b0";
        let sha256 = format!("{:x}", Sha256::digest(b"blob 5\0hello"));
        assert!(matches_git_blob_oid("blob", 0o100644, sha1, b"hello"));
        assert!(matches_git_blob_oid("blob", 0o100755, &sha256, b"hello"));
        assert!(!matches_git_blob_oid("tree", 0o100644, sha1, b"hello"));
        for m in [0o120000, 0o040000, 0o160000] {
            assert!(!matches_git_blob_oid("blob", m, sha1, b"hello"));
        }
        assert!(!matches_git_blob_oid("blob", 0o100644, sha1, b"world"));
        assert!(!matches_git_blob_oid("blob", 0o100644, &sha256, b"world"));
        assert!(!matches_git_blob_oid("blob", 0o100644, "dead", b"hello"));
    }
}
