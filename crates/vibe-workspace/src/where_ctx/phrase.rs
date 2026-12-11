//! Phrase occurrences in boot artifacts and authored units.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE");

use super::{Origin, WhereHit, sources::contained as origin};
use crate::{boot_artifacts, tree::artifacts};
use anyhow::{Context, Result};
use quick_xml::{Reader, XmlVersion, events::Event};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{layout, machine_json_path};
use vibe_safefs::Project;
use vibe_spec::{
    Authority, DocTree, FileResolver, SelfCoordinate, SpecAddress, canonical_doc_path,
};

/// Start offsets in the original UTF-8 line, including overlapping matches.
/// The caller folds the query once, with the same per-scalar lowercase mapping.
pub(super) fn occurrences(line: &str, folded_query: &str) -> Vec<usize> {
    if folded_query.is_empty() {
        return Vec::new();
    }
    let mut folded = String::with_capacity(line.len());
    let mut starts = Vec::new();
    for (byte, ch) in line.char_indices() {
        starts.push((folded.len(), byte));
        folded.extend(ch.to_lowercase());
    }
    starts
        .into_iter()
        .filter_map(|(i, byte)| folded[i..].starts_with(folded_query).then_some(byte))
        .collect()
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0, |offset, raw| {
        let at = *offset;
        *offset += raw.len();
        let line = raw
            .strip_suffix('\n')
            .map_or(raw, |s| s.strip_suffix('\r').unwrap_or(s));
        Some((at, line))
    })
}

fn hit(owner: &Origin, uri: Option<&str>, offset: Option<usize>, line: &str) -> WhereHit {
    WhereHit {
        spec_uri: uri.map(String::from),
        package: owner.package.clone(),
        version: owner.version.clone(),
        layer: owner.layer.clone(),
        editable_source_path: owner.editable_source_path.clone(),
        authored_lines: None,
        lane_offset: offset.map(|n| n as u64),
        snippet: line.into(),
    }
}

fn read(project: &Project, rel: &Path) -> Result<Option<String>> {
    project
        .read_source_bytes(&machine_json_path(rel))?
        .map(String::from_utf8)
        .transpose()
        .with_context(|| format!("reading {} as UTF-8", rel.display()))
}

/// Find every phrase occurrence in a selected project, before sorting or limiting.
/// ```
/// use vibe_workspace::where_ctx::phrase_hits;
/// assert!(phrase_hits(std::path::Path::new("."), "project", "")?.is_empty());
/// # Ok::<(), anyhow::Error>(())
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE")]
pub fn phrase_hits(root: &Path, layer: &str, query: &str) -> Result<Vec<WhereHit>> {
    phrase_hits_anchored(root, layer, query, None)
}
pub(super) fn phrase_hits_anchored(
    root: &Path,
    layer: &str,
    query: &str,
    bound_target: Option<&Path>,
) -> Result<Vec<WhereHit>> {
    let mut hits = Vec::new();
    if query.is_empty() {
        return Ok(hits);
    }
    let q: String = query.chars().flat_map(char::to_lowercase).collect();
    let project = Project::open(&std::path::absolute(root)?)?;
    let root = project.root_path();
    if let Some(path) = boot_artifacts::resolve_static_path(root)?
        && let Some(lane) = read(&project, path.strip_prefix(root)?)?
    {
        static_hits(root, layer, &q, &lane, &mut hits, bound_target)?;
    }
    let mut seen = BTreeSet::new();
    if let Some(index) = read(&project, &layout::current_boot_index())? {
        for entry in artifacts::read_index(&index)?.entries {
            vibe_safefs::split_relative(&entry.path)?;
            let rel = PathBuf::from(entry.path);
            if !seen.insert(rel.clone()) {
                continue;
            }
            let text = read(&project, &rel)?
                .with_context(|| format!("missing INDEX source {}", rel.display()))?;
            let owner = origin(root, layer, None, &rel, bound_target);
            for line in text.lines() {
                hits.extend(
                    occurrences(line, &q)
                        .into_iter()
                        .map(|_| hit(&owner, None, None, line)),
                );
            }
        }
    }
    let specs = layout::current_specs_root();
    let mut dirs = vec![specs];
    if let Some(target) = bound_target {
        let key = crate::user_project::stealth::checkout_key(target)?;
        dirs.push(PathBuf::from(format!(".vibe/mirrors/{key}")));
    }
    while let Some(dir) = dirs.pop() {
        let path = root.join(&dir);
        vibe_safefs::ensure_no_follow_walk(root, &path, true)?;
        let entries = match fs::read_dir(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let rel = dir.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if entry.file_name() != "vibedeps"
                    && !entry.path().join(layout::SLOT_RECORD_FILENAME).exists()
                {
                    dirs.push(rel);
                }
            } else if kind.is_file()
                && vibe_specdoc::is_spec_source(&rel)
                && !layout::is_generated_boot_output(&rel)
                && !seen.contains(&rel)
                && let Some(text) = read(&project, &rel)?
            {
                document_hits(root, layer, &rel, &text, &q, &mut hits, bound_target)?;
            }
        }
    }
    Ok(hits)
}

