//! A source-backed preview, not a fold or an execution receipt.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
#[path = "import_projection.rs"]
mod projection;
#[path = "promotion.rs"]
pub(crate) mod promotion;
use crate::{diagnose::join, error::WorkflowErrorCode as Error, state::sha256};
use progress_core::model::{ArtifactRequirements, Audience, Stage, State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specmark::spec;
use std::{cell::OnceCell, collections::BTreeMap, path::Path};
use vibe_dialect::{AreaPath, SourceFile, SourceTree, Space, UnitOrigin};
use vibe_safefs::{ChildKind, Pinned, Project};
use vibe_specdoc::{UnitKind, doc::Section};
type Result<T> = std::result::Result<T, Error>;
fn unsafe_path<E>(_: E) -> Error {
    Error::UnsafePath
}
fn invalid<E>(_: E) -> Error {
    Error::InvalidState
}

#[derive(Debug, Default, Serialize)]
pub struct ImportPreview {
    /// Relative recipe root to name in a promotion request.
    pub domain: String,
    pub candidates: Vec<Candidate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<Candidate>,
    pub setup_actions: Vec<String>,
    pub diagnostics: Vec<Value>,
    pub changes: Vec<Value>,
    pub document: Option<String>,
    pub subject_revision: Option<String>,
    pub preview_sha256: String,
}
pub type Candidate = Value;
// All observation records are closed; none of their fields grant selection authority.
macro_rules! record {
    ($name:ident [$($text:ident),*] $($key:ident: $ty:ty),*) => {
        #[derive(Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name { $($text:String,)* $($key:$ty),* }
    };
}
record!(Observations [document] schema:u32, mappings:Vec<Mapping>, witnesses:Vec<Witness>);
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    source_path: String,
    locator: String,
    #[serde(deserialize_with = "Option::deserialize")]
    source_id: Option<String>,
    origin_space: String,
    target: String,
    input: String,
    expected_output: String,
    requires: Option<String>,
    r#ref: Option<String>,
}
impl Mapping {
    fn identifies(&self, row: &Candidate) -> bool {
        row["source_path"] == self.source_path
            && row["locator"] == self.locator
            && row["source_id"].as_str() == self.source_id.as_deref()
            && row["origin_space"] == self.origin_space
    }
}
record!(Witness [target,input,subject_revision,stdout_path,stdout_sha256] exit_code:i32);
fn walk(g: (&Project, &Pinned), base: &str, area: &[AreaPath], t: &mut SourceTree) -> Result<()> {
    let (p, dir) = g;
    for name in p.child_names(dir).map_err(unsafe_path)? {
        let path = join(base, &name);
        if path == "observations/import.json" {
            continue;
        }
        match dir.child_kind(&name).map_err(unsafe_path)? {
            Some(ChildKind::Directory) if vibe_dialect::may_enter(area, &path) => {
                let sub = dir.open_child(&name).map_err(unsafe_path)?;
                walk((p, &sub), &path, area, t)?;
            }
            Some(ChildKind::Regular) if vibe_dialect::in_area(area, &path) => {
                let read = p.read_source_bytes_in(dir, &name).map_err(unsafe_path)?;
                let bytes = read.ok_or(Error::InvalidState)?;
                t.files.push(SourceFile { path, bytes });
            }
            _ => {}
        }
    }
    Ok(())
}
fn head(project: &Project) -> Result<Option<String>> {
    let dir = project.root_dir().map_err(unsafe_path)?;
    match dir.child_kind(".git").map_err(unsafe_path)? {
        None => return Ok(None),
        Some(ChildKind::Directory | ChildKind::Regular) => {}
        _ => return Err(Error::UnsafePath),
    }
    if let Some(oid) = commit(project) {
        return Ok(Some(oid));
    }
    let git = |args: &[&str]| {
        crate::portable::git(project.root_path())
            .arg("--git-dir=.git")
            .args(args)
            .output()
            .map_err(invalid)
    };
    let branch = git(&["symbolic-ref", "-q", "HEAD"])?;
    let name = std::str::from_utf8(&branch.stdout)
        .map_err(invalid)?
        .trim_end();
    if branch.status.success()
        && name.starts_with("refs/heads/")
        && git(&["show-ref", "--verify", "--quiet", name])?
            .status
            .code()
            == Some(1)
    {
        Ok(None)
    } else {
        Err(Error::InvalidState)
    }
}
fn commit(project: &Project) -> Option<String> {
    let root = project.root_path();
    let bound = || Project::open(root).ok()?.root_identity().ok();
    let identity = project.root_identity().ok()?;
    bound().filter(|v| *v == identity)?;
    let out = crate::portable::git(root)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["--git-dir=.git", "rev-parse", "--verify", "HEAD^{commit}"])
        .output()
        .ok()?;
    let oid = std::str::from_utf8(&out.stdout).ok()?.trim_end();
    (out.status.success()
        && bound() == Some(identity)
        && matches!(oid.len(), 40 | 64)
        && oid.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| oid.into())
}
fn segment(s: &str, first: fn(char) -> bool, extra: &[u8]) -> bool {
    s.starts_with(first)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}
