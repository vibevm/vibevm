//! The dialect storage form of the change model (PROP-080 ##CHANGE-MODEL-STORAGE-FORMS):
//! every open change that a recipe finds in a dialect source of the selected
//! node, lowered in memory from the source files each time it is read
//! (PROP-081 ##HOST-QUERIES-READ-SOURCES). Reading writes nothing.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS");

use specmark::spec;
use vibe_core::manifest::change::{BasePin, Operation, OperationClass};
use vibe_core::manifest::{DialectSource, SourceAnchor, SourceDescriptor};
use vibe_dialect::{AreaPath, Diagnostic, LoweredChange, SourceTree, Space};
use vibe_facts::SourceFileWitness;

use super::{CurrentDocument, DocumentForm, DocumentSet, ModelError, PayloadUnit, split_address};
use crate::change::OperationState;

/// One open change of a dialect source of the selected node, in the change
/// model of PROP-080: its id is the change name the edition gives.
#[derive(Debug, Clone, PartialEq)]
pub struct DialectChange {
    /// The change name (`shorten-idle-timeout`, `007-remember-me`).
    pub id: String,
    pub dialect: String,
    pub edition: String,
    pub mount: String,
    /// The change directory relative to the node root.
    pub directory: String,
    /// The operations with full `spec://` addresses and their pins as `base`.
    pub operations: Vec<Operation>,
    /// One unit per operation that brings one; `path` is the node path of its source file.
    pub payload: Vec<PayloadUnit>,
    /// The diagnostics of the lowering whose file lies in the change directory, as node paths.
    pub diagnostics: Vec<Diagnostic>,
    /// The change as the recipe gave it: names below the mount, files below the declared directory.
    pub lowered: LoweredChange,
}

impl DialectChange {
    /// The payload unit of one operation.
    pub fn payload_of(&self, operation: &str) -> Option<&PayloadUnit> {
        self.payload.iter().find(|unit| unit.operation == operation)
    }
}

/// Every open dialect change of the selected node, and the baseline documents
/// of its dialect sources that their operations are evaluated against.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DialectChanges {
    pub changes: Vec<DialectChange>,
    pub documents: DocumentSet,
    /// The ids of the native changes of the selected node: the directory
    /// names below `<specs root>/changes/` that `ChangeId::parse` accepts and
    /// that hold a file `change.toml` the held read returns, sorted. A bare id that is one
    /// of them has the native change as a candidate (PROP-084
    /// ##STATUS-CHANGE-SELECTION).
    pub native: Vec<String>,
    pub sources: Vec<DialectSourceRead>,
}

/// One dialect row of the selected node as `read_dialect_changes` read it:
/// its declared directory as written (`openspec`, or `.` for the node root),
/// its dialect, edition and mount, the coordinate of the node, the captured
/// source tree and its lowering.
#[derive(Debug, Clone, PartialEq)]
pub struct DialectSourceRead {
    pub anchor: SourceAnchor,
    /// Root of the authored files, not the lowered mirror.
    pub source_root: std::path::PathBuf,
    pub directory: String,
    pub dialect: String,
    pub edition: String,
    pub mount: String,
    pub coordinate: String,
    pub tree: SourceTree,
    pub lowered: vibe_dialect::Lowered,
}

impl DialectChanges {
    /// The row a change was read from (a mount names one row of a manifest).
    pub fn source_of(&self, change: &DialectChange) -> Option<&DialectSourceRead> {
        self.sources
            .iter()
            .find(|source| source.mount == change.mount)
    }
}

