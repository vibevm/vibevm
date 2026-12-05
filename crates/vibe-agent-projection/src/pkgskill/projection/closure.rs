//! Check relative file references in the Markdown selected for skill projection.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-018#CMD-SKILL-INSTALL");

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;
use specmark::spec;

use super::DeclaredSkillProjection;

/// One relative path a projected Markdown file names that neither the
/// projected skill tree nor the project root contains.
///
/// ```
/// use vibe_agent_projection::pkgskill::UnresolvedReference;
/// let r = UnresolvedReference {
///     skill: "demo".into(),
///     file: "SKILL.md".into(),
///     reference: "scripts/missing.sh".into(),
/// };
/// assert_eq!(r.reference, "scripts/missing.sh");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-018#CMD-SKILL-INSTALL")]
pub struct UnresolvedReference {
    pub skill: String,
    pub file: String,
    pub reference: String,
}

enum ReferenceOrigin {
    Frontmatter,
    InlineCode,
    MarkdownLink,
}

fn is_reference(word: &str, origin: ReferenceOrigin) -> bool {
    if word.starts_with(['/', '~']) || word.contains("://") {
        return false;
    }
    if !matches!(origin, ReferenceOrigin::MarkdownLink)
        && !word.starts_with("./")
        && !word.starts_with("../")
        && let Some((dialect, edition)) = word.split_once('/')
        && vibe_dialect::recipe(dialect, edition).is_some()
    {
        return false;
    }
    let path = word
        .strip_prefix("./")
        .or_else(|| word.strip_prefix("../"))
        .unwrap_or(word);
    let Some((_, name)) = path.rsplit_once('/') else {
        return false;
    };
    path.split('/').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    }) && name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn relative_key(file: &str, reference: &str) -> Option<String> {
    let mut parts: Vec<_> = file.split('/').collect();
    parts.pop();
    for part in reference.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn candidates<'a>(text: &'a str, mut visit: impl FnMut(&'a str, ReferenceOrigin)) {
    let mut body = text.lines();
    let mut header = body.clone();
    if header.next().is_some_and(|line| line.trim_end() == "---")
        && let Some(count) = header.clone().position(|line| line.trim_end() == "---")
    {
        for word in header.by_ref().take(count).flat_map(str::split_whitespace) {
            visit(
                word.trim_start_matches(['"', '\'', '('])
                    .trim_end_matches(['"', '\'', ')', ',', ';', ':', '.']),
                ReferenceOrigin::Frontmatter,
            );
        }
        header.next(); // closing delimiter
        body = header;
    }
    let mut fenced = false;
    for line in body {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut segments = line.split('`').enumerate().peekable();
        while let Some((index, segment)) = segments.next() {
            if index % 2 == 1
                && segments.peek().is_some()
                && let Some(word) = segment.split_whitespace().next()
            {
                visit(word, ReferenceOrigin::InlineCode);
            }
        }
        for (start, _) in line.match_indices("](") {
            let Some((target, _)) = line[start + 2..].split_once(')') else {
                break;
            };
            if let Some(word) = target.split_whitespace().next() {
                visit(
                    word.split_once('#').map_or(word, |(path, _)| path),
                    ReferenceOrigin::MarkdownLink,
                );
            }
        }
    }
}

pub(super) fn scan_unresolved(
    skill: &str,
    files: &BTreeMap<String, Vec<u8>>,
    project_root: &Path,
) -> Vec<UnresolvedReference> {
    let mut rows = BTreeSet::new();
    for (file, bytes) in files {
        if !file.ends_with(".md") {
            continue;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        candidates(text, |word, origin| {
            if !is_reference(word, origin)
                || relative_key(file, word).is_some_and(|key| files.contains_key(&key))
            {
                return;
            }
            let rooted = word.strip_prefix("./").unwrap_or(word);
            if !word.starts_with("../")
                && (files.contains_key(rooted) || project_root.join(rooted).is_file())
            {
                return;
            }
            rows.insert(UnresolvedReference {
                skill: skill.to_owned(),
                file: file.clone(),
                reference: word.to_owned(),
            });
        });
    }
    rows.into_iter().collect()
}

impl DeclaredSkillProjection {
    /// Unresolved relative references of every selected skill, one row per
    /// (skill, file, reference) regardless of how many targets select it.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-018#CMD-SKILL-INSTALL")]
    pub fn unresolved_references(&self) -> Result<Vec<UnresolvedReference>> {
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for task in &self.tasks {
            if !seen.insert((task.provider.clone(), task.name.clone()))
                || !task.source.try_exists()?
            {
                continue;
            }
            let files = crate::pkgskill::snapshot_source(&task.source, &task.include)?;
            rows.extend(scan_unresolved(&task.name, &files, &self.project_root));
        }
        rows.sort();
        rows.dedup();
        Ok(rows)
    }
}

#[cfg(test)]
#[path = "closure_tests.rs"]
mod tests;
