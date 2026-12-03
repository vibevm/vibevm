//! Match one source position to the declaring occurrences in a fresh map.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE");

use anyhow::Result;
use specmap_core::{config::Config, generated::specmap::Specmap};
use std::{
    collections::HashMap,
    ops::RangeInclusive,
    path::{Component, Path},
};
use vibe_safefs::Project;
use vibe_workspace::where_ctx::{WhereHit, origin};

// Only the queried file participates in the symbol join. Two declarations can
// share a qualified symbol (for example, under different cfg attributes).
fn targets(map: &Specmap, file: &str, line: u32) -> Vec<String> {
    let mut items: HashMap<&str, Vec<RangeInclusive<u32>>> = HashMap::new();
    for i in map.codeItems.iter().filter(|i| i.file == file) {
        items
            .entry(&i.symbol)
            .or_default()
            .push(i.line..=i.endLine.as_deref().copied().unwrap_or(i.line));
    }
    map.edges
        .iter()
        .filter(|e| {
            e.file == file
                && (e.line == line
                    || items.get(e.fromSymbol.as_str()).is_some_and(|spans| {
                        spans.iter().any(|span| {
                            span.contains(&line) && (spans.len() == 1 || span.contains(&e.line))
                        })
                    }))
        })
        .map(|e| e.uri.clone())
        .collect()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
pub(super) fn hits(root: &Path, path: &Path, line: u64) -> Result<Vec<WhereHit>> {
    let Ok(line @ 1..) = u32::try_from(line) else {
        return Ok(vec![]);
    };
    let root = std::path::absolute(root)?;
    let rel = path.strip_prefix(&root).unwrap_or(path);
    // Do not turn a literal Unix backslash, a parent component, or an outside
    // absolute path into an in-project map key.
    let mut normalized = std::path::PathBuf::new();
    for component in rel.components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(name) if name.to_str().is_some_and(|s| !s.contains('\\')) => {
                normalized.push(name)
            }
            _ => return Ok(vec![]),
        }
    }
    let rel = normalized;
    let file = vibe_core::machine_json_path(&rel);
    if vibe_safefs::split_relative(&file).is_err() {
        return Ok(vec![]);
    }
    let project = Project::open(&root)?;
    if vibe_safefs::ensure_no_follow_walk(&root, &root.join(&rel), true).is_err() {
        return Ok(vec![]);
    }
    vibe_safefs::ensure_no_follow_walk(&root, &root.join(Config::REL_PATH), true)?;
    let Some(config) = Config::load(&root)? else {
        return Ok(vec![]);
    };
    let uris = targets(&crate::docscan::host_map(&root, &config), &file, line);
    if uris.is_empty() {
        return Ok(vec![]);
    }
    let Some(bytes) = project.read_source_bytes(&file)? else {
        return Ok(vec![]);
    };
    let Some(snippet) = std::str::from_utf8(&bytes)?
        .lines()
        .nth((line - 1) as usize)
    else {
        return Ok(vec![]);
    };
    let source = origin(&root, "project", None, &rel);
    Ok(uris
        .into_iter()
        .map(|uri| WhereHit::code_edge(uri, &source, snippet))
        .collect())
}