#[cfg(test)]
thread_local! { pub(in crate::change) static NATIVE_ENUMERATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

/// The ids of the native changes below the node at `root` (see
/// `DialectChanges::native`), listed and probed through the held no-follow
/// source read, as `list_changes` lists them (PROP-071
/// ##CHANGE-SAVED-READ); an absent or unreadable directory gives none.
fn native_ids(root: &std::path::Path) -> Vec<String> {
    #[cfg(test)]
    NATIVE_ENUMERATIONS.set(NATIVE_ENUMERATIONS.get() + 1);
    use vibe_core::manifest::change::{CHANGE_MANIFEST, CHANGES_DIR, ChangeId};
    let Ok(project) = vibe_safefs::Project::open(root) else {
        return Vec::new();
    };
    let changes = vibe_core::layout::current_specs_root().join(CHANGES_DIR);
    let owned: Vec<String> = changes
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    let parts: Vec<&str> = owned.iter().map(String::as_str).collect();
    let Ok(Some(directory)) = project.dir_if_present(&parts) else {
        return Vec::new();
    };
    let Ok(names) = project.child_names(&directory) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = names
        .into_iter()
        .filter(|name| ChangeId::parse(name).is_ok())
        .filter(|name| {
            directory
                .open_child_checked(name)
                .ok()
                .flatten()
                .is_some_and(|child| {
                    project
                        .probe_readable_source_in(&child, CHANGE_MANIFEST)
                        .is_ok()
                })
        })
        .collect();
    ids.sort();
    ids
}

#[cfg(unix)]
#[cfg(test)]
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_native_pin_transaction_unreadable_candidate() {
    use crate::change::dialect_change_cases::{REMEMBER, project};
    use std::{fs, os::unix::fs::PermissionsExt};
    let id = "chg-0123456789abcdef0123456789abcdef";
    let root = project(&[(&format!("{id}/specs/session/spec.md"), REMEMBER)]);
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let dir = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes")
        .join(id);
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("change.toml");
    fs::write(&manifest, "[").unwrap();
    let read = read_dialect_changes(&selected).unwrap();
    assert!(matches!(
        resolve(&read, id),
        Err(ModelError::AmbiguousChange { .. })
    ));
    fs::set_permissions(&manifest, fs::Permissions::from_mode(0o000)).unwrap();
    // Privileged processes can bypass mode bits: never assert a simulated denial.
    if let Err(error) = fs::File::open(&manifest) {
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        let read = read_dialect_changes(&selected).unwrap();
        assert!(matches!(resolve(&read, id), Ok(Named::Dialect(c)) if c.mount == "openspec"));
    } else {
        eprintln!("permission-denied case requires an unprivileged user");
    }
}

/// What an id given to `vibe change show` or `vibe change check` names.
pub enum Named<'a> {
    Native(&'a str),
    Dialect(&'a DialectChange),
}

/// Resolves an id: `native:<id>` names a native change, `<mount>:<name>`
/// the open change `<name>` of the dialect row with that mount; a bare id
/// names its one candidate (the native change of that id, when its
/// directory holds `change.toml`, and the open dialect changes of that
/// name), and an id without a candidate goes to the native reader
/// (PROP-084 ##STATUS-CHANGE-SELECTION).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]
pub fn resolve<'a>(read: &'a DialectChanges, id: &'a str) -> Result<Named<'a>, ModelError> {
    if let Some(native) = id.strip_prefix("native:") {
        return Ok(Named::Native(native));
    }
    if let Some((mount, name)) = id.split_once(':') {
        return read
            .changes
            .iter()
            .find(|change| change.mount == mount && change.id == name)
            .map(Named::Dialect)
            .ok_or_else(|| ModelError::NoChange { id: id.to_string() });
    }
    let native = read.native.iter().any(|native| native == id);
    let named: Vec<&DialectChange> = read
        .changes
        .iter()
        .filter(|change| change.id == id)
        .collect();
    match (native, named.as_slice()) {
        (_, []) => Ok(Named::Native(id)),
        (false, [change]) => Ok(Named::Dialect(change)),
        _ => Err(ModelError::AmbiguousChange {
            id: id.to_string(),
            candidates: native
                .then_some("native")
                .into_iter()
                .chain(named.iter().map(|change| change.mount.as_str()))
                .collect::<Vec<_>>()
                .join(", "),
        }),
    }
}

/// The node path of `file`, a path below the declared directory `directory`.
fn node_path(directory: &str, file: &str) -> String {
    if directory == "." {
        file.to_string()
    } else {
        format!("{directory}/{file}")
    }
}

/// One row as first captured: what the recheck captures again and compares.
struct Captured<'a> {
    row: &'a SourceDescriptor,
    area: &'static [AreaPath],
    witnesses: Vec<SourceFileWitness>,
}

/// The `(path, digest)` witnesses of a captured tree, by node path (PROP-081
/// ##DIALECT-SOURCE-TREE: the recheck compares digests only).
fn witnesses(directory: &str, tree: &SourceTree) -> Vec<SourceFileWitness> {
    tree.files
        .iter()
        .map(|file| SourceFileWitness::of(node_path(directory, &file.path), &file.bytes))
        .collect()
}

fn file_bytes(tree: &SourceTree, path: &str) -> Vec<u8> {
    tree.files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.bytes.clone())
        .unwrap_or_default()
}

