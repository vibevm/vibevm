//! The status of one change's standard process (PROP-084): existence of files only; nothing is written, run or lowered.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES");
use std::{
    borrow::Cow,
    collections::BTreeSet,
    fmt::{Display, Write},
    fs,
    path::{Component, Path, PathBuf},
};
use vibe_core::manifest::{
    Manifest,
    change::{CHANGE_MANIFEST, CLOSURE_FILE, ChangeContext, ChangeId, ChangeManifest},
    dialect_rows,
};
use vibe_dialect::{FilePattern, Process};
use vibe_safefs::{ChildKind, Pinned, Project};

#[allow(dead_code, reason = "staged collector until GATES-4")]
mod gate_files;
#[allow(dead_code, reason = "staged collector until GATES-4")]
mod native_gates;
mod selection;
use selection::{resolve, select};

/// The `protocol` member of the status document.
pub const PROCESS_STATUS_PROTOCOL: &str = "vibe-process-status/1";

/// The state of one artifact (PROP-084 ##ARTIFACT-STATES).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactState {
    Done,
    Ready,
    Waiting,
}

/// One element of `artifacts` (PROP-084 ##STATUS-REPORT).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArtifactStatus {
    pub id: Cow<'static, str>,
    pub state: ArtifactState,
    pub skipped: bool,
    /// Matching files relative to the change directory, `/`-separated, sorted by bytes.
    pub files: Vec<String>,
    /// The ids of `needs` that are not done, in definition order; empty unless `waiting`.
    pub missing: Vec<Cow<'static, str>>,
}

/// The `vibe-process-status/1` document (PROP-084 ##STATUS-REPORT); a
/// Rust-owned serde document, not a registered format.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ProcessStatus {
    pub protocol: &'static str,
    pub change: String,
    pub directory: String,
    pub dialect: String,
    pub edition: Option<String>,
    pub mount: Option<String>,
    pub process: Cow<'static, str>,
    pub artifacts: Vec<ArtifactStatus>,
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION"
)]
#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error(
        "no change `{id}` in this project (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION ; fix: name an open change of this project)"
    )]
    NoChange { id: String },
    #[error(
        "change `{id}` is ambiguous: {candidates}; write `native:{id}` or `<mount>:{id}` (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION ; fix: qualify the change id)"
    )]
    Ambiguous { id: String, candidates: String },
    #[error(
        "{code}: change {change}, process {name}, matching flows {matches:?} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION ; fix: select a unique process for this change)",
        code = vibe_dialect::diagnostic::PROCESS_UNKNOWN
    )]
    Unknown {
        change: String,
        name: String,
        matches: Vec<String>,
    },
    #[error(
        "unsupported-construct: change `{change}` uses the OpenSpec schema `{schema}`; only `spec-driven` has a standard process (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#OPENSPEC-SCHEMA-SELECTION ; fix: give the change the schema spec-driven)"
    )]
    UnsupportedSchema { change: String, schema: String },
    #[error(
        "the project cannot be read: {reason} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND ; fix: pass --path to a project with a readable vibe.toml)"
    )]
    Project { reason: String },
    #[error(transparent)]
    Definition(#[from] vibe_dialect::process::authored::ProcessFileError),
    #[error(transparent)]
    Delta(#[from] vibe_core::manifest::change::DeltaError),
    #[error(transparent)]
    Document(#[from] crate::change::ModelError),
    #[error(transparent)]
    Change(#[from] vibe_core::manifest::change::ChangeError),
}

impl ArtifactState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Ready => "ready",
            Self::Waiting => "waiting",
        }
    }
}

fn project_error(error: impl Display) -> ProcessError {
    ProcessError::Project {
        reason: error.to_string(),
    }
}

/// Check each directory component, not just the leaf: a symlink in the middle
/// must not let a change borrow another directory's artifacts.
fn directory(root: &Path, relative: &Path) -> bool {
    let mut at = root.to_path_buf();
    for component in relative.components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(name) => at.push(name),
            _ => return false,
        }
        if !fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir()) {
            return false;
        }
    }
    true
}

