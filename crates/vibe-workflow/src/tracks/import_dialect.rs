//! A source-backed preview, not a fold or an execution receipt.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
#[path = "promotion.rs"]
pub(crate) mod promotion;
use crate::{diagnose::join, error::WorkflowErrorCode as Error, state::sha256};
use progress_core::model::{ArtifactRequirements, Audience, Stage, State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specmark::spec;
use std::{collections::BTreeMap, path::Path};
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
record!(Mapping [source_path,locator,source_id,origin_space,target,input,expected_output]);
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
        for m in &self.mappings {
            let mut rows = preview.candidates.iter().enumerate().filter(|(_, r)| {
                r["source_path"] == m.source_path
                    && r["locator"] == m.locator
                    && r["origin_space"] == m.origin_space
                    && r["source_id"] == m.source_id
            });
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
fn sort_rows(rows: &mut [Value], last: &str) {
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
pub(crate) fn held_preview(
    project: &Project,
    domain: &str,
    recipe_id: (&str, &str),
) -> Result<ImportPreview> {
    let domain = if domain == "." { "" } else { domain };
    let (dialect, edition) = recipe_id;
    let recipe = vibe_dialect::recipe(dialect, edition).ok_or(Error::UnsupportedTrack)?;
    let area = vibe_dialect::area(dialect, edition).ok_or(Error::UnsupportedTrack)?;
    let parts = domain.split_terminator('/').collect::<Vec<_>>();
    let dir = project.dir(&parts, false).map_err(unsafe_path)?;
    let mut tree = SourceTree::default();
    walk((project, &dir), "", area, &mut tree)?;
    tree.files.sort_by(|a, b| a.path.cmp(&b.path));
    let lowered = recipe.lower(&tree);
    let mut preview = ImportPreview {
        domain: if domain.is_empty() { "." } else { domain }.into(),
        subject_revision: head(project)?,
        ..Default::default()
    };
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
    let observations = project
        .read_source_bytes_in(&dir, "observations/import.json")
        .map_err(unsafe_path)?;
    if let Some(bytes) = &observations {
        serde_json::from_slice::<Observations>(bytes)
            .map_err(invalid)?
            .apply(project, &mut preview)?;
    }
    let manifest = project
        .read_source_bytes("vibe.toml")
        .map_err(unsafe_path)?;
    if let Some(raw) = manifest {
        let enrolled = std::str::from_utf8(&raw)
            .ok()
            .and_then(|s| vibe_core::manifest::Manifest::parse_str(s).ok())
            .is_some_and(|m| {
                m.project.as_ref().and_then(|p| p.process.as_deref()) == Some("vibesdd")
                    && m.requires.packages.iter().any(|r| {
                        r.name == "vibesdd"
                            && r.group
                                .as_ref()
                                .is_some_and(|g| g.as_str() == "org.vibevm.world")
                    })
            });
        if !enrolled {
            preview.setup_actions.push("Review adding org.vibevm.world/vibesdd and selecting project.process=vibesdd in place, then install. Preserve the existing manifest; do not reinitialize.".into());
        }
    } else {
        preview.setup_actions.push("Separately authorize enrollment: vibe init . --from-flow org.vibevm.world/vibesdd@=1.0.15".into());
    }
    preview.setup_actions.push("If domain.xml is absent, separately authorize create-only: vibe spec new domain.xml --title Domain. Commit the destination and inputs before selecting.".into());
    sort_rows(&mut preview.candidates, "target");
    preview.preview_sha256 =
        sha256(&crate::state::canonical(&preview.candidates).map_err(invalid)?);
    Ok(preview)
}

use crate::error::WorkflowErrorCode::InvalidState;
use progress_core::{
    evidence::NoEvidence,
    model::{Granularity, Marker, MarkerForm},
    terminal::{TerminalOutcome, resolve_terminal},
};
use vibe_requirements::change::{BasePin, OperationClass};
use vibe_specdoc::doc::{Block, Fact, SpecDoc, StatusEl, Unit};
pub(super) struct Projection {
    pub target: String,
    pub parent: Option<String>,
    pub class: OperationClass,
    pub base: BasePin,
    pub section: Section,
}
impl Projection {
    pub fn payload(&self) -> String {
        vibe_specdoc::to_xml(&SpecDoc {
            sections: vec![self.section.clone()],
            ..Default::default()
        })
    }
}
fn enclosing(
    sections: &[Section],
    key: &str,
    replacement: &Unit,
) -> Result<Option<(Section, String)>> {
    let mut found = None;
    for s in sections {
        let mut edited = s.clone();
        let mut count = 0;
        let mut visit = |u: &mut Unit| {
            if u.fact.as_ref().and_then(|f| f.id.as_deref()) == Some(key) {
                *u = replacement.clone();
                count += 1;
            }
        };
        for b in &mut edited.blocks {
            match &mut b.block {
                Block::Paragraph(u)
                | Block::Quote(u)
                | Block::Note { body: u, .. }
                | Block::Figure { caption: u, .. } => visit(u),
                Block::List { items, .. } => items.iter_mut().for_each(&mut visit),
                Block::Table { rows } => rows.iter_mut().flatten().for_each(&mut visit),
                _ => (),
            }
        }
        if s.id.as_deref() == Some(key) || count > 1 {
            return Err(InvalidState);
        }
        let child = enclosing(&s.sections, key, replacement)?;
        for hit in [
            (count == 1).then(|| (edited, vibe_specdoc::unit_digest(s))),
            child,
        ]
        .into_iter()
        .flatten()
        {
            if found.replace(hit).is_some() {
                return Err(InvalidState);
            }
        }
    }
    Ok(found)
}
impl promotion::Import {
    pub(super) fn projection(&self, p: &Project) -> Result<Projection> {
        let bytes = promotion::blob(p, &self.base, &self.path)?;
        let native = vibe_specdoc::from_xml(std::str::from_utf8(&bytes).map_err(invalid)?)
            .map_err(invalid)?;
        let (doc, key) = self.split()?;
        let section = self.section()?;
        let Block::Paragraph(mut unit) = section.blocks.first().ok_or(InvalidState)?.block.clone()
        else {
            return Err(InvalidState);
        };
        unit.fact.as_mut().ok_or(InvalidState)?.id = Some(key.into());
        if let Some((edited, pin)) = enclosing(&native.sections, key, &unit)? {
            if section.blocks.len() != 1 {
                return Err(InvalidState);
            }
            let id = edited.id.as_ref().ok_or(InvalidState)?;
            return Ok(Projection {
                target: format!("{doc}#{id}"),
                parent: None,
                class: OperationClass::Replace,
                base: BasePin::Digest(pin),
                section: edited,
            });
        }
        Ok(Projection {
            target: self.attr("target")?.into(),
            parent: Some(doc.into()),
            class: OperationClass::Add,
            base: BasePin::Absent,
            section,
        })
    }
    fn section(&self) -> Result<Section> {
        let (_, key) = self.split()?;
        let (stage, state) = self.attr("status")?.split_once('/').ok_or(InvalidState)?;
        let stage = Stage::parse(stage).ok_or(InvalidState)?;
        let state = State::parse(state).ok_or(InvalidState)?;
        if (stage, state) != (Stage::Spec, State::Done) {
            return Err(InvalidState);
        }
        let csv = self.attr("requires")?;
        let req = ArtifactRequirements::parse_csv(csv).map_err(|_| InvalidState)?;
        if req.to_csv() != csv
            || !matches!(
                csv,
                "implementation,verification" | "decision" | "specification"
            )
        {
            return Err(InvalidState);
        }
        let marker = Marker {
            stage,
            state,
            action: self.row["action"]
                .as_str()
                .map(|s| progress_core::model::Action::parse(s).ok_or(InvalidState))
                .transpose()?,
            actionstage: self.row["actionstage"]
                .as_str()
                .map(|s| Stage::parse(s).ok_or(InvalidState))
                .transpose()?,
            audience: self.row["audience"]
                .as_str()
                .map(|s| progress_core::model::Audience::parse(s).ok_or(InvalidState))
                .transpose()?
                .into_iter()
                .collect(),
            r#ref: self.row["ref"].as_str().map(str::to_owned),
            comment: None,
            form: MarkerForm::Point,
            granularity: Granularity::Paragraph,
            line: 0,
        };
        if resolve_terminal(self.attr("target")?, &marker, Some(&req), &NoEvidence).outcome
            == TerminalOutcome::Unclassified
        {
            return Err(InvalidState);
        }
        let paras = self.row["paragraphs"].as_array().ok_or(InvalidState)?;
        if paras.is_empty() {
            return Err(InvalidState);
        }
        let mut blocks = Vec::new();
        for (i, v) in paras.iter().enumerate() {
            blocks.push(
                Block::Paragraph(Unit {
                    text: v.as_str().ok_or(InvalidState)?.into(),
                    fact: Some(Fact {
                        id: Some(format!("{key}-claim-{}", i + 1)),
                        status: Some(StatusEl::from(&marker)),
                        requirements: Some(req.clone()),
                    }),
                })
                .into(),
            )
        }
        Ok(Section {
            id: Some(key.into()),
            key: Some(key.into()),
            title: self.attr("title")?.into(),
            kind: Some(UnitKind::Req),
            blocks,
            ..Default::default()
        })
    }
}