/// Lowers every dialect row of the selected node in memory, rows in manifest
/// order and changes in the order of their recipe, and reads each open change
/// into the change model together with the baseline documents of the rows.
/// The files are captured through the held no-follow read of
/// `vibe_facts::capture_dialect_tree` and rechecked before the answer.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS")]
pub fn read_dialect_changes(
    selected: &vibe_workspace::SelectedWorkspace,
) -> Result<DialectChanges, ModelError> {
    capture_dialect_changes(selected, native_ids(&selected.selected_root), None)
}

/// Lower dialect rows using only the native candidates admitted by the caller.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES")]
pub(in crate::change) fn capture_dialect_changes(
    selected: &vibe_workspace::SelectedWorkspace,
    native: Vec<String>,
    mount: Option<&str>,
) -> Result<DialectChanges, ModelError> {
    let mut read = DialectChanges {
        native,
        ..DialectChanges::default()
    };
    let Some((_, manifest)) = selected
        .workspace
        .iter_nodes()
        .find(|(node, _)| *node == selected.selected.as_str())
    else {
        return Ok(read);
    };
    let node_rows: &[SourceDescriptor] = match &manifest.package {
        Some(package) => package.sources.as_deref(),
        None => manifest
            .project
            .as_ref()
            .and_then(|project| project.sources.as_deref()),
    }
    .unwrap_or(&[]);
    let coordinate = manifest
        .consumer_node()
        .map(|node| node.coordinate())
        .unwrap_or_default();
    let mut captured = Vec::new();
    for (row, source) in vibe_core::manifest::dialect_rows(manifest) {
        if mount.is_some_and(|m| m != source.mount) {
            continue;
        }
        let directory = row.selector().path();
        let (Some(recipe), Some(area)) = (
            vibe_dialect::recipe(&source.dialect, &source.edition),
            vibe_dialect::area(&source.dialect, &source.edition),
        ) else {
            return Err(ModelError::UnsupportedEdition {
                directory: directory.to_string(),
                dialect: source.dialect.clone(),
                edition: source.edition.clone(),
            });
        };
        let source_root = match row.anchor() {
            SourceAnchor::Project => &selected.selected_root,
            SourceAnchor::Target => selected.bound_target.as_ref().ok_or_else(|| {
                ModelError::Unavailable(
                    r#"anchor = "target" requires --source-dir or a bound stealth checkout"#.into(),
                )
            })?,
        };
        let tree = capture_source(&selected.selected_root, source_root, row, area, node_rows)?;
        captured.push(Captured {
            row,
            area,
            witnesses: witnesses(directory, &tree),
        });
        let lowered = recipe.lower(&tree);
        for document in lowered
            .documents
            .iter()
            .filter(|document| document.space == Space::Baseline)
        {
            let address = format!("spec://{coordinate}/{}/{}", source.mount, document.path);
            let Some((key, _)) = split_address(&address) else {
                continue;
            };
            read.documents.documents.insert(
                key.clone(),
                CurrentDocument {
                    document: key,
                    path: node_path(directory, &document.source),
                    form: DocumentForm::Markdown,
                    bytes: file_bytes(&tree, &document.source),
                    doc: document.doc.clone(),
                },
            );
        }
        for change in lowered
            .changes
            .iter()
            .filter(|change| change.space == Space::Change)
        {
            read.changes.push(dialect_change(
                change,
                directory,
                source,
                &coordinate,
                &tree,
                &lowered.diagnostics,
            ));
        }
        read.sources.push(DialectSourceRead {
            anchor: row.anchor(),
            source_root: source_root.clone(),
            directory: directory.to_string(),
            dialect: source.dialect.clone(),
            edition: source.edition.clone(),
            mount: source.mount.clone(),
            coordinate: coordinate.clone(),
            tree,
            lowered,
        });
    }
    // PROP-081 ##DIALECT-SOURCE-TREE: before answering, capture every row
    // again through the same walker and compare digests only; these bytes
    // are never lowered.
    for (row, source) in captured.iter().zip(&read.sources) {
        let again = capture_source(
            &selected.selected_root,
            &source.source_root,
            row.row,
            row.area,
            node_rows,
        )?;
        if witnesses(&source.directory, &again) != row.witnesses {
            return Err(ModelError::SourceChanged {
                directory: source.directory.clone(),
            });
        }
    }
    Ok(read)
}

