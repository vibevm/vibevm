#![deny(unsafe_code)]
use super::*;
use std::collections::{BTreeMap, VecDeque};
use subtle::ConstantTimeEq;
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    Forge,
    Git,
    Agent,
    Webhook,
}
const WATCH: &[&str] = &[
    "pr.conflicted",
    "pr.merged",
    "pr.closed",
    "pr.review",
    "pr.review-comment",
    "pr.comment",
    "ci.finished",
    "ci.passed",
    "ci.failed",
];
pub fn source_kind(event: &str) -> Checked<Source> {
    match event {
        "pr.opened"
        | "pr.pushed"
        | "pr.ready"
        | "pr.review-requested"
        | "pr.assigned"
        | "pr.label"
        | "issue.opened"
        | "issue.closed"
        | "issue.comment"
        | "workflow.finished" => Ok(Source::Forge),
        v if WATCH.contains(&v) => Ok(Source::Forge),
        "git.push" | "git.commit" | "git.tag" | "git.merge" => Ok(Source::Git),
        "agent.finished" | "agent.asks" | "agent.failed" => Ok(Source::Agent),
        "webhook" => Ok(Source::Webhook),
        _ => Err("unfireable: unsupported event"),
    }
}
#[derive(Default)]
pub struct Events {
    pending: BTreeMap<(String, String), (String, usize)>,
}
impl Events {
    pub fn record(
        &mut self,
        rule: &Rule,
        event: &str,
        subject: &str,
        payload: &str,
        available: bool,
    ) -> Checked<()> {
        source_kind(event)?;
        if !available {
            return Err("unfireable: source unavailable");
        }
        if rule
            .meta
            .tracker
            .as_ref()
            .is_some_and(|tracker| !subject.starts_with(&format!("{tracker}:")))
        {
            return Err("different tracker");
        }
        if !rule.meta.on.iter().any(|e| e == event)
            || subject.is_empty()
            || subject.len() > 512
            || payload.len() > 65536
        {
            return Err("event mismatch");
        }
        let key = (event.to_string(), subject.to_string());
        if self.pending.len() >= 1024 && !self.pending.contains_key(&key) {
            return Err("queue full");
        }
        let entry = self.pending.entry(key).or_default();
        entry.0 = serde_json::to_string(&crate::sessions::history::redact(payload)).unwrap();
        entry.1 += 1;
        Ok(())
    }
    pub fn drain(&mut self, settled: bool) -> BTreeMap<(String, String), (String, usize)> {
        if settled {
            std::mem::take(&mut self.pending)
        } else {
            BTreeMap::new()
        }
    }
}
// Wire format: HMAC-SHA256(key, ASCII(timestamp) || '.' || raw request bytes).
fn mac(key: &[u8], stamp: &str, body: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key))
    } else {
        block[..key.len()].copy_from_slice(key)
    }
    let inner = Sha256::new()
        .chain_update(block.map(|x| x ^ 0x36))
        .chain_update(stamp)
        .chain_update(b".")
        .chain_update(body)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|x| x ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}
