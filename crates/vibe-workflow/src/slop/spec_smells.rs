//! Addressed prose, declared fact kinds and observed incoming edges.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");
use super::*;
use progress_core::{
    model::{ArtifactKind, ArtifactRequirements, State},
    parse::parse_document,
    terminal::fact_marker,
};
use std::collections::{HashMap, HashSet};
use vibe_specdoc::xml_data::{DataInspection, InspectionLimits, inspect_xml_data};

fn tag_end(rest: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in rest.bytes().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i + 1),
            None => {}
        }
    }
    None
}
struct Unit {
    hit: Hit,
    fact: bool,
    void: bool,
    has_requires: bool,
    req: Option<ArtifactRequirements>,
}
type Edges = Vec<(Hit, String)>;
fn edges(project: &Project, files: &Files) -> Option<Edges> {
    let cfg: toml::Table = toml::from_str(files.get("specmap.toml")?).ok()?;
    if cfg.contains_key("external_specs") {
        return None;
    }
    for key in [
        "scan_roots",
        "spec_roots",
        "root_spec_docs",
        "schema_roots",
        "schema_vocabulary",
    ] {
        if let Some(v) = cfg.get(key) {
            for val in v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]) {
                let path = val.as_str()?.trim_end_matches("/*");
                if vibe_safefs::split_relative(path).is_err() || path.split('/').any(excluded) {
                    return None;
                }
            }
        }
    }
    let (map, w) = vibe_trace::docscan::observed_host_map(project.root_path()).ok()?;
    if w.incomplete {
        return None;
    }
    let mut verified_blobs = HashSet::<(&Path, &str)>::new();
    for b in &w.blobs {
        let key = (b.path.as_path(), b.sha256.as_str());
        if verified_blobs.contains(&key) {
            continue;
        }
        let ok = b
            .path
            .to_str()
            .and_then(|p| {
                files
                    .get(p)
                    .map(|s| sha256_bytes(s.as_bytes()))
                    .or_else(|| {
                        project
                            .read_source_bytes(p)
                            .ok()
                            .flatten()
                            .map(|bytes| sha256_bytes(&bytes))
                    })
            })
            .is_some_and(|digest| digest == b.sha256);
        if !ok {
            return None;
        }
        verified_blobs.insert(key);
    }
    map.edges
        .into_iter()
        .filter(|e| files.contains_key(&e.file))
        .map(|e| {
            let verb = serde_json::to_value(e.verb).ok()?.as_str()?.to_owned();
            let src = files.get(&e.file)?;
            let start = src
                .split_inclusive('\n')
                .take(usize::try_from(e.line.checked_sub(1)?).ok()?)
                .map(str::len)
                .sum();
            let line = src.get(start..)?.lines().next()?;
            Some((
                Hit::new(
                    &e.file,
                    start,
                    line,
                    &e.uri,
                    &format!("{}:{verb}:{}", e.fromSymbol, e.uri),
                ),
                e.fromSymbol,
            ))
        })
        .collect()
}
fn inventory(files: &Files) -> Option<Vec<Unit>> {
    let cfg = files
        .get("specmap.toml")
        .map(|s| toml::from_str::<toml::Table>(s))
        .transpose()
        .ok()?
        .unwrap_or_default();
    let ns = cfg
        .get("namespace")
        .and_then(|v| v.as_str())
        .unwrap_or("project");
    let mut units = vec![];
    let mut uris = BTreeSet::new();
    for (path, s) in files {
        let Some((stem, ext)) = path.rsplit_once('.') else {
            continue;
        };
        if !matches!(ext, "md" | "xml") {
            continue;
        }
        let Some(rel) = stem
            .strip_prefix("vibevm/vibespecs/")
            .or_else(|| stem.strip_prefix("spec/"))
        else {
            continue;
        };
        let (dir, name) = rel
            .rsplit_once('/')
            .map_or(("", rel), |(d, n)| (&rel[..d.len() + 1], n));
        let mut parts = name.split('-');
        let canonical = match (parts.next(), parts.next()) {
            (Some(k @ ("PROP" | "FEAT")), Some(n)) if n.bytes().all(|b| b.is_ascii_digit()) => {
                format!("{k}-{n}")
            }
            _ => name.into(),
        };
        let mut add = |id: &str, body: &str, start: usize, fact, void, has_requires, req| {
            let uri = format!("spec://{ns}/{dir}{canonical}#{id}");
            if !uris.insert(uri.clone()) {
                return None;
            }
            units.push(Unit {
                hit: Hit::new(path, start, body, &uri, id),
                fact,
                void,
                has_requires,
                req,
            });
            Some(())
        };
        if ext == "xml" {
            if !matches!(
                inspect_xml_data(s.as_bytes(), InspectionLimits::unlimited()).inspection(),
                DataInspection::Available(_)
            ) {
                return None;
            }
            let mut cursor = 0;
            let mut scratch = String::new();
            while let Some(i) = s[cursor..].find('<') {
                let start = cursor + i;
                let t = &s[start + 1..];
                if let Some(end) = [("!--", "-->"), ("![CDATA[", "]]>"), ("?", "?>")]
                    .iter()
                    .find_map(|(p, e)| t.starts_with(p).then_some(*e))
                {
                    cursor = start + 1 + t.find(end)? + end.len();
                    continue;
                }
                let name = &t[..t.find([' ', '\t', '\n', '\r', '/', '>'])?];
                if name.is_empty() {
                    cursor = start + 1 + t.find('>')? + 1;
                    continue;
                }
                let rest = &t[name.len()..];
                let end = tag_end(rest)?;
                scratch.clear();
                scratch.push_str("<status");
                scratch.push_str(&rest[..end]);
                let tag = progress_core::element::lex_element(&scratch, 0)?;
                if !tag.errors.is_empty() {
                    return None;
                }
                let attr = |k| tag.attrs.iter().find(|(n, _)| n == k).map(|p| p.1.as_str());
                cursor = start + name.len() + tag.tag_len - 6;
                let fact = name == "fact" || attr("fact") == Some("true");
                let Some(id) =
                    attr("id").or_else(|| (fact || attr("title").is_some()).then_some(name))
                else {
                    continue;
                };
                let body = if tag.self_closing {
                    ""
                } else {
                    &s[cursor..cursor + s[cursor..].find(&format!("</{name}>"))?]
                };
                let void = attr("status").is_some_and(|s| s.ends_with("/void"));
                let requires = attr("requires");
                let req = requires
                    .filter(|_| !void)
                    .map(ArtifactRequirements::parse_csv)
                    .transpose()
                    .ok()?;
                add(id, body, cursor, fact, void, requires.is_some(), req)?;
            }
        } else {
            let doc = parse_document(path, s);
            if doc.issues.iter().any(|i| {
                i.severity == progress_core::doc::Severity::Error
                    && !i.message.contains("void fact")
            }) {
                return None;
            }
            let mut line_offsets = Vec::new();
            let mut acc = 0usize;
            line_offsets.push(0);
            for line in s.split_inclusive('\n') {
                acc += line.len();
                line_offsets.push(acc);
            }
            let offset = |n: usize| line_offsets.get(n).copied();
            for u in &doc.units {
                if let Some(id) = &u.anchor {
                    let start = offset(u.line_start)?;
                    let end = offset(u.line_end)?;
                    let raw = s.get(start..end)?.trim_end();
                    add(id, raw, start, false, false, false, None)?
                }
            }
            for b in &doc.blocks {
                for f in &b.facts {
                    if let Some(id) = &f.id {
                        let base = offset(b.line_start.checked_sub(1)?)?;
                        let start = base + f.span.0;
                        let raw = s.get(start..base + f.span.1)?;
                        let text = raw
                            .trim_start()
                            .split_once(char::is_whitespace)
                            .map_or("", |p| p.1);
                        let body = text
                            .split(" @requires:")
                            .next()?
                            .split(" @status:")
                            .next()?
                            .trim();
                        let pos = start + raw.find(body)?;
                        add(
                            id,
                            body,
                            pos,
                            true,
                            fact_marker(&doc, f).is_some_and(|m| m.state == State::Void),
                            f.requirements.is_some(),
                            f.requirements.clone(),
                        )?
                    }
                }
            }
        }
    }
    Some(units)
}
pub(super) fn measure(out: &mut Output<'_>, project: &Project, files: Option<&Files>) {
    let units = files.and_then(inventory);
    let edges = files.and_then(|f| edges(project, f));
    let mut clauses = BTreeMap::<String, Vec<Hit>>::new();
    let mut leaks = vec![];
    for u in units.iter().flatten() {
        let h = &u.hit;
        out.add(
            "context-obesity",
            &h.subject,
            "one-unit",
            "bytes",
            Some((h.passage.len(), 1, vec![h.clone()])),
            "",
        );
        let mut start = 0;
        for (i, c) in h.passage.char_indices().chain([(h.passage.len(), '.')]) {
            if !matches!(c, '.' | '?' | '!')
                || h.passage
                    .get(i + 1..)
                    .is_some_and(|s| !s.is_empty() && !s.starts_with(char::is_whitespace))
            {
                continue;
            }
            let end = (i + 1).min(h.passage.len());
            let raw = &h.passage[start..end];
            let text = raw.trim();
            if !text.is_empty() {
                let hit = Hit::new(
                    &h.path,
                    h.start_byte + start + raw.find(text).unwrap_or(0),
                    text,
                    &h.subject,
                    &h.identity,
                );
                if text
                    .split_ascii_whitespace()
                    .any(|w| w.contains("::") || w.contains('/') && w.contains('.'))
                {
                    leaks.push(hit.clone())
                }
                clauses
                    .entry(text.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
                    .or_default()
                    .push(hit)
            }
            start = end;
        }
    }
    let all = units.as_deref().unwrap_or_default();
    let es = edges.as_deref().unwrap_or_default();
    let n = all.len();
    let mut repeated = vec![];
    let mut shared = vec![];
    for group in clauses.values() {
        let mut counts = BTreeMap::new();
        for h in group {
            *counts.entry(&h.subject).or_insert(0) += 1
        }
        for h in group {
            if counts[&h.subject] > 1 {
                repeated.push(h.clone())
            }
            if counts.len() > 1 {
                shared.push(h.clone())
            }
        }
    }
    let mut edge_verbs: HashMap<&str, u8> = HashMap::new();
    for (e, s) in es {
        let bit = match e
            .identity
            .strip_prefix(s.as_str())
            .and_then(|r| r.strip_suffix(e.subject.as_str()))
        {
            Some(":implements:") => 1,
            Some(":verifies:") => 2,
            _ => 0,
        };
        *edge_verbs.entry(e.subject.as_str()).or_insert(0) |= bit;
    }
    let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
    for (h, s) in es {
        groups.entry((&h.path, s)).or_default().insert(&h.subject);
    }
    let many = |h: &Hit, s: &String| groups.get(&(&h.path, s)).is_some_and(|t| t.len() > 1);
    let verifies: Vec<_> = es
        .iter()
        .filter(|(h, s)| h.identity == format!("{s}:verifies:{}", h.subject))
        .map(|e| e.0.clone())
        .collect();
    let reason = "missing, invalid or incomplete authored inventory or map";
    for (metric, hits, ok) in [
        ("implementation-leakage", leaks, true),
        ("tautology-fluff", repeated, true),
        ("norm-duplication", shared, true),
        (
            "zombie-spec",
            all.iter()
                .filter(|u| !edge_verbs.contains_key(u.hit.subject.as_str()))
                .map(|u| u.hit.clone())
                .collect(),
            edges.is_some(),
        ),
    ] {
        let count = hits
            .iter()
            .map(|h| &h.subject)
            .collect::<BTreeSet<_>>()
            .len();
        out.add(
            metric,
            out.scope,
            "all-units",
            "units",
            (units.is_some() && ok).then_some((count, n, hits)),
            reason,
        )
    }
    out.add(
        "rubber-stamp-edge",
        out.scope,
        "all-mapped-symbols",
        "symbols",
        edges.as_ref().map(|_| {
            (
                groups.values().filter(|s| s.len() > 1).count(),
                groups.len(),
                es.iter()
                    .filter(|(h, s)| many(h, s))
                    .map(|e| e.0.clone())
                    .collect(),
            )
        }),
        reason,
    );
    out.add(
        "hollow-verification",
        out.scope,
        "all-verifies-edges",
        "edges",
        edges
            .as_ref()
            .map(|_| (verifies.len(), verifies.len(), verifies)),
        reason,
    );
    for (metric, pop) in [
        ("unclassified", "live-facts"),
        ("invalid-requires-on-void", "void-facts"),
        ("missing-required-edge", "live-edge-backed-facts"),
    ] {
        let mut d = 0;
        let mut hits = vec![];
        for u in all.iter().filter(|u| u.fact) {
            let mut h = u.hit.clone();
            let bad = match metric {
                "unclassified" if !u.void => u.req.is_none(),
                "invalid-requires-on-void" if u.void => u.has_requires,
                "missing-required-edge" if !u.void => {
                    let kinds = [
                        (ArtifactKind::Implementation, 1u8, "implementation"),
                        (ArtifactKind::Verification, 2u8, "verification"),
                    ];
                    let declared: Vec<_> = kinds
                        .iter()
                        .filter(|(k, _, _)| u.req.as_ref().is_some_and(|r| r.contains(*k)))
                        .collect();
                    if declared.is_empty() {
                        continue;
                    }
                    let mask = edge_verbs.get(h.subject.as_str()).copied().unwrap_or(0);
                    let missing = declared
                        .iter()
                        .filter(|(_, bit, _)| (mask & *bit) == 0)
                        .map(|k| k.2)
                        .collect::<Vec<_>>();
                    h.identity = missing.join(",");
                    !missing.is_empty()
                }
                _ => continue,
            };
            d += 1;
            if bad {
                hits.push(h)
            }
        }
        out.add(
            metric,
            out.scope,
            pop,
            "facts",
            (units.is_some() && (metric != "missing-required-edge" || edges.is_some()))
                .then_some((hits.len(), d, hits)),
            reason,
        )
    }
    if units.is_none() {
        out.add(
            "context-obesity",
            out.scope,
            "one-unit",
            "bytes",
            None,
            reason,
        )
    }
}
