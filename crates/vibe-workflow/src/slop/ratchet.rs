//! Compare working observations to immutable, reviewed limits. No checkout or index reads for policy.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-AUTO-CONTROL");
use super::SlopSnapshot;
use crate::{
    control::ProjectPolicy,
    error::WorkflowErrorCode::{self, *},
    model::{AutoControlMode, ControlLevel},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, process::Command};
use vibe_requirements::change::replay::GitTree;
use vibe_safefs::Project;
use vibe_workspace::vibedeps::sha256_bytes;
type Result<T> = std::result::Result<T, WorkflowErrorCode>;

fn check(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(InvalidState)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
#[derive(Deserialize)]
#[serde(
    remote = "ProjectPolicy",
    default = "ProjectPolicy::default",
    deny_unknown_fields
)]
struct ReviewedPolicy {
    #[serde(default)]
    schema: u32,
    control_level: ControlLevel,
    allow_yolo_override: bool,
    auto_control: AutoControlMode,
    ratchet_baseline: String,
}
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    metric: String,
    scope: String,
    population: String,
    unit: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limit {
    #[serde(flatten)]
    key: Key,
    ceiling: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exception {
    #[serde(flatten)]
    key: Key,
    measurement: usize,
    review_ref: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Alternate {
    path: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Baseline {
    schema: u32,
    ceilings: Vec<Limit>,
    #[serde(default)]
    exceptions: Vec<Exception>,
    #[serde(default)]
    reviewed_alternates: Vec<Alternate>,
}
impl Baseline {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let b: Self = serde_json::from_slice(bytes).map_err(|_| InvalidState)?;
        let mut keys = BTreeSet::new();
        let mut exceptions = BTreeSet::new();
        let mut paths = BTreeSet::new();
        check(b.schema == 1)?;
        for r in &b.ceilings {
            let k = &r.key;
            check(
                keys.insert(k)
                    && [&k.metric, &k.scope, &k.population, &k.unit]
                        .iter()
                        .all(|v| !v.trim().is_empty()),
            )?;
        }
        for e in &b.exceptions {
            check(
                keys.contains(&e.key)
                    && !e.review_ref.trim().is_empty()
                    && exceptions.insert((&e.key, e.measurement)),
            )?;
        }
        for a in &b.reviewed_alternates {
            check(
                paths.insert(&a.path)
                    && vibe_safefs::split_relative(&a.path).is_ok()
                    && hex(&a.sha256, 64),
            )?;
        }
        Ok(b)
    }
    fn compare(&self, snapshot: &SlopSnapshot) -> (Vec<Value>, bool) {
        let mut regression = false;
        let mut rows = vec![];
        for limit in &self.ceilings {
            let k = &limit.key;
            let mut matching = snapshot.aggregates.iter().filter(|a| {
                (&a.metric, &a.scope, &a.population, &a.unit)
                    == (&k.metric, &k.scope, &k.population, &k.unit)
            });
            let observed = matching
                .next()
                .and_then(|a| a.measurement.zip(a.denominator))
                .map(|(n, _)| n)
                .filter(|_| matching.next().is_none());
            let exception = self
                .exceptions
                .iter()
                .find(|e| e.key == *k && Some(e.measurement) == observed)
                .map(|e| &e.review_ref);
            let state = match (observed, exception) {
                (None, _) => "unknown",
                (Some(n), _) if n <= limit.ceiling => "within-ceiling",
                (_, Some(_)) => "excepted",
                _ => "regression",
            };
            regression |= state == "regression";
            rows.push(json!({"metric":k.metric,"scope":k.scope,"population":k.population,"unit":k.unit,"measurement":observed,"ceiling":limit.ceiling,"exception":exception,"state":state}));
        }
        (rows, regression)
    }
}
/// Resolve mode before reading any limits; only a reviewed commit may supply enforcement inputs.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-AUTO-CONTROL")]
pub fn scan(
    project: &Project,
    domain: &str,
    mode: Option<AutoControlMode>,
    baseline: Option<&str>,
    revision: Option<&str>,
) -> Result<Value> {
    let mut policy = ProjectPolicy::default();
    let mut prefix = String::new();
    let tree = if let Some(rev) = revision {
        check(hex(rev, 40) || hex(rev, 64))?;
        let root = project.root_path();
        let t = GitTree::freeze(root, rev).map_err(|_| PrerequisiteMissing)?;
        check(t.oid() == rev)?;
        let p = Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "--show-prefix"])
            .output()
            .map_err(|_| InvalidState)?;
        check(p.status.success())?;
        prefix = String::from_utf8(p.stdout)
            .map_err(|_| InvalidState)?
            .trim_end_matches(['\n', '\r'])
            .to_owned();
        if let Some(b) = t
            .bytes(&format!("{prefix}vibevm/workflow.toml"))
            .map_err(|_| InvalidState)?
        {
            check(b.len() <= 64 * 1024)?;
            let text = std::str::from_utf8(&b).map_err(|_| InvalidState)?;
            policy = ReviewedPolicy::deserialize(
                toml::Deserializer::parse(text).map_err(|_| InvalidState)?,
            )
            .map_err(|_| InvalidState)?;
            check(policy.schema == 1)?;
        }
        Some(t)
    } else {
        policy = ProjectPolicy::load(project)?;
        None
    };
    policy.scan(None, None)?;
    let (mode, path) = policy.scan(mode, baseline)?;
    let snapshot = super::snapshot_held(project, domain, "")?;
    let (rows, regression) = if mode == AutoControlMode::EnforceRatchet {
        let t = tree.as_ref().ok_or(PrerequisiteMissing)?;
        let read = |p: &str| {
            t.bytes(&format!("{prefix}{p}"))
                .map_err(|_| InvalidState)?
                .ok_or(PrerequisiteMissing)
        };
        let mut b = Baseline::parse(&read(&policy.ratchet_baseline)?)?;
        if path != policy.ratchet_baseline {
            let alt = b
                .reviewed_alternates
                .iter()
                .find(|a| a.path == path)
                .ok_or(InvalidState)?;
            let bytes = read(&path)?;
            check(sha256_bytes(&bytes) == alt.sha256)?;
            b = Baseline::parse(&bytes)?;
            check(b.reviewed_alternates.is_empty())?;
        }
        b.compare(&snapshot)
    } else {
        (vec![], false)
    };
    Ok(
        json!({"ok":!regression,"code":regression.then_some(RatchetRegression),"auto_control":mode,"reviewed_revision":revision,"snapshot":snapshot,"comparisons":rows}),
    )
}
