//! Replay isolated reader captures without a model or access to a reader's environment.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use crate::{error::WorkflowErrorCode as Error, state::sha256};
use serde::{Deserialize, de::DeserializeOwned};
use specmark::spec;
use std::collections::{BTreeMap, BTreeSet};

const MISSING: Error = Error::BehavioralWitnessMissing;
const FILES: [&str; 3] = ["corpus.txt", "questions.json", "scope.txt"];
type Result<T> = std::result::Result<T, Error>;
fn require(condition: bool) -> Result<()> {
    condition.then_some(()).ok_or(MISSING)
}
fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    require(bytes.len() <= 4 << 20)?;
    serde_json::from_slice(bytes).map_err(|_| MISSING)
}

/// Shared raw bytes from the held case; the key is never part of a reader envelope.
pub struct Frozen<'a> {
    pub scope: &'a [u8],
    pub questions: &'a [u8],
    pub key: &'a [u8],
}
/// `corpus` comes from the held image, independently of the portable capture.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub corpus: &'a [u8],
    pub envelope: &'a [u8],
    pub answers: &'a [u8],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    key_frozen_at: String,
    key_disclosed_at: String,
    questions_sha256: String,
    scope_sha256: String,
    key_sha256: String,
    corpora: BTreeMap<String, Seal>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seal {
    // Issuer-side metadata only. Never resolve a recorded host path or use a label to select bytes.
    #[serde(rename = "label")]
    _label: String,
    #[serde(rename = "env_dir")]
    _env_dir: String,
    reader_id: String,
    dispatch_id: String,
    task_id: String,
    issued_at: String,
    sealed_at: String,
    allowed_files: Vec<String>,
    corpus_sha256: String,
    envelope_sha256: String,
    response_sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "corpus.txt")]
    corpus: String,
    #[serde(rename = "questions.json")]
    questions: String,
    #[serde(rename = "scope.txt")]
    scope: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    id: String,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    id: String,
    answer: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    id: String,
    answer: String,
    start: usize,
    end: usize,
    quote: String,
}
/// Counts for a single reading. Input bytes include the questions and scope, not transport framing.
#[derive(Debug, PartialEq, Eq)]
pub struct Grade {
    pub corpus_bytes: usize,
    pub input_bytes: usize,
    pub correct: BTreeMap<String, bool>,
}
/// A comparison, not a workflow gate receipt. Size savings never clear a lost answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Comparison {
    pub before: Grade,
    pub after: Grade,
    pub lost: Vec<String>,
}
impl Comparison {
    pub fn require_no_loss(&self) -> Result<()> {
        if self.lost.is_empty() {
            Ok(())
        } else {
            Err(Error::RatchetRegression)
        }
    }
}
fn lost_ids(before: &BTreeMap<String, bool>, after: &BTreeMap<String, bool>) -> Vec<String> {
    before
        .iter()
        .filter(|(id, was)| **was && after.get(*id) != Some(&true))
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
#[test]
fn equal_totals_do_not_cancel_a_loss() {
    let before = [("A".into(), true), ("B".into(), false)].into();
    let after = [("A".into(), false), ("B".into(), true)].into();
    assert_eq!(lost_ids(&before, &after), ["A"]);
}

fn grade(
    f: &Frozen<'_>,
    r: Reading<'_>,
    cap: &Capture,
    key: &BTreeMap<String, String>,
) -> Result<Grade> {
    require(r.answers.len() <= 4 << 20 && r.corpus.len() <= 4 << 20)?;
    let corpus = sha256(r.corpus);
    let answers = sha256(r.answers);
    let seal = cap
        .corpora
        .values()
        .find(|s| s.corpus_sha256 == corpus && s.response_sha256 == answers)
        .ok_or(MISSING)?;
    let inventory = serde_json::json!({"allowed_files": FILES, "corpus_sha256": corpus, "questions_sha256": cap.questions_sha256, "scope_sha256": cap.scope_sha256});
    require(
        seal.envelope_sha256 == sha256(&crate::state::canonical(&inventory).map_err(|_| MISSING)?),
    )?;
    let env: Envelope = parse(r.envelope)?;
    require(
        env.corpus.as_bytes() == r.corpus
            && !r.corpus.is_empty()
            && env.questions.as_bytes() == f.questions
            && env.scope.as_bytes() == f.scope,
    )?;
    require(seal.allowed_files == FILES)?;
    let mut correct = BTreeMap::new();
    for a in parse::<Vec<Answer>>(r.answers)? {
        require(
            !a.answer.trim().is_empty()
                && !a.quote.is_empty()
                && env.corpus.get(a.start..a.end) == Some(&a.quote),
        )?;
        let same = key.get(&a.id).ok_or(MISSING)? == &a.answer;
        require(correct.insert(a.id, same).is_none())?;
    }
    require(correct.len() == key.len())?;
    Ok(Grade {
        corpus_bytes: r.corpus.len(),
        input_bytes: r.corpus.len() + f.scope.len() + f.questions.len(),
        correct,
    })
}
/// Match the portable ledger against an issuer-controlled, held private directory. The caller
/// must obtain this handle from its local launcher, never from a path in candidate material.
/// The issuer stores the exact ledger under its SHA-256 name after observing capability grants,
/// session issuance, answer seals and key disclosure on one clock. Replay is read-only.
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn verify_readers(
    issuer: &vibe_safefs::Pinned,
    ledger: &[u8],
    f: &Frozen<'_>,
    before: Reading<'_>,
    after: Reading<'_>,
) -> Result<Comparison> {
    require(ledger.len() <= 4 << 20)?;
    let receipt = issuer
        .read_private_metadata(&sha256(ledger), 4 << 20)
        .map_err(|_| MISSING)?;
    require(receipt.as_deref() == Some(ledger))?;
    compare(ledger, f, before, after)
}

/// Offline replay with an issuer digest pinned by the verifier, not in the portable material.
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn replay_readers(
    issuer_pin: &str,
    ledger: &[u8],
    f: &Frozen<'_>,
    before: Reading<'_>,
    after: Reading<'_>,
) -> Result<Comparison> {
    require(ledger.len() <= 4 << 20 && sha256(ledger) == issuer_pin)?;
    compare(ledger, f, before, after)
}

// Fixed-width UTC seconds sort chronologically; reject offsets, fractions and invalid dates.
fn utc(s: &str) -> bool {
    s.len() == 20
        && s.as_bytes().get(10) == Some(&b'T')
        && s.ends_with('Z')
        && s.parse::<toml::value::Datetime>().is_ok()
}

fn compare(
    ledger: &[u8],
    f: &Frozen<'_>,
    before: Reading<'_>,
    after: Reading<'_>,
) -> Result<Comparison> {
    let cap: Capture = parse(ledger)?;
    require(
        !f.scope.is_empty()
            && utc(&cap.key_frozen_at)
            && utc(&cap.key_disclosed_at)
            && cap.scope_sha256 == sha256(f.scope)
            && cap.questions_sha256 == sha256(f.questions)
            && cap.key_sha256 == sha256(f.key),
    )?;
    let (mut readers, mut dispatches, mut tasks, mut envelopes) = (
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
    );
    for s in cap.corpora.values() {
        require(
            utc(&s.issued_at)
                && utc(&s.sealed_at)
                && cap.key_frozen_at < s.issued_at
                && s.issued_at < s.sealed_at
                && s.sealed_at < cap.key_disclosed_at
                && !s.reader_id.trim().is_empty()
                && readers.insert(&s.reader_id)
                && !s.dispatch_id.trim().is_empty()
                && dispatches.insert(&s.dispatch_id)
                && !s.task_id.trim().is_empty()
                && tasks.insert(&s.task_id)
                && envelopes.insert(&s.envelope_sha256),
        )?;
    }
    require(before.corpus != after.corpus)?;
    let mut ids = BTreeSet::new();
    for q in parse::<Vec<Question>>(f.questions)? {
        require(!q.id.trim().is_empty() && !q.text.trim().is_empty() && ids.insert(q.id))?;
    }
    let mut key = BTreeMap::new();
    for k in parse::<Vec<Expected>>(f.key)? {
        require(
            ids.contains(&k.id)
                && !k.answer.trim().is_empty()
                && key.insert(k.id, k.answer).is_none(),
        )?;
    }
    require(!ids.is_empty() && key.len() == ids.len())?;
    let before = grade(f, before, &cap, &key)?;
    let after = grade(f, after, &cap, &key)?;
    let lost = lost_ids(&before.correct, &after.correct);
    Ok(Comparison {
        before,
        after,
        lost,
    })
}