fn static_hits(
    root: &Path,
    layer: &str,
    q: &str,
    lane: &str,
    hits: &mut Vec<WhereHit>,
    bound_target: Option<&Path>,
) -> Result<()> {
    let line_starts: Vec<_> = lines(lane).map(|(at, _)| at).collect();
    let host = origin(root, layer, None, Path::new("vibe.toml"), bound_target);
    let (group, name) = host
        .package
        .as_deref()
        .and_then(|p| p.split_once('/'))
        .unzip();
    let resolver = FileResolver::new(
        root,
        SelfCoordinate::new(group.map(String::from), name.unwrap_or_default().into()),
    );
    for part in artifacts::decompile_static(lane)? {
        let path = Path::new(&part.source_path);
        let coordinate =
            (path.starts_with(layout::current_vibedeps_root())).then_some(part.origin.as_str());
        let owner = origin(root, layer, coordinate, path, bound_target);
        let first = line_starts.partition_point(|&s| s < part.body_start) as u64 + 1;
        for (i, (at, line)) in lines(&lane[part.body_start..part.body_end]).enumerate() {
            let matches = occurrences(line, q);
            if matches.is_empty() {
                continue;
            }
            let n = first + i as u64;
            // Delimiters describe an embed; their bytes are not its body.
            if part
                .embeds
                .iter()
                .any(|e| n == e.start_line || n == e.end_line)
            {
                continue;
            }
            let embed = part
                .embeds
                .iter()
                .filter(|e| e.start_line < n && n < e.end_line)
                .max_by_key(|e| e.start_line);
            let mut embedded = Origin::default();
            let (owner, uri) = match embed {
                Some(e) => {
                    if let Ok(addr) = SpecAddress::parse(&e.address)
                        && let Authority::Package {
                            group,
                            name,
                            version,
                        } = &addr.authority
                    {
                        let coordinate = format!("{group}/{name}");
                        embedded = resolver.resolve_file(&addr).ok().map_or_else(
                            || Origin {
                                package: Some(coordinate.clone()),
                                version: version.clone(),
                                layer: if host.package.as_ref() == Some(&coordinate) {
                                    host.layer.clone()
                                } else {
                                    Some("dependency".into())
                                },
                                editable_source_path: None,
                            },
                            |p| origin(root, layer, Some(&coordinate), &p, bound_target),
                        );
                    }
                    (&embedded, Some(e.address.as_str()))
                }
                None => (&owner, None),
            };
            hits.extend(
                matches
                    .into_iter()
                    .map(|m| hit(owner, uri, Some(part.body_start + at + m), line)),
            );
        }
    }
    Ok(())
}

fn document_hits(
    root: &Path,
    layer: &str,
    rel: &Path,
    text: &str,
    q: &str,
    hits: &mut Vec<WhereHit>,
    bound_target: Option<&Path>,
) -> Result<()> {
    let owner = origin(root, layer, None, rel, bound_target);
    let logical = super::sources::logical_path(root, rel, bound_target);
    let doc = canonical_doc_path(&machine_json_path(&logical));
    let mut emit = |id: &str, line: &str| {
        let uri = owner
            .package
            .as_ref()
            .map(|p| format!("spec://{p}/{doc}#{id}"));
        hits.push(hit(&owner, uri.as_deref(), None, line));
    };
    if rel.extension().is_some_and(|ext| ext == "xml") {
        return xml_hits(text, q, emit).with_context(|| format!("inspecting {}", rel.display()));
    }
    let tree = DocTree::parse(text);
    let mut owners = vec![None; text.lines().count()];
    // Parents precede children in the arena: a more specific span replaces its parent.
    for (node, anchor) in tree.anchored() {
        let id = anchor.split_whitespace().next();
        owners[tree.node(node).span.clone()].fill(id);
    }
    for (line, id) in text.lines().zip(owners) {
        if let Some(id) = id {
            for _ in occurrences(line, q) {
                emit(id, line);
            }
        }
    }
    Ok(())
}

// A text run can contain entity references (separate parser events). Keep them
// together for matching, but take the snippet from the original physical line.
fn xml_hits(text: &str, q: &str, mut emit: impl FnMut(&str, &str)) -> Result<()> {
    let raw: Vec<_> = lines(text).collect();
    let mut reader = Reader::from_str(text);
    let mut stack: Vec<Option<String>> = Vec::new();
    let mut run = String::new();
    let mut start = 0;
    loop {
        let event = reader.read_event()?;
        match &event {
            Event::Text(t) => {
                run.push_str(&t.decode()?);
                continue;
            }
            Event::CData(t) => {
                run.push_str(&t.decode()?);
                continue;
            }
            Event::GeneralRef(r) => {
                if let Some(c) = r.resolve_char_ref()? {
                    run.push(c);
                } else if let Some(s) = quick_xml::escape::resolve_xml_entity(&r.decode()?) {
                    run.push_str(s);
                }
                continue;
            }
            _ => {}
        }
        if !run.is_empty()
            && let Some(id) = stack.iter().rev().flatten().next()
        {
            let first = raw.partition_point(|(s, _)| *s <= start).saturating_sub(1);
            for (line, (_, source)) in run.lines().zip(&raw[first..]) {
                for _ in occurrences(line, q) {
                    emit(id, source);
                }
            }
        }
        run.clear();
        match event {
            Event::Start(tag) => {
                let name = std::str::from_utf8(tag.name().as_ref())?.to_owned();
                if stack.is_empty() && name != "spec" {
                    return Ok(());
                }
                let mut id = None;
                for attr in tag.attributes() {
                    let attr = attr?;
                    match attr.key.as_ref() {
                        b"id" if matches!(name.as_str(), "section" | "fact" | "title") => {
                            id = Some(
                                attr.decoded_and_normalized_value(
                                    XmlVersion::Implicit1_0,
                                    reader.decoder(),
                                )?
                                .into_owned(),
                            )
                        }
                        b"title" if name != "section" => id = Some(name.clone()),
                        b"fact" if attr.value.as_ref() == b"true" => id = Some(name.clone()),
                        _ => {}
                    }
                }
                stack.push(id);
            }
            Event::End(_) => {
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
        start = reader.buffer_position() as usize;
    }
    Ok(())
}