fn document(uri: &str) -> Option<()> {
    let mut p = uri.strip_prefix("spec://")?.split('/');
    let group = p.next()?;
    vibe_core::Group::parse(group).ok()?;
    vibe_core::PackageName::parse(p.next()?).ok()?;
    (group.contains('.')
        && group.trim() == group
        && p.clone().next().is_some()
        && p.all(|s| segment(s, |c| c.is_ascii_alphanumeric(), b"._-")))
    .then_some(())
}
fn target(doc: &str, uri: &str) -> bool {
    uri.split_once('#').is_some_and(|(d, id)| {
        d == doc
            && id
                .split('.')
                .all(|s| segment(s, |c| c.is_ascii_alphabetic(), b"_-"))
    })
}
impl Observations {
    fn apply(&self, project: &Project, preview: &mut ImportPreview) -> Result<()> {
        if self.schema != 1 || document(&self.document).is_none() {
            return Err(Error::InvalidState);
        }
        preview.document = Some(self.document.clone());
        let mut sources = BTreeMap::<usize, Vec<&Mapping>>::new();
        let mut targets = BTreeMap::new();
        // A mapping proposes a located context line; only signed selection authorizes staging.
        for note in &preview.context {
            if self.mappings.iter().any(|m| m.identifies(note)) {
                let mut row = note.clone();
                super::import_kiro::proposal(&mut row, true);
                preview.candidates.push(row);
            }
        }
        for m in &self.mappings {
            let mut rows = preview
                .candidates
                .iter()
                .enumerate()
                .filter(|(_, r)| m.identifies(r));
            let (i, r) = rows.next().ok_or(Error::InvalidState)?;
            if rows.next().is_some() || !target(&self.document, &m.target) {
                return Err(Error::InvalidState);
            }
            if r["mapping"] != "historical" {
                *targets.entry(&m.target).or_insert(0) += 1;
            }
            sources.entry(i).or_default().push(m);
        }
        for w in &self.witnesses {
            if !target(&self.document, &w.target) {
                return Err(Error::InvalidState);
            }
            vibe_safefs::split_relative(&w.stdout_path).map_err(unsafe_path)?;
        }
        for (i, maps) in sources {
            let row = &mut preview.candidates[i];
            let [m] = maps.as_slice() else { continue };
            row["target"] = json!(m.target);
            if row["mapping"] == "historical" || targets.get(&m.target) != Some(&1) {
                continue;
            }
            if row["origin_space"] == "boundary" {
                let Some(csv) = m.requires.as_deref() else {
                    continue;
                };
                let kinds = ArtifactRequirements::parse_csv(csv).map_err(invalid)?;
                if !super::import_schemas::valid_choice(csv, m.r#ref.as_deref())
                    || kinds.to_csv() != csv
                {
                    return Err(Error::InvalidState);
                }
                row["requires"] = json!(csv);
                row["ref"] = json!(m.r#ref);
            } else if row["origin_space"] == "steering" && m.r#ref.is_none() {
                let choice = m.requires.as_deref().unwrap_or("specification");
                if !matches!(choice, "decision" | "specification") {
                    return Err(Error::InvalidState);
                }
                row["requires"] = json!(choice);
            } else if m.requires.is_some() || m.r#ref.is_some() {
                return Err(Error::InvalidState);
            }
            row["mapping"] = json!("proposed");
            row["input"] = json!(m.input);
            row["expected_output"] = json!(m.expected_output);
            for w in &self.witnesses {
                if w.target != m.target
                    || w.input != m.input
                    || w.exit_code != 0
                    || Some(&w.subject_revision) != preview.subject_revision.as_ref()
                {
                    continue;
                }
                let read = project.read_source_bytes(&w.stdout_path);
                let read = read.map_err(unsafe_path)?;
                let Some(bytes) = read.filter(|b| sha256(b) == w.stdout_sha256) else {
                    continue;
                };
                let Ok(raw) = std::str::from_utf8(&bytes) else {
                    continue;
                };
                let observed = raw.strip_suffix('\n').unwrap_or(raw);
                let (side, label) = if observed == m.expected_output {
                    ("evidence_for", "CONVERGENCE")
                } else {
                    ("evidence_against", "DIVERGENCE")
                };
                if !row[side].is_array() {
                    row[side] = json!([]);
                }
                let evidence = row[side].as_array_mut().ok_or(Error::InvalidState)?;
                evidence.push(json!({"witness":w,"observed_output":observed,"stdout":raw}));
                if row["reflexion"] != "DIVERGENCE" {
                    row["reflexion"] = json!(label);
                }
            }
        }
        Ok(())
    }
}
pub(super) fn sort_rows(rows: &mut [Value], last: &str) {
    let k = ["source_path", "locator", last];
    rows.sort_by(|a, b| k.map(|f| a[f].as_str()).cmp(&k.map(|f| b[f].as_str())));
}
fn index<'a>(nodes: &'a [Section], by_id: &mut BTreeMap<&'a str, &'a Section>) {
    for s in nodes {
        if let Some(id) = &s.id {
            by_id.insert(id, s);
        }
        index(&s.sections, by_id);
    }
}
fn candidate(
    origin: (&str, &str, &str),
    unit: &UnitOrigin,
    s: &Section,
    space: Space,
) -> Result<Candidate> {
    let (source, digest, body) = origin;
    let void = s.status.as_ref().is_some_and(|s| s.state == State::Void);
    let principle = s.kind == Some(UnitKind::Principle);
    // Only an explicitly titled decision principle proposes a decision artifact.
    let kind = match (principle, s.key.as_deref().unwrap_or_default()) {
        (true, k) if k.starts_with("Decision: ") => "decision",
        (true, _) => "specification",
        _ => "implementation,verification",
    };
    let parsed = ArtifactRequirements::parse_csv(kind).map_err(invalid)?;
    let marker = s.status.as_ref();
    let historical = void || space == Space::Closed;
    let state = if void { State::Void } else { State::Done };
    Ok(json!({
        "source_path":source, "source_id":unit.id, "source_sha256":digest,
        "locator":format!("{source}:L{}-L{}",unit.start_line,unit.end_line),
        "title":s.title,"body":body,"paragraphs":s.blocks.iter().filter_map(|b| match &b.block { vibe_specdoc::doc::Block::Paragraph(u) => Some(&u.text), _ => None }).collect::<Vec<_>>(),"origin_space":space.as_str(),"mapping":if historical {"historical"} else {"unresolved"},
        "target":null,"input":null,"expected_output":null,
        "evidence_for":"unknown","evidence_against":"unknown","reflexion":"unknown",
        "status":format!("{}/{}",Stage::Spec.as_str(),state.as_str()),"requires":(!void).then(||parsed.to_csv()),
        "audience":principle.then_some(Audience::Dev.as_str()),
        "action":marker.and_then(|m|m.action).map(|a|a.as_str()),
        "actionstage":marker.and_then(|m|m.actionstage).map(|s|s.as_str()),
        "ref":marker.and_then(|m|m.r#ref.as_ref()),
    }))
}
fn inventory(domain: &str, c: &vibe_dialect::LoweredChange) -> Value {
    let path = |p: &str| join(domain, p);
    let questions=c.questions.iter().map(|q|json!({"id":q.id,"source_path":path(&q.source),"line":q.line,"text":q.text,"answer":q.answer,"session":q.session,"about":[q.about.document,q.about.id]})).collect::<Vec<_>>();
    let tasks=c.work_items.iter().map(|w|json!({"id":w.id,"source_path":path(&w.source),"line":w.line,"checked":w.checked,"group":w.group,"parallel":w.parallel,"serves":w.serves.iter().map(|u|(&u.document,&u.id)).collect::<Vec<_>>()})).collect::<Vec<_>>();
    let operations=c.operations.iter().map(|o|json!({"id":o.id,"class":o.class.as_str(),"source_path":path(&o.source),"start_line":o.start_line,"end_line":o.end_line,"target":o.target,"document":o.document,"base":o.base,"parent":o.parent,"to_key":o.to_key,"reason":o.reason,"heir":o.heir})).collect::<Vec<_>>();
    let roles = c
        .roles
        .iter()
        .map(|r| json!({"path":path(&r.path),"role":format!("{:?}",r.role).to_ascii_lowercase()}))
        .collect::<Vec<_>>();
    json!({"name":c.name,"origin_space":c.space.as_str(),"directory":path(&c.directory),"questions":questions,"work_items":tasks,"operations":operations,"roles":roles})
}
/// Preview a project-relative dialect directory; no manifest or session is required.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
pub fn preview_dialect(
    root: &Path,
    domain: &Path,
    dialect: &str,
    edition: &str,
) -> Result<ImportPreview> {
    let project = Project::open(root).map_err(unsafe_path)?;
    let domain = domain.strip_prefix(root).unwrap_or(domain);
    let domain = domain.to_str().ok_or(Error::UnsafePath)?;
    held_preview(&project, domain, (dialect, edition))
}
type RootManifest = Option<(Option<vibe_core::manifest::SpecFormat>, bool)>;

#[derive(Default)]
pub(crate) struct PreviewContext {
    head: OnceCell<Result<Option<String>>>,
    root_manifest: OnceCell<Result<RootManifest>>,
}
impl PreviewContext {
    fn head(&self, project: &Project) -> Result<Option<String>> {
        self.head.get_or_init(|| head(project)).clone()
    }
    fn root_manifest(&self, project: &Project) -> Result<RootManifest> {
        *self
            .root_manifest
            .get_or_init(|| read_root_manifest(project))
    }
}
fn read_root_manifest(project: &Project) -> Result<RootManifest> {
    let Some(raw) = project
        .read_source_bytes("vibe.toml")
        .map_err(unsafe_path)?
    else {
        return Ok(None);
    };
    let parsed = std::str::from_utf8(&raw)
        .ok()
        .and_then(|s| vibe_core::manifest::Manifest::parse_str(s).ok());
    let spec_format = parsed
        .as_ref()
        .and_then(|m| m.project.as_ref())
        .and_then(|p| p.spec_format);
    let enrolled = parsed.is_some_and(|m| {
        m.project.as_ref().and_then(|p| p.process.as_deref()) == Some("vibesdd")
            && m.requires.packages.iter().any(|r| {
                r.name == "vibesdd"
                    && r.group
                        .as_ref()
                        .is_some_and(|g| crate::diagnose::is_vibesdd_group(g.as_str()))
            })
    });
    Ok(Some((spec_format, enrolled)))
}
pub(crate) fn held_preview(
    project: &Project,
    domain: &str,
    recipe_id: (&str, &str),
) -> Result<ImportPreview> {
    held_with_schemas(project, domain, Some(recipe_id), std::iter::empty())?
        .ok_or(Error::UnsupportedTrack)
}
pub(crate) fn held_with_schemas<'a>(
    project: &Project,
    domain: &str,
    recipe_id: Option<(&str, &str)>,
    paths: impl Iterator<Item = &'a str>,
) -> Result<Option<ImportPreview>> {
    held_with_schemas_cached(
        project,
        domain,
        recipe_id,
        paths,
        &PreviewContext::default(),
    )
}
pub(crate) fn held_with_schemas_cached<'a>(
    project: &Project,
    domain: &str,
    recipe_id: Option<(&str, &str)>,
    paths: impl Iterator<Item = &'a str>,
    ctx: &PreviewContext,
) -> Result<Option<ImportPreview>> {
    let domain = if domain == "." { "" } else { domain };
    let mut files = Vec::new();
    for path in paths.filter(|p| super::import_schemas::supports(p)) {
        let bytes = project
            .read_source_bytes(path)
            .map_err(unsafe_path)?
            .ok_or(Error::InvalidState)?;
        files.push((path.to_owned(), bytes));
    }
    if files.is_empty() && recipe_id.is_none() {
        return Ok(None);
    }
    let dir = project
        .dir(&domain.split_terminator('/').collect::<Vec<_>>(), false)
        .map_err(unsafe_path)?;
    let mut preview = match recipe_id {
        None => ImportPreview::default(),
        Some(("kiro", "1.0")) => super::import_kiro::held(project, &dir, domain)?,
        Some((dialect, edition)) => {
            let recipe = vibe_dialect::recipe(dialect, edition).ok_or(Error::UnsupportedTrack)?;
            let area = vibe_dialect::area(dialect, edition).ok_or(Error::UnsupportedTrack)?;
            let mut tree = SourceTree::default();
            walk((project, &dir), "", area, &mut tree)?;
            tree.files.sort_by(|a, b| a.path.cmp(&b.path));
            lower(domain, &tree, recipe.lower(&tree))?
        }
    };
    preview.add_schemas(&files);
    preview.domain = if domain.is_empty() { "." } else { domain }.into();
    finish_preview(project, &dir, preview, ctx).map(Some)
}
fn finish_preview(
    project: &Project,
    dir: &Pinned,
    mut preview: ImportPreview,
    ctx: &PreviewContext,
) -> Result<ImportPreview> {
    preview.subject_revision = ctx.head(project)?;
    let observations = project
        .read_source_bytes_in(dir, "observations/import.json")
        .map_err(unsafe_path)?;
    if let Some(bytes) = &observations {
        serde_json::from_slice::<Observations>(bytes)
            .map_err(invalid)?
            .apply(project, &mut preview)?;
    }
    let spec_format = match ctx.root_manifest(project)? {
        Some((spec_format, enrolled)) => {
            if !enrolled {
                preview.setup_actions.push("Review adding org.vibevm.sdd/vibesdd and selecting project.process=vibesdd in place, then install. Preserve the existing manifest; do not reinitialize.".into());
            }
            spec_format
        }
        None => {
            preview.setup_actions.push("Separately authorize enrollment: vibe init . --from-flow org.vibevm.sdd/vibesdd@=1.0.15".into());
            None
        }
    };
    let domain_hint = match spec_format {
        Some(vibe_core::manifest::SpecFormat::Markdown) => {
            "If domain.md is absent, separately authorize create-only: vibe spec new domain.md --title Domain. Commit the destination and inputs before selecting."
        }
        Some(vibe_core::manifest::SpecFormat::Xml) => {
            "If domain.xml is absent, separately authorize create-only: vibe spec new domain.xml --title Domain. Commit the destination and inputs before selecting."
        }
        _ => {
            "If domain.md or domain.xml is absent, separately authorize create-only: vibe spec new domain.md --title Domain (or domain.xml). Commit the destination and inputs before selecting."
        }
    };
    preview.setup_actions.push(domain_hint.into());
    preview.finish()?;
    Ok(preview)
}
/// Preview Kiro lines and schema declarations together without consulting project state.
/// ```
/// let rows = vibe_workflow::tracks::import_dialect::preview_boundaries(&[])?;
/// assert!(rows.candidates.is_empty());
/// # Ok::<(), vibe_workflow::error::WorkflowErrorCode>(())
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS")]
pub fn preview_boundaries(files: &[(String, Vec<u8>)]) -> Result<ImportPreview> {
    let mut preview = super::import_kiro::extract("", files)?;
    preview.add_schemas(files);
    preview.finish()?;
    Ok(preview)
}
impl ImportPreview {
    fn add_schemas(&mut self, files: &[(String, Vec<u8>)]) {
        let schemas = super::import_schemas::preview(files);
        self.candidates.extend(schemas.candidates);
        self.diagnostics.extend(schemas.diagnostics);
        sort_rows(&mut self.diagnostics, "code");
    }

