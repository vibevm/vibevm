//! Interpret the producer's stream, never an exported finding or receipt row.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM");
use super::intake::{LIMIT, contained};
use super::{MeasurementState, StackObservation};
use serde_json::{Value, json};
use specmark::spec;
use vibe_safefs::{FileIdentity, Project};
use vibe_workspace::vibedeps::sha256_bytes;

// Recorder-only metadata: absent endpoints mean dirty/unobserved; digest is from the run.
pub(crate) struct ObservedRun {
    pub(crate) root: FileIdentity,
    pub(crate) coordinate: String,
    pub(crate) subject: String,
    pub(crate) facility: String,
    pub(crate) argv: Vec<String>,
    pub(crate) clean_before: Option<String>,
    pub(crate) clean_after: Option<String>,
    pub(crate) id: String,
    pub(crate) exit: Option<i32>,
    pub(crate) digest: String,
}
/// Recorder-owned evidence: SARIF written by this run, or its captured stderr.
pub struct VerifiedCapture(ObservedRun, Vec<u8>);
impl From<(ObservedRun, Vec<u8>)> for VerifiedCapture {
    fn from((run, stream): (ObservedRun, Vec<u8>)) -> Self {
        Self(run, stream)
    }
}
fn sarif(project: &Project, bytes: &[u8]) -> Option<Vec<Value>> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    (doc["version"] == "2.1.0").then_some(())?;
    let runs = doc["runs"].as_array().filter(|r| !r.is_empty())?;
    let mut hits = vec![];
    for run in runs {
        (run.pointer("/tool/driver/name")? == "vibevm-conform").then_some(())?;
        for result in run["results"].as_array()? {
            let rule = result["ruleId"].as_str()?.trim();
            (!rule.is_empty()).then_some(())?;
            let locations = result["locations"].as_array().filter(|l| !l.is_empty())?;
            for loc in locations {
                let a = loc.pointer("/physicalLocation/artifactLocation")?;
                let path = a["uri"].as_str()?;
                (!path.contains('%') && a.get("uriBaseId").is_none()).then_some(())?;
                contained(project, path)?;
                hits.push(json!({"ruleId":rule,"path":path}));
            }
        }
    }
    Some(hits)
}
fn tripwire(project: &Project, bytes: &[u8]) -> Option<Vec<Value>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.trim_end_matches(['\r', '\n']);
    let zero = text
        .strip_prefix("tripwire: no debt tripwires fire on ")
        .and_then(|s| s.strip_suffix(" changed path(s)."));
    if text == "tripwire: change set is empty — nothing to match."
        || zero.is_some_and(|s| s.parse::<usize>().is_ok())
    {
        return Some(vec![]);
    }
    let mut hits = vec![];
    for line in text.lines() {
        if let Some(hit) = line.strip_prefix("      touch:") {
            let (pattern, path) = hit.split_once("  ←  ")?;
            contained(project, path)?;
            (!pattern.is_empty()).then_some(())?;
            hits.push(json!({"pattern":format!("touch:{pattern}"),"path":path}));
        }
    }
    (!hits.is_empty()).then_some(hits)
}
impl VerifiedCapture {
    /// Recheck the native stream for the requested (coordinate, subject, revision).
    pub fn value_for(&self, project: &Project, key: (&str, &str, &str)) -> Option<Value> {
        let (coordinate, subject, revision) = key;
        let Self(run, bytes) = self;
        if project.root_identity().ok()? != run.root
            || run.coordinate != coordinate
            || run.subject != subject
            || run.id.trim().is_empty()
            || run.exit != Some(0)
            || run.clean_before.as_deref() != Some(revision)
            || run.clean_after != run.clean_before
            || !matches!(revision.len(), 40 | 64)
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
            || bytes.len() > LIMIT
            || sha256_bytes(bytes) != run.digest
        {
            return None;
        }
        let rows = super::ai_native::inspect(project.root_path());
        let row = rows.iter().find(|r| r.coordinate == coordinate)?;
        let valid = |f: &super::Facility| {
            f.subject == subject && f.argv == run.argv && f.name == run.facility
        };
        let facility = row.facilities.iter().find(|f| valid(f))?;
        let hits = match (row.stack.as_str(), facility.name.as_str()) {
            (_, "conform") => sarif(project, bytes)?,
            ("rust", "tripwire") => tripwire(project, bytes)?,
            _ => return None,
        };
        Some(Value::Array(hits))
    }
}
/// Project a verified run onto its facility descriptor. Failure leaves an unknown
/// measurement, never an empty finding list asserted on the strength of a receipt.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM")]
pub fn intake_capture(project: &Project, run: &VerifiedCapture, row: &mut StackObservation) {
    let Some(f) = row.facilities.iter_mut().find(|f| f.name == run.0.facility) else {
        return;
    };
    let r = &run.0;
    let rev = r.clean_before.as_deref();
    let value = rev.and_then(|v| run.value_for(project, (&row.coordinate, &f.subject, v)));
    f.value = value.filter(|_| row.available && f.argv == r.argv);
    let observed = f.value.is_some();
    f.source_sha256 = observed.then(|| r.digest.clone());
    f.subject_revision = r.clean_before.clone().filter(|_| observed);
    use MeasurementState::{Observed, Unknown};
    f.state = if observed { Observed } else { Unknown };
    let suffix = match row.stack.as_str() {
        "go" => "-go",
        "typescript" => "-typescript",
        _ => "",
    };
    f.source =
        (observed && f.name == "conform").then(|| format!("target/conform/report{suffix}.sarif"));
}