fn capture_source(
    project: &std::path::Path,
    root: &std::path::Path,
    row: &SourceDescriptor,
    area: &[AreaPath],
    rows: &[SourceDescriptor],
) -> Result<SourceTree, ModelError> {
    match row.anchor() {
        SourceAnchor::Project => {
            vibe_facts::capture_dialect_tree(root, row.selector().path(), area, rows)
        }
        SourceAnchor::Target => {
            vibe_facts::capture_dialect_tree_anchored(project, Some(root), row, Default::default())
        }
    }
    .map_err(|error| ModelError::Unavailable(format!("{}: {error}", row.selector().path())))
}

fn dialect_change(
    change: &LoweredChange,
    directory: &str,
    source: &DialectSource,
    coordinate: &str,
    tree: &SourceTree,
    diagnostics: &[Diagnostic],
) -> DialectChange {
    let mut operations = Vec::new();
    let mut payload = Vec::new();
    for lowered in &change.operations {
        let document = format!("spec://{coordinate}/{}/{}", source.mount, lowered.document);
        let file = node_path(directory, &lowered.source);
        if let Some(section) = &lowered.payload {
            payload.push(PayloadUnit {
                operation: lowered.id.clone(),
                path: file.clone(),
                bytes: file_bytes(tree, &lowered.source),
                section: section.clone(),
            });
        }
        operations.push(Operation {
            id: lowered.id.clone(),
            class: lowered.class,
            target: format!("{document}#{}", lowered.target),
            parent: match (&lowered.parent, lowered.class) {
                (Some(parent), _) => Some(format!("{document}#{parent}")),
                (None, OperationClass::Add | OperationClass::Move) => Some(document.clone()),
                (None, _) => None,
            },
            base: match lowered.base.as_deref() {
                None => BasePin::Unpinned,
                Some("absent") => BasePin::Absent,
                Some(digest) => BasePin::Digest(digest.to_string()),
            },
            to_key: lowered.to_key.clone(),
            reason: lowered.reason.clone(),
            heir: lowered.heir.clone(),
            payload: lowered.payload.as_ref().map(|_| file.clone()),
        });
    }
    let prefix = format!("{}/", change.directory);
    let diagnostics = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic
                .file
                .as_deref()
                .is_some_and(|file| file.starts_with(&prefix))
        })
        .map(|diagnostic| Diagnostic {
            file: diagnostic
                .file
                .as_deref()
                .map(|file| node_path(directory, file)),
            ..diagnostic.clone()
        })
        .collect();
    DialectChange {
        id: change.name.clone(),
        dialect: source.dialect.clone(),
        edition: source.edition.clone(),
        mount: source.mount.clone(),
        directory: node_path(directory, &change.directory),
        operations,
        payload,
        diagnostics,
        lowered: change.clone(),
    }
}

/// The freshness and the already-applied mark of every operation of a
/// dialect change against `docs`, by the rules of native changes; a rename
/// gives its unit the id of the title policy, `encode_title(to_key)`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION")]
pub fn dialect_operation_states(change: &DialectChange, docs: &DocumentSet) -> Vec<OperationState> {
    change
        .operations
        .iter()
        .map(|operation| {
            let new_id = operation
                .to_key
                .as_deref()
                .and_then(|key| vibe_specdoc::names::encode_title(key).ok());
            crate::change::freshness::state_of(
                operation,
                change.payload_of(&operation.id).map(|unit| &unit.section),
                docs,
                new_id.as_deref(),
            )
        })
        .collect()
}
