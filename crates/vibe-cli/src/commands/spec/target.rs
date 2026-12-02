specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND");

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::layout;
use vibe_core::manifest::{
    SelectedSource, SourceInterpretation, SourceSelector, change::ChangeContext, declarant_path,
    in_mount_directory, select_source_rows,
};
use vibe_dialect::{
    Diagnostic, Severity,
    diagnostic::{TARGET_EXISTS, UNSUPPORTED_CONSTRUCT},
};
use vibe_requirements::change::DocumentForm;
use vibe_safefs::{Pinned, Project};
use vibe_spec::{
    canonical_doc_path,
    source_policy::{PackagePolicyCheckpoint, PackageSourceMode, observe_package_policy_in},
};

#[derive(Debug)]
pub(super) struct SpecTarget {
    pub project: Project,
    pub selected_root: PathBuf,
    pub root: Pinned,
    pub components: Vec<String>,
    pub source: String,
    pub relative: String,
    pub coordinate: String,
    pub address: String,
    pub form: DocumentForm,
    ancestors: Vec<Pinned>,
}

impl SpecTarget {
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
    pub(super) fn recheck_root(&self) -> anyhow::Result<()> {
        check_chain(self.project.root_path(), &self.ancestors)
    }
}

fn refusal(code: &'static str, reason: impl std::fmt::Display) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code,
        message: reason.to_string(),
        file: None,
        start_line: None,
        end_line: None,
        address: None,
        fix: Some("use an unoccupied editable native spec path".into()),
    }
}
fn invalid(reason: impl std::fmt::Display) -> Diagnostic {
    refusal(UNSUPPORTED_CONSTRUCT, reason)
}
fn occupied(path: &str) -> Diagnostic {
    refusal(TARGET_EXISTS, format!("target already exists: {path}"))
}

// Keep the original ancestors alive through discovery. Comparing the leaf alone
// would miss an ancestor replacement that moved the old leaf into the new tree.
fn ancestry(path: &Path) -> anyhow::Result<Vec<Pinned>> {
    let mut names: Vec<_> = path.ancestors().collect();
    let anchor = names
        .pop()
        .ok_or_else(|| anyhow::anyhow!("missing filesystem anchor"))?;
    let mut dir = Project::open(anchor)?.root_dir()?;
    let mut chain = Vec::new();
    for child in names.into_iter().rev() {
        let name = child
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow::anyhow!("invalid project path component"))?;
        let next = dir.open_child(name)?;
        chain.push(dir);
        dir = next;
    }
    chain.push(dir);
    Ok(chain)
}
fn check_chain(path: &Path, held: &[Pinned]) -> anyhow::Result<()> {
    let named = ancestry(path)?;
    anyhow::ensure!(named.len() == held.len(), "project ancestry changed");
    for (a, b) in named.iter().zip(held) {
        anyhow::ensure!(a.identity()? == b.identity()?, "project ancestry changed");
    }
    Ok(())
}

fn native(
    policy: &PackagePolicyCheckpoint,
    coordinate: &str,
    path: &str,
) -> Result<bool, Diagnostic> {
    let rows = policy.source_rows().unwrap_or_default();
    let p = Path::new(path);
    if (layout::is_reserved_boot_source(p) && !layout::is_reserved_boot_authored_input(p))
        || in_mount_directory(rows, path)
        || rows
            .iter()
            .any(|r| r.dialect().is_some() && p.starts_with(r.selector().path()))
    {
        return Ok(false);
    }
    match policy.mode() {
        PackageSourceMode::Legacy => Ok(path.ends_with(".md") || path.ends_with(".xml")),
        PackageSourceMode::Explicit => match select_source_rows(coordinate, rows, path)
            .map_err(|e| invalid(format!("invalid source selection: {e:?}")))?
        {
            SelectedSource::Descriptor { descriptor, .. } => Ok(descriptor.dialect().is_none()
                && descriptor.interpretation() == SourceInterpretation::VibeSpec),
            SelectedSource::Unclassified { .. } => Ok(false),
            SelectedSource::NeedsInput { .. } => {
                Err(invalid(format!("ambiguous source policy for {path}")))
            }
        },
        _ => Ok(false),
    }
}

