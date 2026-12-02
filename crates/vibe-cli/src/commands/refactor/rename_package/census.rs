//! Plan token replacements in workspace manifests. No publication happens here.
use super::Coordinate;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::PathBuf,
};
use toml::de::{DeTable, DeValue};
use vibe_safefs::Project;
use vibe_workspace::Workspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum EditKind {
    Manifest,
    Spec,
}
#[derive(Serialize)]
pub(super) struct FileEdit {
    pub(super) path: String,
    pub(super) kind: EditKind,
    #[serde(skip)]
    pub(super) original: String,
    #[serde(skip)]
    pub(super) rewritten: String,
    pub(super) occurrences: usize,
}
#[derive(Debug, Serialize)]
pub(super) struct Untouched {
    pub(super) path: String,
    pub(super) reason: &'static str,
}
pub(super) const DECLARED: &[&str] = &["workspace-manifests", "native-spec-uris"];
pub(super) const EXCLUDED: &[&str] = &[
    "non-key-manifest-references",
    "non-uri-spec-text",
    "non-md-xml-spec-files",
    "skipped-directories",
    "symlinks",
    "source-code",
    "external-profiles",
    "outside-workspace",
    "generated-materializations",
];

pub(super) struct RenamePlan {
    pub(super) revision: String,
    pub(super) root: PathBuf,
    pub(super) edits: Vec<FileEdit>,
    pub(super) untouched: Vec<Untouched>,
    pub(super) inputs: BTreeMap<String, String>,
    pub(super) specs: super::spec_uris::Inventory,
}

pub(super) fn manifest_path(rel: &str) -> String {
    if rel == "." {
        "vibe.toml".into()
    } else {
        format!("{rel}/vibe.toml")
    }
}
fn child<'a, 's>(t: &'a DeTable<'s>, name: &str) -> Option<&'a toml::Spanned<DeValue<'s>>> {
    t.iter().find(|(k, _)| k.get_ref() == name).map(|(_, v)| v)
}
fn table<'a, 's>(t: &'a DeTable<'s>, name: &str) -> Option<&'a DeTable<'s>> {
    match child(t, name)?.get_ref() {
        DeValue::Table(t) => Some(t),
        _ => None,
    }
}
fn string<'a>(v: &'a toml::Spanned<DeValue<'_>>) -> Option<&'a str> {
    match v.get_ref() {
        DeValue::String(s) => Some(s.as_ref()),
        _ => None,
    }
}
pub(super) fn contains_coordinate(text: &str, coordinate: &str) -> bool {
    let bytes = text.as_bytes();
    text.match_indices(coordinate).any(|(i, _)| {
        !i.checked_sub(1)
            .and_then(|j| bytes.get(j))
            .is_some_and(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-')
            })
            && !bytes.get(i + coordinate.len()).is_some_and(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
            })
    })
}

fn rewrite_key(key: &str, old: &Coordinate, new: &Coordinate) -> Option<String> {
    let parsed = vibe_core::PackageRef::parse(key).ok()?;
    if parsed.group.as_ref()?.as_str() != old.group || parsed.name.as_str() != old.name {
        return None;
    }
    let (main, suffix) = key.split_at(key.find('@').unwrap_or(key.len()));
    let prefix = main
        .split_once(':')
        .map_or("", |(prefix, _)| &main[..prefix.len() + 1]);
    Some(format!("{prefix}{new}{suffix}"))
}

pub(super) fn plan(
    workspace: &Workspace,
    old: &Coordinate,
    new: &Coordinate,
) -> Result<RenamePlan> {
    plan_pinned(&Project::open(&workspace.root)?, workspace, old, new)
}

