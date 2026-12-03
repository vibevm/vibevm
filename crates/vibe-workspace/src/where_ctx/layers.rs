//! Read-only optional selection: declarations enroll units, never directories.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE");
use super::{Origin, sources::contained as origin};
use crate::{
    Workspace,
    layer_relations::{self, LayerInput, Relation},
    user_project,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    ops::Range,
    path::{Path, PathBuf},
};
use vibe_core::{
    machine_json_path,
    manifest::{LayerName, LayerRelationKind},
};
use vibe_safefs::{ExternalStore, Project};
use vibe_spec::{DocTree, FileResolver, SelfCoordinate, SpecAddress};

#[derive(Deserialize, PartialEq, Eq, Ord, PartialOrd)]
#[serde(deny_unknown_fields)]
struct Identity {
    kind: String,
    root: String,
    node: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    alias: String,
    id: String,
    enabled: bool,
    identities: Vec<Identity>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    identity: Identity,
    user_enabled: bool,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Mapping {
    schema: u32,
    bindings: Vec<Binding>,
    #[serde(default)]
    user_controls: Vec<Control>,
}
impl Identity {
    fn valid(&self) -> bool {
        matches!(self.kind.as_str(), "directory" | "git")
            && Path::new(&self.root).is_absolute()
            && !self.node.is_empty()
            && !self.node.split('/').any(|p| p == "..")
    }
}
impl Mapping {
    fn valid(&self) -> bool {
        let (mut aliases, mut ids, mut identities, mut controls) = (
            BTreeSet::new(),
            BTreeSet::new(),
            BTreeSet::new(),
            BTreeSet::new(),
        );
        matches!(self.schema, 1 | 2)
            && (self.schema == 2 || self.user_controls.is_empty())
            && self.bindings.iter().all(|b| {
                (1..=80).contains(&b.alias.len())
                    && b.alias
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                    && aliases.insert(&b.alias)
                    && b.id.len() == 32
                    && b.id.bytes().all(|c| c.is_ascii_alphanumeric())
                    && ids.insert(&b.id)
                    && !b.identities.is_empty()
                    && b.identities
                        .iter()
                        .all(|i| i.valid() && identities.insert(i))
            })
            && self
                .user_controls
                .iter()
                .all(|c| c.identity.valid() && controls.insert(&c.identity))
    }
}
pub(super) struct Selection {
    pub root: PathBuf,
    pub units: Vec<Unit>,
}
pub(super) struct Unit {
    pub row: Relation,
    pub root: PathBuf,
    pub path: PathBuf,
    pub owner: Origin,
    pub raw: String,
    pub span: Range<usize>,
}
impl Unit {
    pub fn replaces(&self, layer: LayerName, uri: Option<&str>) -> bool {
        self.row.kind == LayerRelationKind::Replace
            && self.row.target_layer == layer
            && uri.is_some()
            && self.row.target_source.as_deref() == uri
    }
}
impl Selection {
    pub fn discover(root: &Path, settings: Option<PathBuf>) -> Result<Self> {
        let selected = Workspace::discover_selected(root)?;
        let node = selected.selected.as_str();
        let root = selected.workspace.node_abs_path(node).canonicalize()?;
        let units = optional(
            &root,
            node,
            selected.workspace.root.join(".git").exists(),
            settings,
        )
        .unwrap_or_default();
        Ok(Self { root, units })
    }
}
fn optional(root: &Path, node: &str, git: bool, settings: Option<PathBuf>) -> Result<Vec<Unit>> {
    let personal = vibe_core::user_project::admit_root(settings)?;
    let settings = personal.parent().context("missing settings directory")?;
    let Some(store) = ExternalStore::open_existing_disjoint(settings, &Project::open(root)?)?
    else {
        return Ok(Vec::new());
    };
    let mapping =
        if let Some(b) = store.read_stable_bounded("override-bindings.toml", 1024 * 1024)? {
            let m: Mapping = toml::from_str(std::str::from_utf8(&b.bytes)?)?;
            ensure!(m.valid(), "invalid binding mapping");
            m
        } else {
            Mapping::default()
        };
    let common = std::process::Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output();
    let (kind, path, node) = match common {
        Ok(out) if out.status.success() => (
            "git",
            Path::new(std::str::from_utf8(&out.stdout)?.trim()).canonicalize()?,
            node,
        ),
        _ => {
            ensure!(!git, "unavailable Git identity");
            ("directory", root.into(), ".")
        }
    };
    let id = Identity {
        kind: kind.into(),
        root: path.to_str().context("invalid locator")?.into(),
        node: node.into(),
    };
    let user = mapping
        .user_controls
        .iter()
        .find(|c| c.identity == id)
        .is_none_or(|c| c.user_enabled);
    let over = mapping
        .bindings
        .iter()
        .find(|b| b.identities.contains(&id) && b.enabled)
        .map(|b| settings.join("project-overrides").join(&b.id));
    let mut inputs = vec![LayerInput {
        layer: LayerName::Project,
        root: Some(root),
        enabled: true,
        available: true,
    }];
    for (layer, path) in [
        (LayerName::User, user.then_some(personal.as_path())),
        (LayerName::Override, over.as_deref()),
    ] {
        if let Some(path) = path
            && matches!(
                user_project::status(path),
                user_project::Observation::Initialized { .. }
            )
            && fresh(path, &store)
        {
            inputs.push(LayerInput {
                layer,
                root: Some(path),
                enabled: true,
                available: true,
            });
        }
    }
    if inputs.len() == 1 {
        return Ok(Vec::new());
    }
    let resolved = layer_relations::resolve(&inputs);
    let mut units = Vec::new();
    for input in inputs
        .iter()
        .skip(1)
        .filter(|i| !resolved.denied_layers.contains(&i.layer))
    {
        let Some(root) = input.root else { continue };
        let rows = resolved
            .relations
            .iter()
            .filter(|r| r.layer == input.layer && r.state == "active");
        if let Some(mut group) = rows
            .map(|r| unit(root, r.clone()))
            .collect::<Option<Vec<_>>>()
        {
            units.append(&mut group);
        }
    }
    Ok(units)
}
fn fresh(root: &Path, store: &ExternalStore) -> bool {
    let current = || -> Result<bool> {
        let ws = Workspace::load(root)?;
        let read = |file| -> Result<Option<String>> {
            Ok(store
                .read_stable_bounded(file, 1024 * 1024)?
                .map(|s| String::from_utf8(s.bytes))
                .transpose()?)
        };
        let mut user: vibe_core::user_config::UserConfig = read("config.toml")?
            .map(|s| toml::from_str(&s))
            .transpose()?
            .unwrap_or_default();
        if let Some(text) = read("site-profile.toml")? {
            user = user.over_site(&vibe_core::site_profile::SiteProfile::parse(
                &text,
                "site-profile.toml",
            )?);
        }
        let format = ws
            .root_manifest
            .consumer_node()
            .and_then(|n| n.spec_format)
            .or(user.install.spec_format)
            .unwrap_or_default();
        Ok(crate::install::verify_boot_graph_with_spec_format(&ws, format)?.is_empty())
    };
    current().unwrap_or(false)
}
pub(super) fn resolve_file(root: &Path, layer: &str, uri: &str) -> Option<PathBuf> {
    let host = origin(root, layer, None, Path::new("vibe.toml")).package?;
    let (group, name) = host.split_once('/').unzip();
    FileResolver::new(
        root,
        SelfCoordinate::new(group.map(String::from), name.unwrap_or(&host).into()),
    )
    .resolve_file(&SpecAddress::parse(uri).ok()?)
    .ok()
}
fn unit(root: &Path, row: Relation) -> Option<Unit> {
    let layer = if row.layer == LayerName::User {
        "personal"
    } else {
        "override"
    };
    let path = resolve_file(root, layer, &row.source)?;
    let rel = machine_json_path(path.strip_prefix(root).ok()?);
    let raw = String::from_utf8(
        Project::open(root)
            .ok()?
            .read_file_snapshot_bounded(&rel, 16 * 1024 * 1024)
            .ok()??
            .bytes,
    )
    .ok()?;
    let addr = SpecAddress::parse(&row.source).ok()?;
    let (text, _) = vibe_specdoc::project_spec_text(&path, &raw).ok()?;
    let tree = DocTree::parse(&text);
    let node = tree.resolve_unique_path(&addr.anchor).ok()??;
    if tree.text(node) != row.source_text {
        return None;
    }
    let span = if path.extension().is_some_and(|e| e == "xml") {
        xml_span(&raw, addr.anchor.last()?)?
    } else {
        let lines = tree.node(node).span.clone();
        let offset = |n| raw.split_inclusive('\n').take(n).map(str::len).sum();
        offset(lines.start)..offset(lines.end)
    };
    let mut owner = origin(root, layer, None, &path);
    owner.layer = Some(layer.into());
    Some(Unit {
        row,
        root: root.into(),
        path,
        owner,
        raw,
        span,
    })
}
fn xml_span(raw: &str, id: &str) -> Option<Range<usize>> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(raw);
    loop {
        let start = reader.buffer_position() as usize;
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                let mut matched = false;
                for a in tag.attributes() {
                    let a = a.ok()?;
                    matched |= match a.key.as_ref() {
                        b"id" => {
                            matches!(tag.name().as_ref(), b"section" | b"title" | b"fact")
                                && a.value.as_ref() == id.as_bytes()
                        }
                        b"title" => tag.name().as_ref() == id.as_bytes(),
                        b"fact" => {
                            a.value.as_ref() == b"true" && tag.name().as_ref() == id.as_bytes()
                        }
                        _ => false,
                    };
                }
                if matched {
                    reader.read_to_end(tag.name()).ok()?;
                    return Some(start..reader.buffer_position() as usize);
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}