#[derive(Default)]
pub struct Webhook {
    calls: VecDeque<(i64, [u8; 32])>,
}
impl Webhook {
    /// One instance per hook. The owning host supplies the secret, never a request parameter.
    pub fn verify(
        &mut self,
        key: &[u8],
        headers: &[(&str, &str)],
        body: &[u8],
        now: i64,
        cap: usize,
    ) -> Checked<()> {
        const DENIED: &str = "webhook refused";
        let header = |name: &str| {
            let mut all = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name));
            let val = all.next().ok_or(DENIED)?.1;
            if all.next().is_some() {
                return Err(DENIED);
            }
            Ok(val)
        };
        if key.is_empty()
            || body.len() > 1048576
            || !(1..=200).contains(&cap)
            || headers
                .iter()
                .any(|(k, _)| k.to_ascii_lowercase().contains("secret"))
        {
            return Err(DENIED);
        }
        let stamp = header("X-Vibe-Timestamp")?;
        let ts = stamp.parse::<i64>().map_err(|_| DENIED)?;
        if ts.to_string() != stamp || now.abs_diff(ts) > 300 {
            return Err(DENIED);
        }
        let hex = header("X-Vibe-Signature-256")?
            .strip_prefix("sha256=")
            .ok_or(DENIED)?;
        if hex.len() != 64 || !hex.is_ascii() {
            return Err(DENIED);
        }
        let mut got = [0; 32];
        for (i, b) in got.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| DENIED)?;
        }
        if !bool::from(mac(key, stamp, body).ct_eq(&got)) {
            return Err(DENIED);
        }
        self.calls.retain(|(t, _)| now.saturating_sub(*t) < 3600);
        if self.calls.iter().any(|(_, v)| bool::from(v.ct_eq(&got))) {
            return Err(DENIED);
        }
        if self.calls.len() >= cap {
            return Err("hourly call limit reached");
        }
        self.calls.push_back((now, got));
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recipient {
    Ready,
    Working,
    Asking,
    Unknown,
    Sleeping,
}
#[derive(PartialEq, Eq, Debug)]
pub enum Delivery {
    Hold,
    Event(String),
    Deadline,
    Expired(String),
    Done,
}
#[derive(Serialize, Deserialize)]
pub struct Wait {
    owner: String,
    pr: String,
    by: Option<i64>,
    expires: i64,
    pending: Option<String>,
    claimed: bool,
    done: bool,
    retries: u8,
}
fn pr_id(s: &str) -> Checked<String> {
    let re=regex::Regex::new(r"^(?:https://[a-zA-Z0-9.-]+/)?([\w.-]+/[\w.-]+)(?:#|/pull/|/pulls/|/-/merge_requests/)([1-9][0-9]*)$").unwrap();
    let m = re.captures(s).ok_or("invalid PR")?;
    Ok(format!("{}#{}", &m[1], &m[2]))
}
impl Wait {
    pub fn create(
        c: Caller,
        agent: &str,
        own_pr: &str,
        target: &str,
        pr: &str,
        now: i64,
        once: bool,
        by: Option<i64>,
    ) -> Checked<Self> {
        let pr = pr_id(pr)?;
        if c != Caller::Owner
            && (c != Caller::Agent || target != agent || agent.is_empty() || pr != pr_id(own_pr)?)
        {
            return Err("Person only: automations");
        }
        let expires = now.checked_add(7 * 86400).ok_or("invalid time")?;
        if !once || by.is_some_and(|t| t <= now || t > expires) {
            return Err("expected --once with future --by within seven days");
        }
        Ok(Self {
            owner: agent.into(),
            pr,
            by,
            expires,
            pending: None,
            claimed: false,
            done: false,
            retries: 0,
        })
    }
    pub fn watch_pr(
        c: Caller,
        agent: &str,
        own: &str,
        pr: &str,
        now: i64,
        by: Option<i64>,
        duration: Option<&str>,
    ) -> Checked<Self> {
        let deadline = match (by, duration) {
            (Some(_), Some(_)) => return Err("choose --by or --for"),
            (Some(t), None) => t,
            (None, d) => {
                let re = regex::Regex::new(r"^(?:([0-9]{1,3})h)?(?:([0-9]{1,4})m)?$").unwrap();
                let m = re.captures(d.unwrap_or("2h")).ok_or("invalid duration")?;
                let part = |i: usize| m.get(i).map_or(0, |v| v.as_str().parse::<i64>().unwrap());
                now.checked_add(part(1) * 3600 + part(2) * 60)
                    .ok_or("invalid duration")?
            }
        };
        Self::create(c, agent, own, agent, pr, now, true, Some(deadline))
    }
    pub fn cancel(&mut self, c: Caller, id: &str) -> Checked<()> {
        if c != Caller::Owner && !(c == Caller::Agent && !id.is_empty() && self.owner == id) {
            return Err("Person only: automations");
        }
        self.done = true;
        Ok(())
    }
    pub fn poll(&mut self, now: i64, event: Option<(&str, &str)>, state: Recipient) -> Delivery {
        if self.done {
            return Delivery::Done;
        }
        if self.claimed {
            return Delivery::Hold;
        }
        if self.pending.is_none() {
            if self.by.is_some_and(|t| now >= t) {
                self.pending = Some(String::new())
            } else if now >= self.expires {
                self.done = true;
                return Delivery::Expired(format!(
                    "Wait expired: {} did not occur within 7 days",
                    self.pr
                ));
            } else if let Some((pr, e)) = event
                && WATCH.contains(&e)
                && pr_id(pr).as_ref() == Ok(&self.pr)
            {
                self.pending = Some(e.into())
            }
        }
        if state != Recipient::Ready {
            return Delivery::Hold;
        }
        let Some(e) = &self.pending else {
            return Delivery::Hold;
        };
        self.claimed = true;
        if e.is_empty() {
            Delivery::Deadline
        } else {
            Delivery::Event(e.clone())
        }
    }
    pub fn finish(&mut self, transient: bool) {
        if self.claimed {
            self.claimed = false;
            self.retries += 1;
            self.done = !transient || self.retries >= 3;
        }
    }
}