fn regular(root: &Path, relative: &Path) -> bool {
    relative
        .parent()
        .is_some_and(|parent| directory(root, parent))
        && fs::symlink_metadata(root.join(relative)).is_ok_and(|m| m.is_file())
}

enum Source<'a> {
    Native(ChangeContext),
    Edition {
        dialect: &'a str,
        edition: &'a str,
        mount: &'a str,
        source_dir: &'a str,
        process: Process,
    },
}
struct Candidate<'a> {
    path: PathBuf,
    source: Source<'a>,
}
impl Candidate<'_> {
    fn qualifier(&self) -> &str {
        match &self.source {
            Source::Native(_) => "native",
            Source::Edition { mount, .. } => mount,
        }
    }
}

fn candidates<'a>(
    root: &Path,
    manifest: &'a Manifest,
    node: &str,
    qualifier: Option<&str>,
    name: &str,
) -> Vec<Candidate<'a>> {
    let mut found = Vec::new();
    if matches!(name, "" | "." | "..")
        || name.contains(['/', '\\'])
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
    {
        return found;
    }
    if qualifier.is_none_or(|q| q == "native")
        && let Ok(id) = ChangeId::parse(name)
        && let Ok(context) = ChangeContext::for_node(manifest, node, None)
    {
        let path = context.directory(&id);
        if regular(root, &path.join(CHANGE_MANIFEST))
            && fs::symlink_metadata(root.join(&path).join(CLOSURE_FILE))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            found.push(Candidate {
                path,
                source: Source::Native(context),
            });
        }
    }
    if qualifier == Some("native") {
        return found;
    }
    for (row, source) in dialect_rows(manifest) {
        if qualifier.is_some_and(|q| q != source.mount) {
            continue;
        }
        let Some(process) = vibe_dialect::edition_process(&source.dialect, &source.edition) else {
            continue;
        };
        let area = match source.dialect.as_str() {
            "openspec" if name != "archive" => "changes",
            "speckit" => "specs",
            _ => continue,
        };
        let dir = row.selector().path();
        let path = if dir == "." {
            PathBuf::from(area)
        } else {
            Path::new(dir).join(area)
        }
        .join(name);
        if directory(root, &path) {
            found.push(Candidate {
                path,
                source: Source::Edition {
                    dialect: &source.dialect,
                    edition: &source.edition,
                    mount: &source.mount,
                    source_dir: dir,
                    process,
                },
            });
        }
    }
    found
}

fn schema(text: &str) -> Option<&str> {
    let name = text
        .lines()
        .find_map(|line| line.strip_prefix("schema:"))?
        .trim_matches(' ');
    for quote in ['\'', '"'] {
        if let Some(inner) = name.strip_prefix(quote).and_then(|s| s.strip_suffix(quote)) {
            return Some(inner);
        }
    }
    Some(name)
}

fn optional_text(path: &Path) -> Option<String> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn openspec_skip(change: &str, dir: &Path, source: &Path) -> Result<bool, ProcessError> {
    let metadata = optional_text(&dir.join(".openspec.yaml")).unwrap_or_default();
    let name = schema(&metadata).map(str::to_owned).or_else(|| {
        optional_text(&source.join("config.yaml")).and_then(|text| schema(&text).map(str::to_owned))
    });
    if let Some(schema) = name
        && schema != "spec-driven"
    {
        return Err(ProcessError::UnsupportedSchema {
            change: change.into(),
            schema,
        });
    }
    Ok(metadata
        .lines()
        .any(|line| line.trim_end_matches(' ') == "skip_specs: true"))
}

