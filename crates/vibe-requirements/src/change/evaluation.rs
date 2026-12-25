#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES");

use super::{
    ChangeModel, DialectChange, DialectSourceRead, DocumentSet, FoldEvaluation, ModelError, Named,
    model::{capture_dialect_changes, split_address},
    plan_dialect_fold, plan_fold, read_documents, read_saved_change,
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

#[derive(Debug, Default, Clone)]
pub enum EvaluationTarget {
    #[default]
    WorkingTree,
    Replay {
        reference: String,
        oid: String,
    },
}

#[derive(Debug, Default, Clone)]
pub struct EvaluationWitness {
    pub evaluation_oid: Option<String>,
}

// Status alone cannot witness parser inputs. Only attest observations that can
// also be reconstructed from the frozen tree, including their selection.
pub(crate) struct ReadBracket<'a> {
    root: &'a Path,
    tree: Option<GitTree>,
}

impl<'a> ReadBracket<'a> {
    fn clean(root: &Path) -> bool {
        Command::new("git")
            .current_dir(root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args([
                "-c",
                "core.fsmonitor=false",
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ])
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.is_empty())
    }
    pub(crate) fn begin(root: &'a Path, selected: &SelectedWorkspace) -> Self {
        let capture = || {
            // Multi-node discovery, mounted sources and installed packages require
            // additional selection witnesses; never infer those from host HEAD.
            let manifest = &selected.workspace.root_manifest;
            if repository_root(root) != root
                || selected.selected_root != root
                || selected.workspace.root != root
                || !selected.workspace.is_standalone()
                || !manifest::dialect_rows(manifest).is_empty()
                || !Self::clean(root)
            {
                return None;
            }
            let tree = GitTree::freeze(root, "HEAD").ok()?;
            let bytes = tree.bytes("vibe.toml").ok()??;
            (manifest::Manifest::parse_str(std::str::from_utf8(&bytes).ok()?)
                .ok()?
                .eq(manifest))
            .then_some(tree)
        };
        Self {
            root,
            tree: capture(),
        }
    }
    pub(crate) fn finish(self, verify: impl FnOnce(&GitTree) -> Option<bool>) -> EvaluationWitness {
        let evaluation_oid = self.tree.and_then(|tree| {
            (verify(&tree)?
                && Self::clean(self.root)
                && GitTree::resolve_commit(self.root, "HEAD").ok()? == tree.oid())
            .then(|| tree.oid().to_owned())
        });
        EvaluationWitness { evaluation_oid }
    }
}

/// A read-only evaluation with its inputs retained for review and coverage.
#[derive(Debug)]
pub struct HeldEvaluation {
    pub evaluation: FoldEvaluation,
    pub baseline: DocumentSet,
    pub source: EvaluationSource,
    pub target: EvaluationTarget,
    pub witness: EvaluationWitness,
    pub target_ref: String,
    pub target_oid: Option<String>,
    pub repository_root: PathBuf,
    /// Logical documents mapped to candidate paths relative to `repository_root`.
    pub native_candidates: BTreeMap<String, Vec<String>>,
}

