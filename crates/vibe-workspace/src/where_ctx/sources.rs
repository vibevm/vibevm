//! Ownership and author paths for reverse-context hits.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE");

use crate::vibedeps;
use specmark::spec;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use vibe_core::{
    layout, machine_json_path,
    manifest::{LockedPackage, Lockfile, Manifest, SourceKind, dialect_rows, mount_directory},
    remap::ByteLocation,
};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest};

/// The known owner of a hit, independent of whether an author file is available.
#[derive(Default, Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE")]
pub struct Origin {
    pub package: Option<String>,
    pub version: Option<String>,
    pub layer: Option<String>,
    pub editable_source_path: Option<String>,
}

/// Resolve a hit against its already admitted layer root. Does not select or enable layers.
/// ```
/// use vibe_workspace::where_ctx::origin;
/// use std::path::Path;
/// let hit = origin(Path::new("."), "unknown", None, Path::new("absent"));
/// assert_eq!(hit.editable_source_path, None);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE")]
pub fn origin(root: &Path, layer: &str, coordinate: Option<&str>, source: &Path) -> Origin {
    origin_with_policy(root, layer, coordinate, source, true, None)
}

/// Inspector queries do not enroll a new root merely by observing a lock URL.
pub(super) fn contained(
    root: &Path,
    layer: &str,
    coordinate: Option<&str>,
    source: &Path,
    bound_target: Option<&Path>,
) -> Origin {
    origin_with_policy(root, layer, coordinate, source, false, bound_target)
}

fn origin_with_policy(
    root: &Path,
    layer: &str,
    coordinate: Option<&str>,
    source: &Path,
    external: bool,
    bound_target: Option<&Path>,
) -> Origin {
    let mut hit = Origin::default();
    hit.layer = match layer {
        "project" | "dependency" | "personal" | "override" => Some(layer.into()),
        "user" => Some("personal".into()),
        _ => return hit,
    };
    if !root.is_absolute() {
        return hit;
    }
    let rel = source.strip_prefix(root).unwrap_or(source);
    if !normal(rel) {
        return hit;
    }
    let Ok(root) = root.canonicalize() else {
        return hit;
    };
    let path = if layer == "dependency" || rel.starts_with(layout::current_vibedeps_root()) {
        hit.layer = Some("dependency".into());
        dependency(&root, rel, coordinate, &mut hit, external)
    } else {
        manifest(&root).and_then(|m| {
            let owner = m.consumer_node()?.coordinate();
            if coordinate.is_some_and(|c| c != owner) {
                return None;
            }
            hit.package = Some(owner);
            hit.version = m
                .package
                .as_ref()
                .map(|p| p.version.to_string())
                .or_else(|| m.project.as_ref().map(|p| p.version.clone()));
            author(&root, &root, rel, &m, bound_target)
        })
    };
    hit.editable_source_path = path.and_then(|p| p.to_str().map(|_| machine_json_path(&p)));
    hit
}

fn normal(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|c| match c {
            Component::Normal(s) => s.to_str().is_some_and(|s| !s.contains(['\\', ':'])),
            _ => false,
        })
}

fn file(root: &Path, rel: &Path) -> Option<PathBuf> {
    if !normal(rel) {
        return None;
    }
    let path = root.join(rel);
    vibe_safefs::ensure_no_follow_walk(root, &path, false).ok()?;
    let path = path.canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}

pub(super) fn manifest(root: &Path) -> Option<Manifest> {
    Manifest::parse_str(&fs::read_to_string(file(root, Path::new(Manifest::FILENAME))?).ok()?).ok()
}

fn generated(path: &Path) -> bool {
    let mut rest = path.components();
    while let Some(c) = rest.next() {
        let parent = c.as_os_str().to_str();
        // Tool-local skills and role directories can contain published projections.
        if parent.is_some_and(|p| p.starts_with('.'))
            && (rest.as_path().starts_with("skills") || rest.as_path().starts_with("agents"))
        {
            return true;
        }
        if matches!(
            parent,
            Some(
                ".vibe"
                    | ".git"
                    | "target"
                    | "node_modules"
                    | "vibedeps"
                    | "vibefacts"
                    | ".vibe-slot.toml"
                    | ".vibe-derived.toml"
                    | "LOWERED.toml"
            )
        ) || layout::is_generated_boot_output(rest.as_path())
        {
            return true;
        }
    }
    layout::is_generated_boot_output(path)
}

// A relocated slot or stale mirror is still not an author tree.
fn generated_tree(root: &Path, rel: &Path) -> bool {
    rel.ancestors().skip(1).any(|p| {
        [
            LOWERED_MANIFEST_FILE,
            layout::SLOT_RECORD_FILENAME,
            vibedeps::DERIVED_MANIFEST_FILENAME,
        ]
        .iter()
        .any(|marker| fs::symlink_metadata(root.join(p).join(marker)).is_ok())
    })
}

