//! Classify held inventory and authenticated local runs; portable author claims confer no authority.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
use super::{material::Member, *};
use crate::model::CandidateDisposition::{self as D, *};
use crate::model::OptimizationPass::*;
use crate::trust::TrustStore;
use progress_core::model::ArtifactRequirements;
use serde::Deserialize;
pub(super) type Index = BTreeMap<String, Value>;
type Images<'a> = [&'a Index; 3];
type Reason = (D, &'static str);
const UNKNOWN: Reason = (DeferUnchanged, "incomplete observations");
#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Sample {
    expected: String,
    result: String,
    effects: Vec<String>,
    trace: Vec<String>,
}
impl Sample {
    fn same(&self, b: &Self) -> bool {
        self.expected == b.expected && self.result == b.result && self.effects == b.effects
    }
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Capture {
    original: BTreeMap<String, Sample>,
    survivor: BTreeMap<String, Sample>,
    final_runs: BTreeMap<String, Sample>,
    unresolved: Vec<String>,
    obligations: BTreeMap<String, String>,
    preserved: BTreeMap<String, String>,
    retired: String,
    tautology: String,
    platform_skip: String,
    design: String,
    conflict: BTreeMap<String, String>,
}
fn live(i: &Index, id: &str) -> bool {
    i.get(id).is_some_and(|r| r["live"] == true)
}
fn valid_req(row: &Value) -> bool {
    let (req, raw) = (&row["requires"], &row["raw"]["requires"]);
    let Some(s) = req.as_str() else {
        return raw.is_null();
    };
    row["live"] == true
        && (row["raw"].is_null() || raw == req)
        && ArtifactRequirements::parse_csv(s).is_ok_and(|r| r.to_csv() == s)
}
fn projection(m: &Member, imgs: Images, design: &str) -> bool {
    let heir = m.successor.as_deref().unwrap_or("");
    let preserved = |id: &str, old: &Value, new: &Value| {
        let fields = ["status", "audience", "action", "actionstage", "ref"];
        let req = if m.disposition == DemoteToDesign && id == heir {
            matches!(design, "decision" | "specification") && new["requires"] == design
        } else {
            old["requires"] == new["requires"]
        };
        req && old["status"] == new["status"]
            && fields.iter().all(|k| old["raw"][k] == new["raw"][k])
    };
    imgs.windows(2).all(|pair| {
        pair[1].iter().all(|(id, r)| {
            r["kind"] != "fact"
                || valid_req(r)
                    && (!live(pair[0], id) || !live(pair[1], id) || preserved(id, &pair[0][id], r))
        })
    })
}
fn compare(m: &Member, c: &Capture, heir: &str) -> Option<Reason> {
    let (a, b, z) = (&c.original, &c.survivor, &c.final_runs);
    if a.is_empty() || a.keys().ne(b.keys()) || b.keys().ne(z.keys()) {
        return None;
    }
    let mut cases = BTreeSet::new();
    let (mut same, mut mirror, mut red) = (true, true, false);
    for (key, old) in a {
        let (new, end) = (&b[key], &z[key]);
        let (entry, case) = key.split_once('/')?;
        let traced = |s: &Sample, id: &str| s.trace.iter().any(|t| t == id);
        let reached = traced(old, &m.id) && traced(new, heir) && traced(end, heir);
        (reached && new.same(end) && !old.expected.is_empty() && old.expected == new.expected)
            .then_some(())?;
        cases.insert((entry, case));
        same &= old.same(new);
        if m.pass == Dte {
            let failure = format!("failed:{}", new.expected);
            let valid =
                |s: &Sample| s.result == "ok" || case.starts_with("mutant:") && s.result == failure;
            ((case == "intended" || case.starts_with("mutant:")) && valid(new) && valid(old))
                .then_some(())?;
            red |= new.result == failure;
            mirror &= old.result == "ok";
        }
    }
    let routed = |path| cases.iter().any(|(entry, _)| *entry == path);
    let based = |(entry, _)| cases.contains(&(entry, "intended"));
    match m.pass {
        Dce if !["public", "config", "dynamic"].into_iter().all(routed) => None,
        Dte if !red || !cases.iter().copied().all(based) => None,
        _ => Some(()),
    }?;
    Some(if same {
        (MergeDuplicate, "survivor reproduces outcomes")
    } else if m.pass == Dte && mirror {
        (RetireZombie, "mirror missed counterexample")
    } else {
        (EssentialContract, "distinguishing result or effect")
    })
}
fn incoming<'a>(i: &'a Index, id: &str) -> BTreeSet<(&'a str, &'a str)> {
    let mut edges = BTreeSet::new();
    for (from, r) in i {
        for edge in r["edges"].as_array().into_iter().flatten() {
            if edge[1] == id
                && let Some(verb) = edge[0].as_str()
            {
                edges.insert((from.as_str(), verb));
            }
        }
    }
    edges
}
fn decide(m: &Member, imgs: Images<'_>, c: &Capture, heir: &str) -> Reason {
    let [old, _, after] = imgs;
    let observed = |k| c.conflict.get(k).is_some_and(|s| !s.trim().is_empty());
    if ["spec", "code", "test"].into_iter().all(observed) {
        return (DriftConflict, "competing spec, code and test observations");
    }
    if !c.unresolved.is_empty() || !projection(m, imgs, &c.design) {
        return UNKNOWN;
    }
    if m.pass == Dte && !c.platform_skip.trim().is_empty() {
        return (EssentialContract, "platform-specific coverage");
    }
    if matches!(m.pass, Dce | Dte) && !c.original.is_empty() {
        return compare(m, c, heir).unwrap_or(UNKNOWN);
    }
    let edges = incoming(old, &m.id);
    let surviving = incoming(after, heir);
    let guarded = !c.obligations.is_empty()
        && c.obligations == c.preserved
        && c.preserved
            .values()
            .all(|w| surviving.contains(&(w.as_str(), "verifies")));
    let merged = live(after, heir) && edges.is_subset(&surviving);
    if m.pass == Dse && guarded && merged {
        let design = matches!(c.design.as_str(), "decision" | "specification");
        if m.disposition == DemoteToDesign && design && after[heir]["requires"] == c.design {
            return (DemoteToDesign, "non-code obligation retained");
        }
        if m.id == heir {
            return (EssentialContract, "same-address contract preserved");
        }
        let tomb = after.get(&m.id);
        if tomb.is_some_and(|r| r["live"] == false && r["heir"] == heir) {
            return (MergeDuplicate, "live heir preserves witnesses");
        }
    }
    let mut targets = old[&m.id]["edges"].as_array().into_iter().flatten();
    let gone = |t: &str| old.contains_key(t) && !live(after, t);
    let orphan = targets.all(|e| e[1].as_str().is_some_and(gone));
    let empty = c.obligations.is_empty()
        && c.preserved.is_empty()
        && edges.is_empty()
        && incoming(after, &m.id).is_empty();
    if empty && orphan && !live(after, &m.id) {
        if !c.tautology.trim().is_empty() {
            return (TautologyDrop, "no distinguishing counterexample");
        }
        if !c.retired.trim().is_empty() && Some(&c.retired) == m.retirement_reason.as_ref() {
            return (RetireZombie, "obsolete behavior");
        }
    }
    UNKNOWN
}
// Signatures use the existing reserved local verifier anchor. Bind both image boundaries and
// the reviewed selector; the receipt's own digest cannot appear in its signing frame.
pub(super) fn frame(m: &Member, binding: &Value, capture: &Value) -> R<Vec<u8>> {
    let id = (&m.id, m.pass, m.disposition);
    let intent = (&m.successor, &m.retained_promise, &m.retirement_reason);
    let frame = ("vibe-deslop-observations/1", binding, id, intent, capture);
    safe(serde_json::to_vec(&frame))
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE",
    r = 1
)]
pub(super) fn classify(
    m: &Member,
    imgs: Images<'_>,
    blobs: &Bundle,
    binding: &Value,
    trust: &TrustStore,
) -> Value {
    let capture = (|| {
        let w = m.witness.as_ref().filter(|w| m.evidence.contains(w))?;
        let r: Value = serde_json::from_slice(blobs.get(w)?).ok()?;
        let frame = frame(m, binding, &r["capture"]).ok()?;
        trust
            .verify_frame(&frame, "owner", r["signature"].as_str()?)
            .ok()?;
        serde_json::from_value(r["capture"].clone()).ok()
    })();
    let heir = m.successor.as_deref().unwrap_or("");
    let spec = m.id.starts_with("spec://");
    let draft = imgs[0]
        .get(&m.id)
        .is_some_and(|v| v["kind"] == "unaddressed");
    let known = live(imgs[0], &m.id) && (spec || draft) == (m.pass == Dse);
    let (d, reason) = capture
        .filter(|_| known)
        .map_or(UNKNOWN, |c| decide(m, imgs, &c, heir));
    let removed = !live(imgs[2], &m.id);
    let tombstone = !spec || imgs[2].get(&m.id).is_some_and(|v| v["live"] == false);
    let shape = match d {
        EssentialContract => !removed && m.id == heir,
        MergeDuplicate => removed && tombstone && live(imgs[2], heir),
        DemoteToDesign => live(imgs[2], heir) && (!removed || tombstone),
        RetireZombie | TautologyDrop => {
            removed && tombstone && (heir.is_empty() || live(imgs[2], heir))
        }
        DriftConflict | DeferUnchanged => false,
    };
    json!({"pass":m.pass,"disposition":d,"reason":reason,"eligible":d==m.disposition && shape,"successor":m.successor,"evidence":m.evidence,"external_consumers":"unknown","owner_gate":(d==DriftConflict).then_some("architectural")})
}