fn directory(project: &Project, path: &str) -> anyhow::Result<Option<Pinned>> {
    let components: Vec<_> = path.split('/').filter(|s| !s.is_empty()).collect();
    project.dir_if_present(&components)
}
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY")]
fn check_address(
    project: &Project,
    policy: &PackagePolicyCheckpoint,
    coordinate: &str,
    source: &str,
    doc: &str,
) -> Result<(), Diagnostic> {
    let rows = policy.source_rows().unwrap_or_default();
    let mut candidates = BTreeSet::new();
    for row in rows {
        if let SourceSelector::File(path) = row.selector()
            && canonical_doc_path(path) == doc
        {
            candidates.insert(path.clone());
        }
    }
    let (parent, _) = split(doc);
    for base in [
        PathBuf::new(),
        layout::current_specs_root(),
        PathBuf::from(layout::LEGACY_SPECS_DIR),
    ] {
        let parent = if parent.is_empty() {
            base
        } else {
            base.join(parent)
        };
        if policy.mode() == PackageSourceMode::Explicit && !rows.iter().any(|r| {
            matches!(r.selector(), SourceSelector::Directory(scope) if parent.starts_with(scope))
                && r.interpretation() == SourceInterpretation::VibeSpec
        }) {
            continue;
        }
        let parent = vibe_core::machine_json_path(&parent);
        let Some(dir) = directory(project, &parent).map_err(invalid)? else {
            continue;
        };
        for name in project.child_names(&dir).map_err(invalid)? {
            if vibe_safefs::ensure_safe_component(&name).is_err() {
                continue;
            }
            let path = if parent.is_empty() {
                name
            } else {
                format!("{parent}/{name}")
            };
            if canonical_doc_path(&path) == doc {
                candidates.insert(path);
            }
        }
    }
    for path in candidates {
        if !native(policy, coordinate, &path)? {
            continue;
        }
        let (parent, name) = split(&path);
        if let Some(dir) = directory(project, parent).map_err(invalid)? {
            if project
                .source_file_present_in(&dir, name)
                .map_err(invalid)?
            {
                return Err(occupied(&path));
            }
            // Directories listed alongside documents do not own an address.
            if dir.open_child_checked(name).map_err(invalid)?.is_some()
                && !rows
                    .iter()
                    .any(|r| matches!(r.selector(), SourceSelector::File(p) if p==&path))
            {
                continue;
            }
        }
        if path != source {
            return Err(invalid(format!(
                "candidate is absent or not a file: {path}"
            )));
        }
    }
    Ok(())
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
pub(super) fn admit(
    project: &Path,
    relative: &str,
    create: bool,
) -> Result<SpecTarget, Diagnostic> {
    for part in relative.split('/') {
        vibe_safefs::ensure_safe_component(part).map_err(invalid)?;
    }
    if relative.contains('#') {
        return Err(invalid("spec path contains a fragment"));
    }
    declarant_path(Path::new(relative)).map_err(|e| invalid(e.reason()))?;
    let form = match Path::new(relative).extension().and_then(|e| e.to_str()) {
        Some("md") => DocumentForm::Markdown,
        Some("xml") => DocumentForm::Xml,
        _ => return Err(invalid("spec path requires .md or .xml")),
    };
    let original = std::env::current_dir().map_err(invalid)?.join(project);
    let project = Project::open(&original).map_err(invalid)?;
    let chain = ancestry(&original).map_err(invalid)?;
    let root = project.root_dir().map_err(invalid)?;
    let id = root.identity().map_err(invalid)?;
    if chain
        .last()
        .ok_or_else(|| invalid("missing project root"))?
        .identity()
        .map_err(invalid)?
        != id
    {
        return Err(invalid("project root changed"));
    }
    let selected_root = vibe_workspace::Workspace::discover_selected(&original)
        .map_err(invalid)?
        .selected_root;
    if Project::open(&selected_root)
        .and_then(|p| p.root_identity())
        .map_err(invalid)?
        != id
    {
        return Err(invalid(
            "discovered project differs from requested directory",
        ));
    }
    check_chain(&original, &chain).map_err(invalid)?;
    if selected_root
        .ancestors()
        .any(|p| p.ends_with(layout::VIBEDEPS_DIR))
        || project
            .source_file_present_in(&root, layout::SLOT_RECORD_FILENAME)
            .map_err(invalid)?
        || root
            .open_child_checked(layout::SLOT_RECORD_FILENAME)
            .map_err(invalid)?
            .is_some()
    {
        return Err(invalid("dependency slots are not editable"));
    }
    // Observe the policy through the held root, not the alias-admitting ambient entry point.
    let policy = observe_package_policy_in(&project, &root).map_err(invalid)?;
    let manifest = policy
        .manifest()
        .ok_or_else(|| invalid("missing project manifest"))?;
    let context = ChangeContext::for_node(manifest, ".", None).map_err(invalid)?;
    let coordinate = manifest
        .consumer_node()
        .ok_or_else(|| invalid("missing project coordinate"))?
        .coordinate();
    let source = vibe_core::machine_json_path(&context.spec_root().join(relative));
    let protected = vibe_safefs::path_identity_key(relative);
    if protected.starts_with("changes/")
        || protected.starts_with("derived/")
        || protected
            .split('/')
            .any(|p| matches!(p, ".git" | "vibedeps"))
        || !native(&policy, &coordinate, &source)?
    {
        return Err(invalid(format!("not an editable native spec: {relative}")));
    }
    let (parent, name) = split(&source);
    let present = if let Some(dir) = directory(&project, parent).map_err(invalid)? {
        if project
            .source_file_present_in(&dir, name)
            .map_err(invalid)?
        {
            true
        } else if dir.open_child_checked(name).map_err(invalid)?.is_some() {
            return Err(if create {
                occupied(&source)
            } else {
                invalid("target is a directory")
            });
        } else {
            false
        }
    } else {
        false
    };
    if create && present {
        return Err(occupied(&source));
    }
    if !create && !present {
        return Err(invalid(format!("source is absent: {relative}")));
    }
    let doc = canonical_doc_path(&source);
    if create {
        check_address(&project, &policy, &coordinate, &source, &doc)?;
    }
    policy.recheck_in(&project, &root).map_err(invalid)?;
    check_chain(&original, &chain).map_err(invalid)?;
    Ok(SpecTarget {
        project,
        selected_root,
        root,
        components: source.split('/').map(str::to_owned).collect(),
        source,
        relative: relative.into(),
        address: format!("spec://{coordinate}/{doc}"),
        coordinate,
        form,
        ancestors: chain,
    })
}