/// Observe a single open change in the selected project node. No artifact body is read.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION"
)]
pub fn process_status(project: &Path, change: &str) -> Result<ProcessStatus, ProcessError> {
    let selected = vibe_workspace::Workspace::discover_selected(project).map_err(project_error)?;
    let root = selected.selected_root;
    let text = fs::read_to_string(root.join("vibe.toml")).map_err(project_error)?;
    let manifest = Manifest::parse_str(&text).map_err(project_error)?;
    let (qualifier, name) = change
        .split_once(':')
        .map_or((None, change), |(q, name)| (Some(q), name));
    let mut found = candidates(
        &root,
        &manifest,
        selected.selected.as_str(),
        qualifier,
        name,
    );
    if found.len() > 1 {
        return Err(ProcessError::Ambiguous {
            id: name.into(),
            candidates: found
                .iter()
                .map(Candidate::qualifier)
                .collect::<Vec<_>>()
                .join(", "),
        });
    }
    let candidate = found
        .pop()
        .ok_or_else(|| ProcessError::NoChange { id: change.into() })?;
    let project = Project::open(&root).map_err(project_error)?;
    let mut change_dir = project.root_dir().map_err(project_error)?;
    for component in candidate.path.iter() {
        let name = component
            .to_str()
            .ok_or_else(|| project_error("non-UTF8 change directory"))?;
        change_dir = change_dir.open_child(name).map_err(project_error)?;
    }
    let dir = root.join(&candidate.path);
    let (dialect, edition, mount, process, skip_specs, native_change) = match candidate.source {
        Source::Native(context) => {
            let text = fs::read_to_string(dir.join(CHANGE_MANIFEST)).map_err(project_error)?;
            let change = ChangeManifest::parse_str(&text, &context, &candidate.path)?;
            (
                "native",
                None,
                None,
                vibe_dialect::native_process(change.documents()),
                false,
                Some(change),
            )
        }
        Source::Edition {
            dialect,
            edition,
            mount,
            source_dir,
            process,
        } => {
            let skip = dialect == "openspec" && openspec_skip(name, &dir, &root.join(source_dir))?;
            (
                dialect,
                Some(edition.to_owned()),
                Some(mount.to_owned()),
                process,
                skip,
                None,
            )
        }
    };
    let project_process = manifest.project.as_ref().and_then(|p| p.process.as_deref());
    let selection = select(native_change.as_ref(), project_process, &process.name)?;
    let (process, builtin) = resolve(
        selection,
        process,
        name,
        native_change.as_ref().map(ChangeManifest::documents),
        &root,
        &selected.workspace.root,
    )?;
    Ok(ProcessStatus {
        protocol: PROCESS_STATUS_PROTOCOL,
        change: name.to_owned(),
        directory: vibe_core::machine_json_path(&candidate.path),
        dialect: dialect.to_owned(),
        edition,
        mount,
        process: process.name.clone(),
        artifacts: artifacts(&project, &change_dir, &process, builtin && skip_specs)?,
    })
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS"
)]
fn matching_files(
    project: &Project,
    dir: &Pinned,
    patterns: &[FilePattern],
) -> Result<Vec<String>, ProcessError> {
    FileScan::new(project, false).matches(dir, patterns)
}

/// State reports ask for names only. Gate evidence must also admit selected entries.
struct FileScan<'a> {
    project: &'a Project,
    strict: bool,
    classify: fn(&Pinned, &str) -> Result<Option<ChildKind>, ProcessError>,
}

impl<'a> FileScan<'a> {
    fn new(project: &'a Project, strict: bool) -> Self {
        Self {
            project,
            strict,
            classify: |dir, name| dir.child_kind(name).map_err(project_error),
        }
    }

    fn open_dir(&self, parent: &Pinned, name: &str) -> Result<Option<Pinned>, ProcessError> {
        let next = parent.open_child_checked(name).map_err(project_error)?;
        if self.strict && next.is_none() {
            return Err(project_error(format!(
                "directory {} disappeared",
                parent.join(name).display()
            )));
        }
        Ok(next)
    }

    fn admit_file(
        &self,
        parent: &Pinned,
        name: &str,
        path: &str,
        kind: Option<ChildKind>,
        files: &mut BTreeSet<String>,
    ) -> Result<(), ProcessError> {
        match kind {
            Some(ChildKind::Regular) => {
                if self.strict {
                    self.project
                        .probe_readable_source_in(parent, name)
                        .map_err(|e| project_error(format!("admitting {path}: {e:#}")))?;
                }
                files.insert(path.to_owned());
            }
            Some(ChildKind::Link | ChildKind::Special) if self.strict => {
                return Err(project_error(format!("unsafe gate file {path}")));
            }
            _ => {}
        }
        Ok(())
    }