#[cfg(test)]
#[path = "../coverage/query_tests.rs"]
mod query_tests;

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
    let repository_root = repository_root(&selected.workspace.root);
    let bracket = against
        .is_none()
        .then(|| ReadBracket::begin(&repository_root, selected));
    let mut declaration = None;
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
    let no_change = || ModelError::NoChange { id: id.into() };
    let (evaluation, baseline, source, native_candidates, target_oid) = match resolve(&read, id)? {
        Named::Native(_) if !native => return Err(no_change().into()),
        Named::Native(id) => {
            let saved = read_saved_change(
                &selected.selected_root,
                selected.selected.as_str(),
                None,
                id,
            )
            .map_err(ModelError::from)?;
            let model = super::model::read_declared_model(
                selected,
                saved.manifest,
                &saved.input_observations,
            )?;
            declaration = Some((saved.manifest_bytes, saved.input_observations));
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
    let witness = bracket
        .map(|b| {
            b.finish(|tree| {
                let EvaluationSource::Native(model) = &source else {
                    return None;
                };
                let (manifest, roles) = declaration?;
                let dir = &model.directory;
                let matches = |p: &Path, bytes: Option<&[u8]>| {
                    Some(
                        tree.bytes(&vibe_core::machine_json_path(p))
                            .ok()?
                            .as_deref()
                            == bytes,
                    )
                };
                if !matches(&dir.join(CHANGE_MANIFEST), Some(&manifest))?
                    || !matches(&dir.join(CLOSURE_FILE), None)?
                    || !matches(
                        &dir.join("delta.toml"),
                        model.delta_text.as_ref().map(|s| s.as_bytes()),
                    )?
                {
                    return None;
                }
                for (path, bytes) in roles {
                    if !matches(&path, Some(&bytes))? {
                        return None;
                    }
                }
                for p in &model.payload {
                    if !matches(&dir.join(&p.path), Some(&p.bytes))? {
                        return None;
                    }
                }
                Some(replay::baseline(tree, "", ".", model).ok()?.docs == baseline)
            })
        })
        .unwrap_or_default();
    let target = match (against, &target_oid) {
        (Some(reference), Some(oid)) => EvaluationTarget::Replay {
            reference: reference.into(),
            oid: oid.clone(),
        },
        _ => EvaluationTarget::WorkingTree,
    };
    Ok(HeldEvaluation {
        target,
        witness,
        evaluation,
        baseline,
        source,
        target_ref: against.unwrap_or("working-tree").to_owned(),
        target_oid,
        repository_root,
        native_candidates,
    })
}

use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

fn block_ids(blocks: &[BlockNode], ids: &mut BTreeSet<String>) {
    let mut collect = |unit: &Unit| {
        if let Some(fact) = &unit.fact
            && !fact
                .status
                .as_ref()
                .is_some_and(|s| s.state == progress_core::model::State::Void)
        {
            ids.extend(fact.id.iter().cloned());
        }
    };
    for node in blocks {
        match &node.block {
            Block::Paragraph(u)
            | Block::Quote(u)
            | Block::Note { body: u, .. }
            | Block::Figure { caption: u, .. } => collect(u),
            Block::List { items, .. } => items.iter().for_each(&mut collect),
            Block::Table { rows } => rows.iter().flatten().for_each(&mut collect),
            _ => {}
        }
    }
}

pub(super) fn section_ids(section: &Section, ids: &mut BTreeSet<String>) {
    if !super::model::is_tombstone(section) {
        ids.extend(section.id.iter().cloned());
        block_ids(&section.blocks, ids);
        for child in &section.sections {
            section_ids(child, ids);
        }
    }
}

/// Collect live section and fact IDs, excluding tombstones and their subtrees.
/// ```no_run
/// use vibe_requirements::change::evaluation::live_anchor_ids;
/// assert!(live_anchor_ids(&Default::default()).is_empty());
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub fn live_anchor_ids(doc: &SpecDoc) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    block_ids(&doc.preamble, &mut ids);
    for section in &doc.sections {
        section_ids(section, &mut ids);
    }
    ids
}

impl HeldEvaluation {
    /// Project the live anchors supplied or withdrawn by applied operations.
    pub fn anchor_delta(&self) -> (BTreeMap<String, String>, BTreeSet<String>) {
        let coordinate = match &self.source {
            EvaluationSource::Native(model) => model.manifest.coordinate(),
            EvaluationSource::Dialect { source, .. } => source.coordinate.as_str(),
        };
        let mut new = BTreeMap::new();
        let mut removed = BTreeSet::new();
        for (doc, after) in &self.evaluation.documents {
            let base = format!("spec://{coordinate}/{doc}");
            let before_ids = self
                .baseline
                .get(doc)
                .map(|d| live_anchor_ids(&d.doc))
                .unwrap_or_default();
            let after_ids = live_anchor_ids(after);
            removed.extend(
                before_ids
                    .difference(&after_ids)
                    .map(|id| format!("{base}#{id}")),
            );
            for r in &self.evaluation.plan.operations {
                if r.outcome != super::OperationOutcome::Apply
                    || r.target.split('#').next() != Some(&base)
                {
                    continue;
                }
                if r.class == "add-doc" {
                    new.insert(
                        format!("{}#root", r.target.trim_end_matches("#root")),
                        r.id.clone(),
                    );
                    continue;
                }
                let payload = match &self.source {
                    EvaluationSource::Native(model) => model.payload_of(&r.id),
                    EvaluationSource::Dialect { change, .. } => change.payload_of(&r.id),
                };
                let mut candidates = BTreeSet::new();
                if let Some(unit) = payload {
                    section_ids(&unit.section, &mut candidates);
                }
                if let Some((_, id)) = r.renamed_to.as_ref().unwrap_or(&r.target).split_once('#') {
                    candidates.insert(id.to_owned());
                }
                for id in candidates.intersection(&after_ids) {
                    new.insert(format!("{base}#{id}"), r.id.clone());
                }
            }
        }
        (new, removed)
    }
}