fn author(
    root: &Path,
    view: &Path,
    rel: &Path,
    m: &Manifest,
    bound_target: Option<&Path>,
) -> Option<PathBuf> {
    let dialects = dialect_rows(m);
    for (row, source) in &dialects {
        let target = if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
            bound_target
        } else {
            Some(root)
        };
        let Some(target) = target else {
            continue;
        };
        let mount = PathBuf::from(
            if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
                let key = crate::user_project::stealth::checkout_key(target).ok()?;
                vibe_core::manifest::target_mirror_directory(&key, &source.mount)
            } else {
                mount_directory(&source.mount)
            },
        );
        let Ok(inner) = rel.strip_prefix(&mount) else {
            continue;
        };
        let output = file(view, rel)?;
        let record = file(view, &mount.join(LOWERED_MANIFEST_FILE))?;
        let tree = LoweredManifest::parse(&fs::read_to_string(record).ok()?).ok()?;
        let recipe = vibe_dialect::recipe(&source.dialect, &source.edition)?;
        let area = vibe_dialect::area(&source.dialect, &source.edition)?;
        if tree.source_directory != row.selector().path()
            || tree.recipe != recipe.id().to_string()
            || tree.converter_recipe != vibedeps::CONVERTER_RECIPE
        {
            return None;
        }
        let name = machine_json_path(inner);
        let name = name.strip_suffix(".xml")?;
        let doc = tree.documents.iter().find(|d| d.path == name)?;
        if !normal(Path::new(&doc.source)) || !vibe_dialect::in_area(area, &doc.source) {
            return None;
        }
        let path = if tree.source_directory == "." {
            PathBuf::from(&doc.source)
        } else {
            Path::new(&tree.source_directory).join(&doc.source)
        };
        if dialects
            .iter()
            .any(|(_, d)| path.starts_with(mount_directory(&d.mount)))
        {
            return None;
        }
        let src = plain_author(target, &path)?;
        return (doc.source_sha256 == format!("sha256:{}", vibedeps::sha256_file(&src).ok()?)
            && doc.output_sha256 == format!("sha256:{}", vibedeps::sha256_file(&output).ok()?))
        .then_some(src);
    }
    plain_author(root, rel)
}

fn plain_author(root: &Path, rel: &Path) -> Option<PathBuf> {
    if generated(rel) {
        return None;
    }
    let path = file(root, rel)?;
    (!generated_tree(root, rel)).then_some(path)
}

fn dependency(
    root: &Path,
    rel: &Path,
    coordinate: Option<&str>,
    hit: &mut Origin,
    external: bool,
) -> Option<PathBuf> {
    let lock = Lockfile::read(file(root, Path::new(Lockfile::FILENAME))?).ok()?;
    let mut rows = lock.packages.iter().filter_map(|p| {
        let slot = if p.materialization.is_in_place() {
            vibedeps::in_place_slot_rel_path(&p.group, p.name.as_str())
        } else {
            vibedeps::slot_rel_path(&p.group, p.name.as_str(), &p.version)
        };
        Some((p, rel.strip_prefix(&slot).ok()?, root.join(slot)))
    });
    let (p, inner, slot) = rows.next()?;
    let owner = format!("{}/{}", p.group, p.name);
    if rows.next().is_some() || coordinate.is_some_and(|c| c != owner) {
        return None;
    }
    hit.package = Some(owner);
    hit.version = Some(p.version.to_string());
    let output = file(root, rel)?;
    if generated(inner) {
        return None;
    }
    let local = layout::current_packages_root()
        .join(p.group.as_str())
        .join(p.name.as_str())
        .join(format!("v{}", p.version));
    let pkg = if fs::symlink_metadata(root.join(&local)).is_ok() {
        root.join(local)
    } else {
        locked_local(root, p)?
    };
    if !external && !pkg.strip_prefix(root).ok().is_some_and(normal) {
        return None;
    }
    // The local directory in a lock is evidence, not permission to edit another slot or a cache.
    let anchor = pkg.ancestors().last()?;
    vibe_safefs::ensure_no_follow_walk(anchor, &pkg, false).ok()?;
    let pkg = pkg.canonicalize().ok()?;
    if generated(pkg.strip_prefix(root).unwrap_or(&pkg))
        || pkg.ancestors().any(|a| {
            a.join(layout::SLOT_RECORD_FILENAME)
                .symlink_metadata()
                .is_ok()
        })
    {
        return None;
    }
    let m = manifest(&pkg)?;
    let meta = m.package.as_ref()?;
    if meta.group != p.group || meta.name != p.name.as_str() || meta.version != p.version {
        return None;
    }
    let is_mount = dialect_rows(&m)
        .iter()
        .any(|(_, d)| inner.starts_with(mount_directory(&d.mount)));
    if is_mount {
        return author(&pkg, &slot, inner, &m, None);
    }
    let path = match fs::symlink_metadata(slot.join(layout::SLOT_RECORD_FILENAME)) {
        Ok(_) => {
            let record = vibedeps::read_slot_record(&slot).ok()?;
            if record.source_hash != p.content_hash {
                return None;
            }
            let name = machine_json_path(inner);
            let row = record.files.iter().find(|row| row.path == name)?;
            if row.sha256 != vibedeps::sha256_file(&output).ok()? {
                return None;
            }
            row.source
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| inner.to_path_buf())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if slot
                .join(vibedeps::DERIVED_MANIFEST_FILENAME)
                .symlink_metadata()
                .is_ok()
            {
                return None;
            }
            // Without a conversion record, only an unchanged copy proves the correspondence.
            let src = plain_author(&pkg, inner)?;
            if vibedeps::sha256_file(&src).ok()? != vibedeps::sha256_file(&output).ok()? {
                return None;
            }
            inner.to_path_buf()
        }
        Err(_) => return None,
    };
    author(&pkg, &pkg, &path, &m, None)
}