    fn matches(&self, dir: &Pinned, patterns: &[FilePattern]) -> Result<Vec<String>, ProcessError> {
        let mut files = BTreeSet::new();
        'pattern: for pattern in patterns {
            let path = match pattern {
                FilePattern::Literal(path) => path,
                FilePattern::Tree { directory, .. } => directory,
            };
            let mut parts = path.split('/').peekable();
            if parts.clone().any(|name| name.starts_with('.')) {
                continue;
            }
            let mut parent = dir;
            let mut child;
            while let Some(part) = parts.next() {
                let kind = (self.classify)(parent, part)?;
                if parts.peek().is_none() && matches!(pattern, FilePattern::Literal(_)) {
                    self.admit_file(parent, part, path, kind, &mut files)?;
                    break;
                }
                if kind != Some(ChildKind::Directory) {
                    if self.strict && kind.is_some() {
                        return Err(project_error(format!(
                            "expected gate directory at {}",
                            parent.join(part).display()
                        )));
                    }
                    continue 'pattern;
                }
                let Some(next) = self.open_dir(parent, part)? else {
                    continue 'pattern;
                };
                if parts.peek().is_none() {
                    self.collect_tree(next, path, pattern, &mut files)?;
                    break;
                }
                child = next;
                parent = &child;
            }
        }
        Ok(files.into_iter().collect())
    }

    fn collect_tree(
        &self,
        base: Pinned,
        prefix: &str,
        pattern: &FilePattern,
        files: &mut BTreeSet<String>,
    ) -> Result<(), ProcessError> {
        let mut pending = vec![(base, prefix.to_owned())];
        while let Some((dir, prefix)) = pending.pop() {
            for name in self.project.child_names(&dir).map_err(project_error)? {
                if name.starts_with('.') {
                    continue;
                }
                let path = format!("{prefix}/{name}");
                match (self.classify)(&dir, &name)? {
                    None if self.strict => {
                        return Err(project_error(format!(
                            "entry {path} disappeared during enumeration"
                        )));
                    }
                    Some(ChildKind::Directory) => {
                        if let Some(next) = self.open_dir(&dir, &name)? {
                            pending.push((next, path));
                        }
                    }
                    kind if pattern.matches(&path) => {
                        self.admit_file(&dir, &name, &path, kind, files)?
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-STATES"
)]
fn artifacts(
    project: &Project,
    dir: &Pinned,
    process: &Process,
    skip_specs: bool,
) -> Result<Vec<ArtifactStatus>, ProcessError> {
    let mut statuses = Vec::with_capacity(process.artifacts.len());
    let mut absent = Vec::new();
    for artifact in &process.artifacts {
        let skipped = skip_specs && artifact.id == "specs";
        let files = if skipped {
            vec![]
        } else {
            matching_files(project, dir, &artifact.patterns)?
        };
        let state = if skipped || !files.is_empty() {
            ArtifactState::Done
        } else {
            absent.push(&artifact.id);
            ArtifactState::Ready
        };
        statuses.push(ArtifactStatus {
            id: artifact.id.clone(),
            state,
            files,
            missing: vec![],
            skipped,
        });
    }
    for (row, artifact) in statuses.iter_mut().zip(&process.artifacts) {
        if row.state != ArtifactState::Done {
            row.missing = absent
                .iter()
                .copied()
                .filter(|id| artifact.needs.contains(id))
                .cloned()
                .collect();
            if !row.missing.is_empty() {
                row.state = ArtifactState::Waiting;
            }
        }
    }
    Ok(statuses)
}

/// Render the process summary and artifact states in definition order.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-TEXT-FORM")]
pub fn render_text(status: &ProcessStatus) -> String {
    let mut text = format!(
        "process-status: change={} process={} dialect={} artifacts={}\n",
        status.change,
        status.process,
        status.dialect,
        status.artifacts.len()
    );
    for a in &status.artifacts {
        let _ = write!(
            text,
            "{} state={} files={}",
            a.id,
            a.state.as_str(),
            a.files.len()
        );
        if a.skipped {
            text.push_str(" skipped=true");
        }
        if a.state == ArtifactState::Waiting {
            let _ = write!(text, " needs={}", a.missing.join(","));
        }
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests;
