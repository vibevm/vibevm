//! Planning evidence only. Neither compatibility nor a clean preflight authorizes publication.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use super::*;
use crate::model::CandidateDisposition::{self, *};
use progress_core::{
    element::lex_element,
    evidence::NoEvidence,
    model::{ArtifactRequirements, State},
    parse::parse_document,
    terminal::{TerminalOutcome, resolve_terminal},
};
use std::process::Output;
use vibe_requirements::change::{
    ChangeModel, DocumentSet, FoldEvaluation, OperationClass, OperationOutcome, WritablePreview,
};

/// Absence of a pair is distinct from an attempted comparison's process capture.
pub enum Comparison<'a> {
    ProjectOnly,
    FirstRelease,
    Attempt(&'a str, &'a str, &'a Output),
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn comparison(input: Comparison<'_>) -> R<Value> {
    let unavailable = |reason: &str| {
        Ok(json!({"outcome":"unavailable","reason":reason,"external_consumers":"unknown"}))
    };
    let (candidate, prior, output) = match input {
        Comparison::ProjectOnly => return unavailable("project-only"),
        Comparison::FirstRelease => return unavailable("first-release"),
        Comparison::Attempt(c, p, o) => (c, p, o),
    };
    let (coord, version) = candidate.split_once('@').ok_or(InvalidState)?;
    let (previous, baseline_version) = prior.split_once('@').ok_or(InvalidState)?;
    let pkg = safe(vibe_core::PackageRef::parse(coord))?;
    require(pkg.is_qualified() && pkg.qualified_name() == coord)?;
    require(coord == previous && version != baseline_version)?;
    for v in [version, baseline_version] {
        require(safe(vibe_core::VersionSpec::parse(&format!("={v}")))?.is_exact_pin())?;
    }
    let code = output.status.code().ok_or(InvalidState)?;
    if code == 1 && output.stdout.is_empty() {
        let reason = safe(std::str::from_utf8(&output.stderr))?.trim_end();
        require(reason == "replay-target-not-found: previous release unavailable")?;
        return Ok(
            json!({"outcome":"refused","diagnostic":reason,"candidate":candidate,"baseline":prior,"external_consumers":"unknown"}),
        );
    }
    let report: Value = safe(serde_json::from_slice(&output.stdout))?;
    require(output.stderr.is_empty() && report.as_object().ok_or(InvalidState)?.len() == 4)?;
    require(report["protocol"] == "vibe-anchor-compat/1")?;
    require(report["candidate"] == candidate && report["baseline"] == prior)?;
    let mut seen = BTreeSet::new();
    let mut breaking = false;
    let prefix = format!("spec://{coord}/");
    for row in report["anchors"].as_array().ok_or(InvalidState)? {
        let anchor = row["anchor"].as_str().ok_or(InvalidState)?;
        let path = anchor.strip_prefix(&prefix).ok_or(InvalidState)?;
        let (doc, id) = path.split_once('#').ok_or(InvalidState)?;
        require(!doc.is_empty() && !id.is_empty() && !id.contains('#') && seen.insert(anchor))?;
        let class = row["classification"].as_str().ok_or(InvalidState)?;
        let kind_change = class == "kind-changed";
        match class {
            "kind-changed" | "removed-without-tombstone" => breaking = true,
            "removed-with-tombstone" | "added" => (),
            _ => return Err(InvalidState),
        }
        let fields = row.as_object().ok_or(InvalidState)?;
        require(fields.len() == 2 + 2 * usize::from(kind_change))?;
        if kind_change {
            for k in ["kind_before", "kind_after"] {
                require(row.get(k).is_some_and(|v| {
                    v.is_null() || v.as_str().and_then(vibe_specdoc::UnitKind::parse).is_some()
                }))?;
            }
            require(row["kind_before"] != row["kind_after"])?;
        }
    }
    require(code == i32::from(breaking))?;
    Ok(
        json!({"outcome":"completed","breaking":breaking,"report":report,"external_consumers":"unknown"}),
    )
}

type Attrs = BTreeMap<String, String>;
type Facts = BTreeMap<String, Attrs>;
const EXTRAS: [&str; 4] = ["audience", "action", "actionstage", "ref"];
// Native readers normalize CSV order. Inspect authored tags too, *before* projecting IR.
fn facts(xml: &str, uri: &str) -> R<Facts> {
    safe(vibe_specdoc::from_xml(xml))?;
    let mut index = Facts::new();
    let mut rest = xml;
    while let Some((_, tail)) = rest.split_once('<') {
        if let Some(end) = [("!--", "-->"), ("![CDATA[", "]]>"), ("?", "?>")]
            .into_iter()
            .find_map(|(p, end)| tail.starts_with(p).then_some(end))
        {
            rest = tail.split_once(end).ok_or(InvalidState)?.1;
            continue;
        }
        let delimiters = [' ', '\t', '\r', '\n', '/', '>'];
        let name = tail.split(delimiters).next().ok_or(InvalidState)?;
        let (tag, next) = tail.split_once('>').ok_or(InvalidState)?;
        rest = next;
        if name.is_empty() {
            continue;
        }
        let el = lex_element(&format!("<status{}>", &tag[name.len()..]), 0).ok_or(InvalidState)?;
        require(el.errors.is_empty())?;
        if name != "fact" && !el.attrs.iter().any(|(k, _)| k == "fact") {
            continue;
        }
        let attrs: Attrs = el.attrs.into_iter().collect();
        let id = format!("{uri}#{}", attrs.get("id").map_or(name, String::as_str));
        let csv = attrs.get("requires");
        let req = safe(csv.map(|s| ArtifactRequirements::parse_csv(s)).transpose())?;
        require(req.as_ref().map(|r| r.to_csv()).as_ref() == attrs.get("requires"))?;
        if let Some(status) = attrs.get("status") {
            let (stage, state) = status.split_once('/').ok_or(InvalidState)?;
            let mut element = format!(r#"<status stage="{stage}" state="{state}""#);
            for k in &EXTRAS {
                if let Some(v) = attrs.get(*k) {
                    element += &format!(r#" {k}="{v}""#);
                }
            }
            let doc = parse_document(&id, &format!("{element}/>\n"));
            let marker = doc.markers.first().ok_or(InvalidState)?;
            require(doc.error_count() == 0)?;
            require(state != "void" || (stage == "spec" && req.is_none()))?;
            let observation = resolve_terminal(&id, marker, req.as_ref(), &NoEvidence);
            require((observation.outcome == TerminalOutcome::Unclassified) == req.is_none())?;
        } else {
            require(req.is_none() && EXTRAS.iter().all(|k| !attrs.contains_key(*k)))?;
        }
        require(index.insert(id, attrs).is_none())?;
    }
    Ok(index)
}
/// Selected fact dispositions; an heir is an explicit local address, never inherited.
pub type Selections = BTreeMap<String, (CandidateDisposition, Option<String>)>;
fn survivors(old: &Facts, new: &Facts, selected: &Selections) -> R<()> {
    for (id, a) in old {
        let b = new.get(id).ok_or(InvalidState)?;
        let get = |key: &str| b.get(key).map(String::as_str);
        let keep = |k: &str| a.get(k) == b.get(k);
        let same = EXTRAS.iter().all(|k| keep(k)) && keep("status");
        match selected.get(id).map(|(d, h)| (d, h.as_deref())) {
            Some((RetireZombie | TautologyDrop | MergeDuplicate, heir)) => {
                require(get("status") == Some("spec/void") && get("requires").is_none())?;
                require(
                    get("ref") == heir && (selected[id].0 == MergeDuplicate) == heir.is_some(),
                )?;
                if let Some(h) = heir {
                    let successor = new.get(h).ok_or(InvalidState)?;
                    let status = successor.get("status");
                    require(status.is_none_or(|s| !s.ends_with("/void")))?;
                }
            }
            Some((DemoteToDesign, _)) => require(
                get("status") != Some("spec/void")
                    && matches!(get("requires"), Some("decision" | "specification"))
                    && same,
            )?,
            _ => require(same && keep("requires"))?,
        }
    }
    Ok(())
}
/// Intake reports losses for repair; staging refuses them.
#[derive(PartialEq)]
pub enum FoldPhase {
    Intake,
    Staging,
}
/// Validate the same observation that native apply will consume, without writing any file.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn check_pinned(
    model: &ChangeModel,
    docs: &DocumentSet,
    plan: &FoldEvaluation,
    selected: &Selections,
    mode: FoldPhase,
) -> R<()> {
    require(model.diagnostics.is_empty() && plan.writable_preview == WritablePreview::CheckedOk)?;
    let ops = &plan.plan.operations;
    require(!ops.is_empty() && ops.iter().all(|op| op.outcome == OperationOutcome::Apply))?;
    let (mut old, mut new) = (Facts::new(), Facts::new());
    let mut live = BTreeSet::new();
    for (key, doc) in &plan.documents {
        let uri = format!("spec://{}/{key}", model.manifest.coordinate());
        let source = docs.get(key).ok_or(InvalidState)?;
        let read = |d: &vibe_specdoc::doc::SpecDoc| facts(&vibe_specdoc::to_xml(d), &uri);
        old.extend(read(&source.doc)?);
        new.extend(read(doc)?);
        let mut sections = doc.sections.iter().collect::<Vec<_>>();
        while let Some(s) = sections.pop() {
            if let Some(id) = &s.id
                && s.status.as_ref().is_none_or(|s| s.state != State::Void)
            {
                live.insert(format!("{uri}#{id}"));
            }
            sections.extend(&s.sections);
        }
    }
    for op in &model.operations {
        if let Some(p) = model.payload_of(&op.id) {
            facts(safe(std::str::from_utf8(&p.bytes))?, "payload")?;
        }
        if mode == FoldPhase::Staging && op.class == OperationClass::Remove {
            let (d, h) = selected.get(&op.target).ok_or(InvalidState)?;
            require(op.reason.as_ref().is_some_and(|s| !s.trim().is_empty()) && op.heir == *h)?;
            match (d, h) {
                (MergeDuplicate, Some(id)) => require(live.contains(id))?,
                (RetireZombie | TautologyDrop, None) => (),
                _ => return Err(InvalidState),
            }
        }
    }
    if mode == FoldPhase::Intake {
        old.retain(|id, _| new.contains_key(id));
    }
    survivors(&old, &new, selected)
}

/// Independently inventory the held source set, including inline facts and incoming edges.
pub fn local_inventory(
    p: &Project,
    docs: &DocumentSet,
    coordinate: &str,
    sources: &BTreeSet<String>,
) -> R<BTreeMap<String, Value>> {
    cohort::inventory(p, docs, coordinate, sources)
}
pub(super) fn raw_diff(rows: &[material::Row], blobs: &Bundle) -> R<Vec<u8>> {
    let mut raw = String::new();
    for r in rows {
        let text = |h: &String| safe(std::str::from_utf8(blobs.get(h).ok_or(InvalidState)?));
        let before = r.before.as_ref().map(text).transpose()?;
        let after = r.after.as_ref().map(text).transpose()?;
        raw.push_str(&file_diff(&r.path, before, after)?);
    }
    Ok(raw.into_bytes())
}

/// Path-tagged raw native comparison, reused for fold and cleanup, never mixed.
pub fn file_diff(path: &str, before: Option<&str>, after: Option<&str>) -> R<String> {
    use vibe_requirements::change::review::diff;
    let hunk = diff(before, after, None, None, OperationOutcome::Apply)
        .unified_diff
        .ok_or(InvalidState)?;
    Ok(format!("diff {path}\n{hunk}"))
}
