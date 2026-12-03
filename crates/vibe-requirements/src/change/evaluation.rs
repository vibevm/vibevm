specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES");

use super::{
    ChangeModel, DialectChange, DialectSourceRead, DocumentSet, FoldEvaluation, ModelError, Named,
    model::{capture_dialect_changes, split_address},
    plan_dialect_fold, plan_fold, read_change_model, read_documents,
    replay::{self, FrozenBaseline, GitTree, ReplayError},
    resolve,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
};
use vibe_core::{
    layout,
    manifest::{
        self, SelectedSource, SourceInterpretation, SourceSelector,
        change::{CHANGE_MANIFEST, CHANGES_DIR, CLOSURE_FILE, ChangeId},
    },
};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

/// The exact source inputs used to plan the fold.
#[derive(Debug)]
pub enum EvaluationSource {
    Native(ChangeModel),
    Dialect {
        change: DialectChange,
        source: DialectSourceRead,
    },
}

/// A read-only evaluation with its inputs retained for review and coverage.
#[derive(Debug)]
pub struct HeldEvaluation {
    pub evaluation: FoldEvaluation,
    pub baseline: DocumentSet,
    pub source: EvaluationSource,
    pub target_ref: String,
    pub target_oid: Option<String>,
    pub repository_root: PathBuf,
    /// Logical documents mapped to candidate paths relative to `repository_root`.
    pub native_candidates: BTreeMap<String, Vec<String>>,
}

fn unavailable(path: &Path) -> ModelError {
    ModelError::Unavailable(vibe_core::machine_json_path(path))
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES"
)]
fn native_present(
    selected: &SelectedWorkspace,
    name: &str,
    replay: bool,
) -> Result<bool, ModelError> {
    if ChangeId::parse(name).is_err() {
        return Ok(false);
    }
    let project =
        Project::open(&selected.selected_root).map_err(|_| unavailable(&selected.selected_root))?;
    let path = layout::current_specs_root().join(CHANGES_DIR).join(name);
    let relative = vibe_core::machine_json_path(&path);
    let Some(dir) = project
        .dir_if_present(&relative.split('/').collect::<Vec<_>>())
        .map_err(|_| unavailable(&path))?
    else {
        return Ok(false);
    };
    if project
        .probe_readable_source_in(&dir, CHANGE_MANIFEST)
        .is_err()
    {
        return Ok(false);
    }
    Ok(replay
        || project
            .read_source_bytes_in(&dir, CLOSURE_FILE)
            .map_err(|_| unavailable(&path.join(CLOSURE_FILE)))?
            .is_none())
}