    pub(super) fn finish(&mut self) -> Result<()> {
        sort_rows(&mut self.candidates, "target");
        self.preview_sha256 = sha256(&crate::state::canonical(&self.candidates).map_err(invalid)?);
        Ok(())
    }
}
fn lower(domain: &str, tree: &SourceTree, lowered: vibe_dialect::Lowered) -> Result<ImportPreview> {
    let mut preview = ImportPreview::default();
    let files: BTreeMap<_, _> = tree.files.iter().map(|f| (&f.path, &f.bytes)).collect();
    for d in lowered.documents {
        let bytes = files.get(&d.source).ok_or(Error::InvalidState)?;
        let digest = sha256(bytes);
        let text = std::str::from_utf8(bytes).map_err(invalid)?;
        let mut sections = BTreeMap::new();
        index(&d.doc.sections, &mut sections);
        let lines: Vec<_> = text.split_inclusive('\n').collect();
        for u in &d.units {
            let start = u.start_line.checked_sub(1).ok_or(Error::InvalidState)? as usize;
            let end = u.end_line as usize;
            let body = lines.get(start..end).ok_or(Error::InvalidState)?.concat();
            let s = sections.get(u.id.as_str()).ok_or(Error::InvalidState)?;
            let path = join(domain, &d.source);
            preview
                .candidates
                .push(candidate((&path, &digest, &body), u, s, d.space)?);
        }
    }
    for d in lowered.diagnostics {
        let path = join(domain, d.file.as_deref().unwrap_or_default());
        let loc = d
            .start_line
            .zip(d.end_line)
            .map_or_else(|| path.clone(), |(a, b)| format!("{path}:L{a}-L{b}"));
        let mut row = json!(d);
        row["source_path"] = json!(path);
        row["locator"] = json!(loc);
        preview.diagnostics.push(row);
    }
    sort_rows(&mut preview.diagnostics, "code");
    for c in &lowered.changes {
        preview.changes.push(inventory(domain, c));
    }
    Ok(preview)
}