fn locked_local(root: &Path, p: &LockedPackage) -> Option<PathBuf> {
    let url = p.source_url.as_str();
    if p.source_kind == Some(SourceKind::Path) {
        let rel = Path::new(url);
        return normal(rel).then(|| root.join(rel));
    }
    if p.source_ref.is_some() || !url.starts_with("file:///") {
        return None;
    }
    match ByteLocation::parse(url).ok()? {
        ByteLocation::Local(path) if path.is_absolute() => Some(path),
        _ => None,
    }
}

/// Physical checkout caches keep the same logical document addresses as project mirrors.
pub(super) fn logical_path(root: &Path, source: &Path, bound_target: Option<&Path>) -> PathBuf {
    let Some(target) = bound_target else {
        return source.to_owned();
    };
    let Some(manifest) = manifest(root) else {
        return source.to_owned();
    };
    let Ok(key) = crate::user_project::stealth::checkout_key(target) else {
        return source.to_owned();
    };
    for (row, dialect) in dialect_rows(&manifest) {
        if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
            let mount = vibe_core::manifest::target_mirror_directory(&key, &dialect.mount);
            if let Ok(inner) = source.strip_prefix(&mount) {
                return Path::new(&mount_directory(&dialect.mount)).join(inner);
            }
        }
    }
    source.to_owned()
}

#[cfg(test)]
mod target_tests {
    use super::*;

    struct NoCode;
    impl crate::where_ctx::CodePositionProvider for NoCode {
        fn hits(
            &self,
            _: &Path,
            _: &Path,
            _: u64,
        ) -> anyhow::Result<Vec<crate::where_ctx::WhereHit>> {
            Ok(vec![])
        }
    }
    #[test]
    fn bound_target_origin_resolves_only_active_checkout() {
        let root = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let sibling = tempfile::tempdir().unwrap();
        let text = "[project]\nname='demo'\ngroup='org.acme'\nversion='1.0.0'\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\nanchor='target'\n";
        fs::write(root.path().join("vibe.toml"), text).unwrap();
        let authored = target.path().join("openspec/specs/session/spec.md");
        fs::create_dir_all(authored.parent().unwrap()).unwrap();
        fs::write(&authored, "# Session\n\n## Purpose\n\nSession management.\n\n## Requirements\n\n### Requirement: Timeout\n\nThe system SHALL end idle sessions.\n\n#### Scenario: Idle\n\n- **WHEN** a session is idle\n- **THEN** the session ends\n").unwrap();
        let m = Manifest::parse_str(text).unwrap();
        crate::install::sync_node_dialect_mirrors_anchored(root.path(), &m, Some(target.path()))
            .unwrap();
        let key = crate::user_project::stealth::checkout_key(target.path()).unwrap();
        let mount = vibe_core::manifest::target_mirror_directory(&key, "openspec");
        let record = LoweredManifest::parse(
            &fs::read_to_string(root.path().join(&mount).join(LOWERED_MANIFEST_FILE)).unwrap(),
        )
        .unwrap();
        let rel = PathBuf::from(format!("{mount}/{}.xml", record.documents[0].path));
        let owner = contained(root.path(), "project", None, &rel, Some(target.path()));
        assert_eq!(
            owner.editable_source_path,
            Some(machine_json_path(&authored.canonicalize().unwrap()))
        );
        assert!(
            contained(root.path(), "project", None, &rel, Some(sibling.path()))
                .editable_source_path
                .is_none()
        );
        assert!(
            contained(root.path(), "project", None, &rel, None)
                .editable_source_path
                .is_none()
        );
        let logical = logical_path(root.path(), &rel, Some(target.path()));
        assert!(logical.starts_with(mount_directory("openspec")));
        assert!(!logical.starts_with(".vibe"));
        let report = crate::where_ctx::WhereReport::inspect_anchored(
            root.path(),
            Some(target.path()),
            "idle",
            50,
            &NoCode,
        )
        .unwrap();
        assert!(!report.hits.is_empty());
        assert!(report.hits.iter().all(|h| h.editable_source_path.as_deref() == owner.editable_source_path.as_deref()));
        assert!(report.hits.iter().all(|h| {
            !h.spec_uri
                .as_deref()
                .unwrap_or_default()
                .contains(".vibe/mirrors")
        }));
    }
}
