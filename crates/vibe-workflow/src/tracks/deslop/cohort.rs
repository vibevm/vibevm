//! Diff the live inventories at both boundaries; an heir belongs only to its own address.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
use super::*;
use crate::model::{CandidateDisposition::*, OptimizationPass};
use progress_core::model::State;
use vibe_specdoc::doc::{Block, BlockNode, Section, StatusEl};
type Index = BTreeMap<String, Value>;
fn add(idx: &mut Index, id: String, row: Value) -> R<()> {
    require(idx.insert(id, row).is_none())
}
fn meta(status: Option<&StatusEl>) -> Value {
    json!({"live":status.is_none_or(|s|s.state!=State::Void),"heir":status.and_then(|s|s.r#ref.as_ref()),"status":status.map(|s|format!("{s:?}"))})
}
fn blocks(idx: &mut Index, uri: &str, parent: Option<&str>, bs: &[BlockNode]) -> R<()> {
    for b in bs {
        let units: Vec<_> = match &b.block {
            Block::Paragraph(u) | Block::Quote(u) => vec![u],
            Block::List { items, .. } => items.iter().collect(),
            Block::Table { rows } => rows.iter().flatten().collect(),
            _ => vec![],
        };
        for u in units {
            if let Some(f) = &u.fact
                && let Some(id) = &f.id
            {
                let mut m = meta(f.status.as_ref());
                m["requires"] = json!(f.requirements.as_ref().map(|r| r.to_csv()));
                m["kind"] = "fact".into();
                m["parent"] = json!(parent);
                m["body"] = json!(sha256(u.text.as_bytes()));
                add(idx, format!("{uri}#{id}"), m)?;
            }
        }
    }
    Ok(())
}
// Native XML observation before normalization: attribute absence is not an empty string.
fn raw_facts(text: &str, uri: &str, idx: &mut Index) -> R<()> {
    let mut rest = text;
    while let Some((_, tail)) = rest.split_once('<') {
        if let Some(end) = [("!--", "-->"), ("![CDATA[", "]]>"), ("?", "?>")]
            .into_iter()
            .find_map(|(p, e)| tail.starts_with(p).then_some(e))
        {
            rest = tail.split_once(end).ok_or(InvalidState)?.1;
            continue;
        }
        let n = tail
            .find([' ', '\n', '\t', '\r', '/', '>'])
            .ok_or(InvalidState)?;
        let name = &tail[..n];
        let (tag, remaining) = tail.split_once('>').ok_or(InvalidState)?;
        rest = remaining;
        if name.is_empty() || !(tag.contains("fact=") || name == "fact") {
            continue;
        }
        let el = progress_core::element::lex_element(&format!("<status{}>", &tag[n..]), 0)
            .ok_or(InvalidState)?;
        require(el.errors.is_empty())?;
        let attrs: BTreeMap<_, _> = el.attrs.into_iter().collect();
        let id = attrs.get("id").map_or(name, String::as_str);
        idx.get_mut(&format!("{uri}#{id}")).ok_or(InvalidState)?["raw"] = json!(attrs);
    }
    Ok(())
}
fn sections(idx: &mut Index, uri: &str, ss: &[Section]) -> R<()> {
    for s in ss {
        if let Some(id) = &s.id {
            let mut m = meta(s.status.as_ref());
            m["kind"] = json!(format!("{:?}", s.kind));
            // Children and inline facts have independent rows. Keep this section's own
            // non-fact prose so a same-address replacement cannot erase a promise unseen.
            let mut own = s.clone();
            own.sections.clear();
            own.blocks
                .retain(|b| !matches!(&b.block, Block::Paragraph(u) if u.fact.is_some()));
            m["body"] = json!(vibe_specdoc::unit_digest(&own));
            add(idx, format!("{uri}#{id}"), m)?;
        }
        blocks(idx, uri, s.id.as_deref(), &s.blocks)?;
        sections(idx, uri, &s.sections)?;
    }
    Ok(())
}
fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn tokens(mut s: &str) -> Option<Vec<&str>> {
    let mut out = vec![];
    let mut stack = vec![];
    while !s.is_empty() {
        let c = s.chars().next()?;
        let n = if c.is_whitespace() {
            c.len_utf8()
        } else if s.starts_with("//") {
            s.find('\n').unwrap_or(s.len())
        } else if s.starts_with("/*") {
            let (mut depth, mut i) = (1, 2);
            while depth > 0 {
                let t = s.get(i..)?;
                if t.starts_with("/*") {
                    depth += 1;
                    i += 2
                } else if t.starts_with("*/") {
                    depth -= 1;
                    i += 2
                } else {
                    i += t.chars().next()?.len_utf8()
                }
            }
            i
        } else {
            let raw = s
                .strip_prefix("br")
                .or_else(|| s.strip_prefix('r'))
                .and_then(|t| {
                    let h = t.len() - t.trim_start_matches('#').len();
                    t[h..]
                        .starts_with('"')
                        .then_some((s.len() - t.len() + h + 1, h))
                });
            let n = if let Some((start, h)) = raw {
                let end = format!("\"{}", "#".repeat(h));
                start + s[start..].find(&end)? + end.len()
            } else if c == '"' || c == '\'' {
                let mut it = s.char_indices().skip(1);
                let mut escaped = false;
                if c == '\''
                    && s[1..].starts_with(ident)
                    && !s[1..].trim_start_matches(ident).starts_with('\'')
                {
                    1
                } else {
                    it.find_map(|(i, k)| {
                        if escaped {
                            escaped = false;
                            None
                        } else if k == '\\' {
                            escaped = true;
                            None
                        } else {
                            (k == c).then_some(i + 1)
                        }
                    })?
                }
            } else if ident(c) {
                s.len() - s.trim_start_matches(ident).len()
            } else {
                c.len_utf8()
            };
            match c {
                '(' => stack.push(')'),
                '{' => stack.push('}'),
                '[' => stack.push(']'),
                ')' | '}' | ']' if stack.pop() != Some(c) => return None,
                _ => (),
            }
            out.push(&s[..n]);
            n
        };
        s = &s[n..];
    }
    stack.is_empty().then_some(out)
}
pub(super) fn document(path: &str) -> Option<String> {
    let rel = Path::new(path)
        .strip_prefix(vibe_core::layout::current_specs_root())
        .ok()?;
    if !(rel.starts_with("common") || rel.starts_with("modules"))
        || !matches!(rel.extension()?.to_str()?, "xml" | "md")
    {
        return None;
    }
    let stem = rel.file_stem()?.to_str()?;
    let mut parts = stem.split('-');
    let id = match (parts.next(), parts.next()) {
        (Some(k @ ("PROP" | "FEAT")), Some(n))
            if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            format!("{k}-{n}")
        }
        _ => stem.to_owned(),
    };
    Some(vibe_core::machine_json_path(&rel.parent()?.join(id)))
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE"
)]
pub(super) fn inventory(
    p: &Project,
    docs: &vibe_requirements::change::DocumentSet,
    coordinate: &str,
    sources: &BTreeSet<String>,
) -> R<Index> {
    let mut idx = Index::new();
    let mut documents: BTreeMap<_, _> = sources
        .iter()
        .filter_map(|s| document(s).map(|key| (s.as_str(), key)))
        .collect();
    for (key, src) in &docs.documents {
        if sources.contains(&src.path) {
            documents.insert(&src.path, key.clone());
        }
    }
    for (file, key) in documents {
        let bytes = safe(p.read_source_bytes(file))?.ok_or(InvalidState)?;
        let text = safe(std::str::from_utf8(&bytes))?;
        let xml = file.ends_with(".xml");
        let doc = safe(if xml {
            vibe_specdoc::from_xml(text)
        } else {
            vibe_specdoc::from_markdown(text)
        })?;
        let uri = format!("spec://{coordinate}/{key}");
        blocks(&mut idx, &uri, None, &doc.preamble)?;
        sections(&mut idx, &uri, &doc.sections)?;
        if xml {
            raw_facts(text, &uri, &mut idx)?;
        }
    }
    // Project Rust files only, not the consumer's scan config, caches or external roots.
    let stage = Stage::new()?;
    let scan = safe(Project::open(&stage.0))?;
    let mut roots = BTreeSet::new();
    let marker = format!("spec://{coordinate}/deslop-internal#test-definition");
    for file in sources.iter().filter(|s| s.ends_with(".rs")) {
        let (root, rel) = file
            .rsplit_once("/src/")
            .map(|(r, s)| (r, format!("src/{s}")))
            .or_else(|| {
                file.rsplit_once("/tests/")
                    .map(|(r, s)| (r, format!("tests/{s}")))
            })
            .unwrap_or(("", file.clone()));
        require(
            (rel.starts_with("src/") || rel.starts_with("tests/")) && !rel.contains("/generated/"),
        )?;
        let prefix = if root.is_empty() { "root" } else { root };
        roots.insert(prefix);
        let bytes = safe(p.read_source_bytes(file))?.ok_or(InvalidState)?;
        let source = safe(std::str::from_utf8(&bytes))?;
        // The AST scanner normally omits untagged items. Mark actual test attributes in a
        // disposable projection; never report that marker as a real verification edge.
        require(!source.contains(&marker))?;
        let mut projection = source.to_owned();
        for attr in tokens(source).ok_or(InvalidState)?.windows(4).rev() {
            if attr == ["#", "[", "test", "]"] {
                let offset = attr[0].as_ptr() as usize - source.as_ptr() as usize;
                projection.insert_str(offset, &format!("#[spec(verifies=\"{marker}\")]"));
            }
        }
        safe(scan.write_atomic(&format!("{prefix}/{rel}"), projection.as_bytes()))?;
    }
    let config = json!({"namespace": coordinate, "scan_roots": roots});
    safe(scan.write_atomic("specmap.toml", safe(toml::to_string(&config))?.as_bytes()))?;
    let (map, _) = safe(vibe_trace::docscan::observed_host_map(&stage.0))?;
    for item in map.codeItems {
        let file = if sources.contains(&item.file) {
            &item.file
        } else {
            item.file.strip_prefix("root/").ok_or(InvalidState)?
        };
        let edges = map
            .edges
            .iter()
            .filter(|e| e.file == item.file && e.fromSymbol == item.symbol && e.uri != marker)
            .map(|e| json!([e.verb, e.uri]))
            .collect::<Vec<_>>();
        add(
            &mut idx,
            format!("{file}#{}", item.symbol),
            json!({"live":true,"digest":item.fingerprint,"edges":edges}),
        )?;
    }
    Ok(idx)
}
pub(super) fn missing(e: &material::DeslopEffect, b: &Index, f: &Index, a: &Index) -> Vec<String> {
    let mut missing = BTreeSet::new();
    let members: BTreeMap<_, _> = e.members.iter().map(|m| (m.id.as_str(), m)).collect();
    for (prev, next) in [(b, f), (f, a)] {
        for (id, old) in prev {
            if old["live"] != true || next.get(id) == Some(old) {
                continue;
            }
            let new = next.get(id);
            let live = new.is_some_and(|x| x["live"] == true);
            let accepted = members.get(id.as_str()).is_some_and(|m| {
                let retirement = m
                    .retirement_reason
                    .as_ref()
                    .is_some_and(|s| !s.trim().is_empty());
                let retained = m
                    .retained_promise
                    .as_ref()
                    .is_some_and(|s| !s.trim().is_empty())
                    && m.witness.as_ref().is_some_and(|w| m.evidence.contains(w))
                    && m.successor
                        .as_ref()
                        .is_some_and(|s| a.get(s).is_some_and(|v| v["live"] == true));
                (id.starts_with("spec://") == matches!(m.pass, OptimizationPass::Dse))
                    && match m.disposition {
                        RetireZombie | TautologyDrop => {
                            retirement && !live && (new.is_some() || !id.starts_with("spec://"))
                        }
                        MergeDuplicate | DemoteToDesign => {
                            retained
                                && (!id.starts_with("spec://")
                                    || new.is_some_and(|v| {
                                        v["heir"].as_str() == m.successor.as_deref()
                                    }))
                        }
                        EssentialContract => {
                            retained
                                && live
                                && m.successor.as_ref() == Some(id)
                                && new.is_some_and(|v| {
                                    [
                                        "kind", "status", "requires", "body", "edges", "digest",
                                        "raw",
                                    ]
                                    .iter()
                                    .all(|k| v[*k] == old[*k])
                                })
                        }
                        DriftConflict | DeferUnchanged => false,
                    }
            });
            if !accepted {
                missing.insert(id.clone());
            }
        }
    }
    for id in members.keys() {
        if !b.contains_key(*id) {
            missing.insert((*id).into());
        }
    }
    missing.into_iter().collect()
}
