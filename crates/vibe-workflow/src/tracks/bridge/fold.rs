//! A reviewed native fold over the pinned tree, never the dirty working documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
use super::*;
use crate::{decision::FileEffect, error::WorkflowRefusal};
use progress_core::{
    evidence::NoEvidence,
    model::{ArtifactRequirements, Granularity, Marker, MarkerForm, State},
    terminal::{TerminalOutcome, resolve_terminal},
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_requirements::change::{
    ChangeModel, DocumentForm, OperationClass, OperationOutcome, WritablePreview, plan_fold,
    replay::{GitTree, baseline},
    review::ChangeReviewReport,
};
use vibe_specdoc::doc::{Block, BlockNode, Fact, Section, SpecDoc, StatusEl, Unit};
use vibe_workspace::SelectedWorkspace;

// The slot (including its ordinal), not just an ID lookup, identifies a fact. The
// same traversal covers anonymous marked cells and fence bindings as well.
fn visit(block: &mut Block, mut f: impl FnMut(&mut Unit)) {
    match block {
        Block::Paragraph(u)
        | Block::Quote(u)
        | Block::Note { body: u, .. }
        | Block::Figure { caption: u, .. } => f(u),
        Block::List { items, .. } => items.iter_mut().for_each(f),
        Block::Table { rows } => rows.iter_mut().flatten().for_each(f),
        _ => (),
    }
}
fn metadata(old: Option<&StatusEl>, new: Option<&StatusEl>) -> Result<()> {
    if let Some(a) = old {
        let b = new.ok_or(InvalidState)?;
        if a.audience != b.audience
            || a.action != b.action
            || a.actionstage != b.actionstage
            || a.r#ref != b.r#ref
            || a.comment != b.comment
        {
            return Err(InvalidState);
        }
    }
    Ok(())
}
fn fact(id: &str, old: &Fact, new: &Fact) -> Result<()> {
    metadata(old.status.as_ref(), new.status.as_ref())?;
    let retired = new.status.as_ref().is_some_and(|s| s.state == State::Void);
    if retired && new.requirements.is_some()
        || !retired && old.requirements.is_some() && old.requirements != new.requirements
    {
        return Err(InvalidState);
    }
    if old.requirements.is_none()
        && let Some(req) = &new.requirements
    {
        let s = new.status.as_ref().ok_or(InvalidState)?;
        if old.status.as_ref().is_some_and(|a| a != s)
            || ArtifactRequirements::parse_csv(&req.to_csv()).as_ref() != Ok(req)
        {
            return Err(InvalidState);
        }
        let marker = Marker {
            stage: s.stage,
            state: s.state,
            action: s.action,
            actionstage: s.actionstage,
            audience: s.audience.clone(),
            comment: s.comment.clone(),
            r#ref: s.r#ref.clone(),
            form: MarkerForm::Point,
            granularity: Granularity::Paragraph,
            line: 0,
        };
        if resolve_terminal(id, &marker, Some(req), &NoEvidence).outcome
            == TerminalOutcome::Unclassified
        {
            return Err(InvalidState);
        }
    }
    Ok(())
}
fn protect(
    before: &SpecDoc,
    after: &SpecDoc,
    targets: &BTreeMap<&str, OperationClass>,
) -> Result<()> {
    let mut ids = BTreeSet::new();
    fn walk(
        old: &[Section],
        new: &[Section],
        targets: &BTreeMap<&str, OperationClass>,
        ids: &mut BTreeSet<String>,
    ) -> Result<()> {
        if old.len() != new.len() {
            return Err(InvalidState);
        }
        for (a, b) in old.iter().zip(new) {
            let op = a.id.as_deref().and_then(|id| targets.get(id));
            if a.id != b.id || a.id.as_ref().is_some_and(|id| !ids.insert(id.clone())) {
                return Err(InvalidState);
            }
            metadata(a.status.as_ref(), b.status.as_ref())?;
            let mut restored = b.clone();
            restored.sections.clone_from(&a.sections);
            let inline = blocks(&a.blocks, &mut restored.blocks, op.copied(), ids)?;
            if !inline && op.is_some() {
                restored.title.clone_from(&a.title);
                restored.status.clone_from(&a.status);
            }
            if &restored != a {
                return Err(InvalidState);
            }
            walk(&a.sections, &b.sections, targets, ids)?;
        }
        Ok(())
    }
    fn blocks(
        old: &[BlockNode],
        new: &mut [BlockNode],
        op: Option<OperationClass>,
        ids: &mut BTreeSet<String>,
    ) -> Result<bool> {
        if old.len() != new.len() {
            return Err(InvalidState);
        }
        let mut facts = 0;
        let mut prose = false;
        for (a, b) in old.iter().zip(new) {
            let mut originals = Vec::new();
            visit(&mut a.block.clone(), |u| originals.push(u.clone()));
            let mut originals = originals.into_iter();
            let mut valid = true;
            visit(&mut b.block, |u| {
                let Some(v) = originals.next() else {
                    valid = false;
                    return;
                };
                if let Some(id) = v.fact.as_ref().and_then(|f| f.id.as_ref())
                    && !ids.insert(id.clone())
                {
                    valid = false;
                }
                if *u != v {
                    match (&v.fact, &u.fact) {
                        (Some(a), Some(b))
                            if a.id.is_some()
                                && a.id == b.id
                                && op == Some(OperationClass::Replace) =>
                        {
                            facts += 1;
                            valid &= fact(a.id.as_deref().unwrap_or_default(), a, b).is_ok();
                        }
                        (None, None) if op.is_some() => prose = true,
                        _ => valid = false,
                    }
                    *u = v;
                }
            });
            if !valid || originals.next().is_some() || a != b {
                return Err(InvalidState);
            }
        }
        if facts > 1 || facts == 1 && prose {
            return Err(InvalidState);
        }
        Ok(facts == 1)
    }
    if before.title != after.title || before.status != after.status {
        return Err(InvalidState);
    }
    blocks(
        &before.preamble,
        &mut after.preamble.clone(),
        None,
        &mut ids,
    )?;
    walk(&before.sections, &after.sections, targets, &mut ids)?;
    if !targets.keys().all(|id| ids.contains(*id)) {
        return Err(InvalidState);
    }
    Ok(())
}

pub(crate) struct Preview {
    pub rows: Vec<FileEffect>,
    hunks: Vec<Vec<u8>>,
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
pub(crate) fn preview(
    selected: &SelectedWorkspace,
    model: &ChangeModel,
    base: &str,
    report: &ChangeReviewReport,
) -> Result<Preview> {
    if report.target_oid.as_deref() != Some(base)
        || report.writable_preview != WritablePreview::CheckedOk
        || !report.open_questions.is_empty()
    {
        return Err(StaleApproval);
    }
    let root = &selected.workspace.root;
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let tree = GitTree::freeze(root, base).map_err(|_| PrerequisiteMissing)?;
    let docs = baseline(
        &tree,
        utf8(&prefix)?.trim_end_matches(['\n', '\r', '/']),
        selected.selected.as_str(),
        model,
    )
    .map_err(|_| PrerequisiteMissing)?
    .docs;
    // Only the native section namespace supports operation targets. Do not equate
    // a fact (including a preamble fact) with a missing or already retired section.
    if model
        .operations
        .iter()
        .any(|op| docs.live_unit(&op.target).is_none())
    {
        return Err(InvalidState);
    }
    // Native authoring emits canonical payloads. In particular, do not accept a
    // hand-edited requires list that parsing would silently sort before review.
    for unit in &model.payload {
        let doc = vibe_specdoc::from_xml(utf8(&unit.bytes)?).map_err(|_| InvalidState)?;
        if vibe_specdoc::to_xml(&doc).as_bytes() != unit.bytes {
            return Err(InvalidState);
        }
    }
    // A remove tombstones section descendants but clears their blocks. The native
    // operation has no independent fact-retirement approval: never approve that loss.
    for op in model
        .operations
        .iter()
        .filter(|op| op.class == OperationClass::Remove)
    {
        let parent = docs.live_unit(&op.target).ok_or(InvalidState)?;
        let (document, _) = op.target.split_once('#').ok_or(InvalidState)?;
        let mut pending = vec![parent];
        while let Some(section) = pending.pop() {
            if section
                .status
                .as_ref()
                .is_some_and(|s| s.state == State::Void)
            {
                continue;
            }
            if let Some(id) = &section.id
                && !model.operations.iter().any(|r| {
                    r.class == OperationClass::Remove && r.target == format!("{document}#{id}")
                })
            {
                return Err(InvalidState);
            }
            for block in &section.blocks {
                let mut published = false;
                visit(&mut block.block.clone(), |u| published |= u.fact.is_some());
                if published {
                    return Err(InvalidState);
                }
            }
            pending.extend(&section.sections);
        }
    }
    let fold = plan_fold(model, &docs, false);
    if fold.writable_preview != WritablePreview::CheckedOk
        || fold
            .plan
            .operations
            .iter()
            .any(|op| op.outcome != OperationOutcome::Apply)
        || fold.documents.is_empty()
    {
        return Err(PrerequisiteMissing);
    }
    let mut rows = Vec::new();
    for (key, after) in fold.documents {
        let source = docs.get(&key).ok_or(InvalidState)?;
        let prefix = format!("spec://{}/{key}#", model.manifest.coordinate());
        let targets = model
            .operations
            .iter()
            .filter_map(|op| op.target.strip_prefix(&prefix).map(|id| (id, op.class)))
            .collect();
        protect(&source.doc, &after, &targets)?;
        let bytes = match source.form {
            DocumentForm::Xml => vibe_specdoc::to_xml(&after),
            DocumentForm::Markdown => vibe_specdoc::to_markdown(&after),
        }
        .into_bytes();
        let before = sha256(&source.bytes);
        let after = sha256(&bytes);
        if before == after {
            return Err(InvalidState);
        }
        let hunk = serde_json::to_vec(&json!({"before":before,"replacement":bytes}))
            .map_err(|_| InvalidState)?;
        rows.push((
            FileEffect {
                path: source.path.clone(),
                before: Some(before),
                after: Some(after),
            },
            hunk,
        ));
    }
    rows.sort_unstable_by(|a, b| a.0.path.cmp(&b.0.path));
    let (rows, hunks) = rows.into_iter().unzip();
    Ok(Preview { rows, hunks })
}

// Recipe observes the actual gate from private full-file hunks. Never stage in the consumer.
pub(crate) struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Preview {
    pub(crate) fn stage(&self) -> Result<(Stage, Project, Vec<StagedFile>)> {
        let mut random = [0; 16];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut random)
            .map_err(|_| UnsafePath)?;
        let path = std::env::temp_dir().join(format!("vibe-fold-{}", sha256(&random)));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).map_err(|_| UnsafePath)?;
        let tmp = Stage(path);
        let project = Project::open(&tmp.0).map_err(|_| UnsafePath)?;
        let mut files = vec![];
        for (i, (row, hunk)) in self.rows.iter().zip(&self.hunks).enumerate() {
            let patch = i.to_string();
            project.write_atomic(&patch, hunk).map_err(|_| UnsafePath)?;
            files.push(StagedFile {
                path: row.path.clone(),
                patch,
            });
        }
        Ok((tmp, project, files))
    }
}
fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()
        .map_err(|_| UnsafePath)?;
    if !out.status.success() {
        return Err(UnsafePath);
    }
    Ok(out.stdout)
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
pub(crate) fn compare(
    p: &Project,
    base: &str,
    expected: &[FileEffect],
    store: Option<&str>,
    session: &str,
) -> std::result::Result<(), WorkflowRefusal> {
    let root = p.root_path();
    let mut names = BTreeSet::new();
    let mut indexed = BTreeSet::new();
    for (i, args) in [
        vec![
            "diff",
            "--relative",
            "--no-renames",
            "--name-only",
            "-z",
            base,
            "--",
            ".",
        ],
        vec![
            "diff",
            "--cached",
            "--relative",
            "--no-renames",
            "--name-only",
            "-z",
            base,
            "--",
            ".",
        ],
        vec![
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            ".",
        ],
    ]
    .iter()
    .enumerate()
    {
        for name in utf8(&git(root, args)?)?.split_terminator('\0') {
            crate::decision::valid_path(name)?;
            if store.is_some_and(|s| Path::new(name).starts_with(s))
                || [
                    format!(".vibe/workflow-local/{session}/locator.json"),
                    format!(".vibe/workflow-local/{session}/intent.json"),
                    format!(".vibe/workflow-{session}.lock"),
                ]
                .iter()
                .any(|n| n == name)
            {
                continue;
            }
            names.insert(name.to_owned());
            if i == 1 {
                indexed.insert(name.to_owned());
            }
        }
    }
    let tree = GitTree::freeze(root, base).map_err(|_| UnsafePath)?;
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let prefix = utf8(&prefix)?.trim_end_matches(['\r', '\n']);
    names.extend(expected.iter().map(|f| f.path.clone()));
    let mut bad = vec![];
    for name in names {
        let want = expected.iter().find(|f| f.path == name);
        let Some(want) = want else {
            bad.push(name);
            continue;
        };
        let repo_path = format!("{prefix}{name}");
        let before = tree
            .bytes(&repo_path)
            .map_err(|_| UnsafePath)?
            .as_deref()
            .map(sha256);
        let work = p.read_source_bytes(&name);
        let staged_ok = !indexed.contains(&name)
            || git(root, &["show", &format!(":{repo_path}")])
                .ok()
                .as_deref()
                .map(sha256)
                == want.after;
        if !staged_ok
            || before != want.before
            || !work.is_ok_and(|b| b.as_deref().map(sha256) == want.after)
        {
            bad.push(name)
        }
    }
    if !bad.is_empty() {
        return Err(WorkflowRefusal::outside_write_area(bad)?);
    }
    Ok(())
}