// Ask for the path upwards, rather than trying to decode the absolute path printed by Git.
// A non-Git project can still be reviewed; it simply has no history to consult.
fn repository_root(workspace: &Path) -> PathBuf {
    let up = Command::new("git")
        .current_dir(workspace)
        .args(["rev-parse", "--show-cdup"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok());
    up.and_then(|s| {
        workspace
            .ancestors()
            .nth(s.trim_end().split('/').filter(|p| *p == "..").count())
    })
    .unwrap_or(workspace)
    .to_owned()
}

fn relative(root: &Path, path: &Path) -> Result<String, ReplayError> {
    path.strip_prefix(root)
        .map(vibe_core::machine_json_path)
        .map_err(|_| ReplayError::InvalidTree(path.display().to_string()))
}

/// Preserve candidate filenames even for a missing working document: a previous
/// commit may contain it in a native location admitted by this node.
fn working_candidates(
    selected: &SelectedWorkspace,
    root: &Path,
    docs: &DocumentSet,
    model: &ChangeModel,
) -> Result<BTreeMap<String, Vec<String>>, ReplayError> {
    let (_, manifest) = selected
        .workspace
        .iter_nodes()
        .find(|(n, _)| *n == selected.selected.as_str())
        .ok_or_else(|| unavailable(&selected.selected_root))?;
    let rows = manifest
        .package
        .as_ref()
        .and_then(|p| p.sources.as_deref())
        .or_else(|| manifest.project.as_ref()?.sources.as_deref());
    let explicit = rows.is_some_and(manifest::sources_opt_in);
    let rows = rows.unwrap_or_default();
    let specs = vibe_core::machine_json_path(&layout::current_specs_root());
    let prefix = relative(root, &selected.selected_root)?;
    let paths: BTreeSet<_> = model
        .operations
        .iter()
        .flat_map(|op| std::iter::once(&op.target).chain(&op.parent))
        .filter_map(|a| split_address(a).map(|(d, _)| d))
        .collect();
    let mut candidates = BTreeMap::new();
    for document in paths {
        let mut files = BTreeSet::new();
        if let Some(doc) = docs.get(&document) {
            files.insert(doc.path.clone());
        }
        if explicit {
            for row in rows {
                if let SourceSelector::File(path) = row.selector()
                    && vibe_spec::canonical_doc_path(path) == document
                {
                    files.insert(path.clone());
                }
            }
        }
        for base in ["", layout::LEGACY_SPECS_DIR, &specs] {
            if !explicit && base != specs {
                continue;
            }
            for ext in ["md", "xml"] {
                let path = Path::new(base).join(format!("{document}.{ext}"));
                let path = vibe_core::machine_json_path(&path);
                if vibe_spec::canonical_doc_path(&path) == document {
                    files.insert(path);
                }
            }
        }
        let mut admitted = Vec::new();
        for path in files {
            if document.starts_with("changes/")
                || manifest::in_mount_directory(rows, &path)
                || (layout::is_reserved_boot_source(Path::new(&path))
                    && !layout::is_reserved_boot_authored_input(Path::new(&path)))
            {
                continue;
            }
            if explicit
                && !matches!(manifest::select_source_rows(model.manifest.coordinate(), rows, &path).map_err(|_| ModelError::Unavailable(path.clone()))?, SelectedSource::Descriptor {descriptor, ..} if descriptor.interpretation()==SourceInterpretation::VibeSpec)
            {
                continue;
            }
            admitted.push(vibe_core::machine_json_path(&Path::new(&prefix).join(path)));
        }
        candidates.insert(document, admitted);
    }
    Ok(candidates)
}

/// Plan exactly one open change, or replay a named native change (including a closed one).
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES"
)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
pub fn evaluate(
    selected: &SelectedWorkspace,
    id: &str,
    against: Option<&str>,
    today: &str,
) -> Result<HeldEvaluation, ReplayError> {
    let (mount, name) = id.split_once(':').map_or((None, id), |(m, n)| (Some(m), n));
    let native =
        mount.is_none_or(|m| m == "native") && native_present(selected, name, against.is_some())?;
    let read = if mount == Some("native") {
        Default::default()
    } else {
        capture_dialect_changes(
            selected,
            native.then(|| name.to_owned()).into_iter().collect(),
            mount,
        )?
    };
    let repository_root = repository_root(&selected.workspace.root);
    let no_change = || ModelError::NoChange { id: id.into() };
    let (evaluation, baseline, source, native_candidates, target_oid) = match resolve(&read, id)? {
        Named::Native(_) if !native => return Err(no_change().into()),
        Named::Native(id) => {
            let model = read_change_model(selected, id)?;
            let (docs, candidates, oid) = if let Some(reference) = against {
                let tree = GitTree::freeze(&repository_root, reference)?;
                let prefix = relative(&repository_root, &selected.workspace.root)?;
                let FrozenBaseline { docs, candidates } =
                    replay::baseline(&tree, &prefix, selected.selected.as_str(), &model)?;
                (docs, candidates, Some(tree.oid().to_owned()))
            } else {
                let docs = read_documents(selected, &model)?;
                let candidates = working_candidates(selected, &repository_root, &docs, &model)?;
                (docs, candidates, None)
            };
            (
                plan_fold(&model, &docs, false),
                docs,
                EvaluationSource::Native(model),
                candidates,
                oid,
            )
        }
        Named::Dialect(change) => {
            if against.is_some() {
                return Err(ReplayError::UnsupportedDialect(id.into()));
            }
            let fold = plan_dialect_fold(&read, change, false, today).ok_or_else(no_change)?;
            if fold.stopped {
                let diagnostic = fold
                    .evaluation
                    .plan
                    .diagnostics
                    .into_iter()
                    .next()
                    .ok_or_else(no_change)?;
                return Err(ReplayError::Stopped(Box::new(diagnostic)));
            }
            let source = EvaluationSource::Dialect {
                change: change.clone(),
                source: read.source_of(change).ok_or_else(no_change)?.clone(),
            };
            (
                fold.evaluation,
                read.documents,
                source,
                BTreeMap::new(),
                None,
            )
        }
    };
    Ok(HeldEvaluation {
        evaluation,
        baseline,
        source,
        target_ref: against.unwrap_or("working-tree").to_owned(),
        target_oid,
        repository_root,
        native_candidates,
    })
}
