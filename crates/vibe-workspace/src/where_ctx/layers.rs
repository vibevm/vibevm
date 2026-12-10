//! Read-only optional selection: declarations enroll units, never directories.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE");
use super::{Origin, sources::contained as origin};
use crate::user_project::bindings::{self, Identity};
use crate::{
    Workspace,
    layer_relations::{self, LayerInput, Relation},
    user_project,
};
use anyhow::{Context, Result, ensure};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};
use vibe_core::{
    machine_json_path,
    manifest::{LayerName, LayerRelationKind},
};
use vibe_safefs::{ExternalStore, Project};
use vibe_spec::{DocTree, FileResolver, SelfCoordinate, SpecAddress};

pub(super) struct Selection {
    pub root: PathBuf,
    pub bound_target: Option<PathBuf>,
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
        Self::discover_anchored(root, settings, None)
    }
    pub fn discover_anchored(
        root: &Path,
        settings: Option<PathBuf>,
        bound_target: Option<&Path>,
    ) -> Result<Self> {
        let selected = Workspace::discover_selected_with_stealth(
            root,
            bound_target.map(|_| root),
            bound_target,
        )?;
        let node = selected.selected.as_str();
        let root = selected.workspace.node_abs_path(node).canonicalize()?;
        let units = optional(
            &root,
            node,
            selected.workspace.root.join(".git").exists(),
            settings,
        )
        .unwrap_or_default();
        Ok(Self {
            root,
            units,
            bound_target: selected.bound_target,
        })
    }
}
fn optional(root: &Path, node: &str, git: bool, settings: Option<PathBuf>) -> Result<Vec<Unit>> {
    let personal = vibe_core::user_project::admit_root(settings)?;
    let settings = personal.parent().context("missing settings directory")?;
    let Some(store) = ExternalStore::open_existing_disjoint(settings, &Project::open(root)?)?
    else {
        return Ok(Vec::new());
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
    let (user, over) = bound_layers(&store, settings, &id)?;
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
fn bound_layers(
    store: &ExternalStore,
    settings: &Path,
    id: &Identity,
) -> Result<(bool, Option<PathBuf>)> {
    let mapping = bindings::read(store)?;
    let user = mapping
        .user_controls
        .iter()
        .find(|c| &c.identity == id)
        .is_none_or(|c| c.user_enabled);
    let over = mapping
        .bindings
        .iter()
        .find(|b| b.identities.contains(id) && b.enabled)
        .map(|b| bindings::resolve_override_root(settings, b))
        .transpose()?;
    Ok((user, over))
}

#[cfg(test)]
#[test]
fn where_reads_stealth_binding_without_discarding_optional_layers() {
    let temp = tempfile::tempdir().unwrap();
    let settings = temp.path().join("settings");
    let store = ExternalStore::open_or_create(&settings).unwrap();
    let identity = Identity {
        kind: "git".into(),
        root: settings.to_str().unwrap().into(),
        node: ".".into(),
    };
    let id = "abcdef0123456789abcdef0123456789";
    let mapping = bindings::OverrideBindings {
        schema: 2,
        bindings: vec![bindings::Binding {
            alias: "work".into(),
            id: id.into(),
            enabled: true,
            stealth: Some(true),
            identities: vec![identity.clone()],
        }],
        user_controls: vec![],
    };
    store
        .write_durable(
            bindings::FILE,
            toml::to_string(&mapping).unwrap().as_bytes(),
        )
        .unwrap();
    assert_eq!(
        bound_layers(&store, &settings, &identity).unwrap(),
        (true, Some(settings.join("project-overrides").join(id)))
    );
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
    let host = origin(root, layer, None, Path::new("vibe.toml"), None).package?;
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
    let mut owner = origin(root, layer, None, &path, None);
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