pub(super) fn plan_pinned(
    project: &Project,
    workspace: &Workspace,
    old: &Coordinate,
    new: &Coordinate,
) -> Result<RenamePlan> {
    let mut plan = RenamePlan {
        revision: String::new(),
        root: workspace.root.clone(),
        edits: vec![],
        untouched: vec![],
        inputs: BTreeMap::new(),
        specs: Default::default(),
    };
    let mut targets = BTreeSet::new();
    let mut holders = BTreeSet::new();
    let coordinate = old.to_string();
    for (rel, _) in workspace.iter_nodes() {
        let path = manifest_path(rel);
        let text = String::from_utf8(
            project
                .read_file(&path)?
                .with_context(|| format!("missing workspace manifest `{path}`"))?,
        )?;
        let doc = DeTable::parse(&text).with_context(|| format!("parsing `{path}`"))?;
        let mut changes: Vec<(Range<usize>, String)> = Vec::new();
        for name in ["package", "project"] {
            let Some(t) = table(doc.get_ref(), name) else {
                continue;
            };
            let (Some(g), Some(n)) = (child(t, "group"), child(t, "name")) else {
                continue;
            };
            let pair = (string(g), string(n));
            if pair == (Some(&old.group), Some(&old.name)) {
                targets.insert(rel);
                for (value, before, after) in
                    [(g, &old.group, &new.group), (n, &old.name, &new.name)]
                {
                    if before != after {
                        changes.push((value.span(), serde_json::to_string(after)?));
                    }
                }
            }
            if pair == (Some(&new.group), Some(&new.name)) {
                holders.insert(rel);
            }
        }
        if let Some(pkgs) = table(doc.get_ref(), "requires").and_then(|t| table(t, "packages")) {
            let mut destinations = BTreeSet::new();
            for (key, _) in pkgs.iter() {
                if let Some(dest) = rewrite_key(key.get_ref(), old, new) {
                    if child(pkgs, &dest).is_some() || !destinations.insert(dest.clone()) {
                        bail!(
                            "rename-package refused: dependency key `{dest}` already exists in `{path}`"
                        );
                    }
                    changes.push((key.span(), serde_json::to_string(&dest)?));
                }
            }
        }
        let mut rewritten = text.clone();
        let occurrences = changes.len();
        changes.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
        let mut end = text.len();
        for (span, token) in changes {
            if span.end > end || rewritten.get(span.clone()).is_none() {
                bail!("unprovable token span in `{path}`");
            }
            end = span.start;
            rewritten.replace_range(span, &token);
        }
        if contains_coordinate(&rewritten, &coordinate) {
            plan.untouched.push(Untouched {
                path: path.clone(),
                reason: "unrewritten-manifest-field",
            });
        }
        if occurrences > 0 {
            plan.edits.push(FileEdit {
                path: path.clone(),
                kind: EditKind::Manifest,
                original: text.clone(),
                rewritten,
                occurrences,
            });
        }
        plan.inputs.insert(path, text);
    }
    if targets.len() > 1 {
        bail!("rename-package refused: multiple workspace nodes declare `{old}`: {targets:?}");
    }
    if let Some(rel) = holders.first() {
        if !targets.is_empty() || holders.len() > 1 {
            bail!("rename-package refused: `{new}` is already declared by workspace node `{rel}`");
        }
    } else if targets.is_empty() {
        bail!("rename-package refused: no workspace node declares `{old}`");
    }
    if workspace.lockfile_path().is_file() {
        plan.untouched.push(Untouched {
            path: "vibe.lock".into(),
            reason: "lockfile",
        });
    }
    if workspace.vibedeps_root().is_dir() {
        plan.untouched.push(Untouched {
            path: vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root()),
            reason: "vibedeps",
        });
    }
    let (specs, edits, untouched) = super::spec_uris::scan(workspace, old, new)?;
    plan.specs = specs;
    plan.edits.extend(edits);
    plan.untouched.extend(untouched);
    plan.edits.sort_by(|a, b| a.path.cmp(&b.path));
    plan.untouched
        .sort_by(|a, b| (&a.path, a.reason).cmp(&(&b.path, b.reason)));
    plan.revision = revision(&plan, workspace, old, new)?;
    Ok(plan)
}

fn digest(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn revision(
    plan: &RenamePlan,
    workspace: &Workspace,
    old: &Coordinate,
    new: &Coordinate,
) -> Result<String> {
    let mut declared = DECLARED.to_vec();
    let mut excluded = EXCLUDED.to_vec();
    declared.sort_unstable();
    excluded.sort_unstable();
    let nodes: BTreeSet<_> = workspace.iter_nodes().map(|(rel, _)| rel).collect();
    let mut inputs: BTreeMap<_, _> = plan
        .inputs
        .iter()
        .map(|(p, t)| (p.as_str(), digest(t)))
        .collect();
    let inventory: Vec<_> = plan
        .specs
        .rows()
        .map(|(path, class, text)| {
            if let Some(text) = text {
                inputs.insert(path, digest(text));
            }
            (path, class)
        })
        .collect();
    let inputs: Vec<_> = inputs.into_iter().collect();
    let edits: Vec<_> = plan
        .edits
        .iter()
        .map(|e| (&e.path, e.kind, digest(&e.rewritten)))
        .collect();
    let fields = (
        "vibe-rename-package/1",
        vibe_core::machine_json_path(&plan.root),
        old.to_string(),
        new.to_string(),
        declared,
        excluded,
        nodes,
        inputs,
        inventory,
        edits,
    );
    Ok(digest(serde_json::to_vec(&fields)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_key_preserves_kind_and_version_suffix() {
        let old = Coordinate::parse("org.old/foo").unwrap();
        let new = Coordinate::parse("org.new/bar").unwrap();
        for (key, expected) in [
            ("flow:org.old/foo@^0.1", "flow:org.new/bar@^0.1"),
            ("org.old/foo@=1.2.3", "org.new/bar@=1.2.3"),
        ] {
            assert_eq!(rewrite_key(key, &old, &new).as_deref(), Some(expected));
        }
    }
}
