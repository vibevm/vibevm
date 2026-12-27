#![deny(unsafe_code)]
//! A neutral badge is not proof of a complete observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Check {
    Passed,
    Failed,
    OptionalFailure,
    Queued,
    Running,
    Neutral,
    Unknown,
}
impl Check {
    pub fn parse(status: &str, optional: bool) -> Self {
        match status.to_ascii_lowercase().as_str() {
            "success" => Self::Passed,
            "failed" | "failure" if optional => Self::OptionalFailure,
            "failed" | "failure" | "warning" | "error" | "stale" | "startup_failure"
            | "action_required" | "cancelled" | "canceled" | "canceling" | "timed_out" => {
                Self::Failed
            }
            "pending"
            | "queued"
            | "created"
            | "expected"
            | "waiting"
            | "requested"
            | "scheduled"
            | "waiting_for_callback"
            | "waiting_for_resource"
            | "preparing" => Self::Queued,
            "in_progress" | "running" => Self::Running,
            "manual" | "skipped" | "neutral" => Self::Neutral,
            _ => Self::Unknown,
        }
    }
}
#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Rollup {
    pub head: String,
    pub complete: bool,
    pub checks: Vec<Check>,
}
impl Rollup {
    pub fn state(&self) -> Check {
        if !self.complete || self.checks.contains(&Check::Unknown) {
            Check::Unknown
        } else {
            [Check::Failed, Check::Running, Check::Queued, Check::Passed]
                .into_iter()
                .find(|c| self.checks.contains(c))
                .unwrap_or(Check::Neutral)
        }
    }
    pub fn summary(&self, ru: bool) -> String {
        let n = self.checks.len();
        if self.state() == Check::Unknown {
            return if ru {
                "Проверки прочитаны не полностью"
            } else {
                "Checks incomplete"
            }
            .into();
        }
        if n == 0 {
            return if ru {
                "Проверок CI нет"
            } else {
                "No CI checks"
            }
            .into();
        }
        let count = |status| self.checks.iter().filter(|&&s| s == status).count();
        let ok = count(Check::Passed);
        let optional = count(Check::OptionalFailure);
        let mut line = if ru {
            format!("проверки: {ok} из {n} прошли")
        } else {
            format!("checks: {ok} of {n} passed")
        };
        if optional > 0 {
            line += &if ru {
                format!(", {optional} необязательная упала")
            } else {
                format!(", {optional} optional failed")
            }
        }
        line
    }
    pub fn gate(&self, expected: &str, current: &str, ru: bool) -> Result<(), String> {
        let valid =
            |s: &str| (7..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit());
        let incomplete = || {
            if ru {
                "Слияние недоступно: проверки прочитаны не полностью · Обновить"
            } else {
                "Merge unavailable: checks were not read completely · Refresh"
            }
            .to_string()
        };
        if !valid(expected) || !valid(current) {
            return Err(incomplete());
        }
        if expected != current {
            let (a, b) = (&expected[..7], &current[..7]);
            return Err(if ru {
                format!("Слияние недоступно: коммит сменился после проверки (был {a}, стал {b})")
            } else {
                format!("Merge unavailable: head changed after checks (was {a}, now {b})")
            });
        }
        if self.head != expected || !super::oid(expected) {
            return Err(incomplete());
        }
        let n = self.checks.len();
        match self.state() {
            Check::Unknown => Err(incomplete()),
            Check::Failed => {
                let f = self.checks.iter().filter(|&&s| s == Check::Failed).count();
                Err(if ru {
                    format!("Слияние недоступно: упали проверки ({f} из {n}) · Исправить")
                } else {
                    format!("Merge unavailable: checks failed ({f} of {n}) · Fix")
                })
            }
            Check::Running | Check::Queued => {
                let p = self
                    .checks
                    .iter()
                    .filter(|s| matches!(s, Check::Running | Check::Queued))
                    .count();
                Err(if ru {
                    format!("Слияние недоступно: проверки ещё идут ({p} из {n})")
                } else {
                    format!("Merge unavailable: checks still running ({p} of {n})")
                })
            }
            _ => Ok(()),
        }
    }
}
/// Keep a bounded tail, dropping terminal escapes and section metadata.
pub fn excerpt(trace: &[u8]) -> String {
    let text = String::from_utf8_lossy(&trace[trace.len().saturating_sub(512 * 1024)..]);
    let mut chars = text.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next() == Some('[') {
                chars.by_ref().find(|c| ('@'..='~').contains(c));
            }
        } else if !c.is_control() || c == '\n' {
            out.push(c)
        }
    }
    let mut rows = out
        .lines()
        .filter(|l| !l.contains("section_start:") && !l.contains("section_end:"))
        .rev()
        .take(40)
        .collect::<Vec<_>>();
    rows.reverse();
    let s = rows.join("\n");
    s[s.ceil_char_boundary(s.len().saturating_sub(12000))..].into()
}
pub struct Composer {
    pub recipient: Option<String>,
    pub message: String,
}
pub fn fix(
    active: bool,
    owner: Option<&str>,
    prompt: &str,
    name: &str,
    status: &str,
    link: &str,
    trace: Option<&[u8]>,
) -> Option<Composer> {
    if !active {
        return None;
    }
    let mut message = format!("{prompt}\n{name}: {status}");
    if super::markdown::safe_url(link) {
        message.push_str(&format!("\n{link}"))
    }
    if let Some(log) = trace {
        message.push('\n');
        message.push_str(&excerpt(log))
    }
    Some(Composer {
        recipient: owner.map(String::from),
        message,
    })
}

#[derive(Clone, Debug)]
pub struct Detail {
    pub name: String,
    pub state: Check,
    pub url: Option<String>,
    pub summary: Option<String>,
    pub excerpt: Option<String>,
}
impl Detail {
    pub(crate) fn new(
        name: &str,
        state: Check,
        link: Option<&str>,
        summary: Option<&str>,
        trace: Option<&str>,
    ) -> Self {
        Self {
            name: name.chars().take(256).collect(),
            state,
            url: link
                .filter(|s| s.len() <= 2048 && super::markdown::safe_url(s))
                .map(str::to_owned),
            summary: summary.map(|s| s.chars().take(512).collect()),
            excerpt: trace.map(|s| excerpt(s.as_bytes())),
        }
    }
}

pub(super) fn github_page(
    v: &serde_json::Value,
    status: bool,
    checks: &mut Rollup,
    details: &mut Vec<Detail>,
) -> Result<(), super::ForgeError> {
    use super::ForgeError as E;
    let rows = v[if status { "statuses" } else { "check_runs" }]
        .as_array()
        .ok_or(E::Incomplete)?;
    if status && v["sha"].as_str().is_some_and(|s| s != checks.head) {
        return Err(E::Conflict);
    }
    for row in rows {
        let (name, value, url, summary, trace) = if status {
            (
                &row["context"],
                &row["state"],
                &row["target_url"],
                &row["description"],
                None,
            )
        } else {
            if row["head_sha"] != checks.head {
                return Err(E::Conflict);
            }
            let value = if row["status"] == "completed" {
                &row["conclusion"]
            } else {
                &row["status"]
            };
            (
                &row["name"],
                value,
                &row["details_url"],
                &row["output"]["summary"],
                row["output"]["text"].as_str(),
            )
        };
        let name = name
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .ok_or(E::Incomplete)?;
        let check = match value.as_str().ok_or(E::Incomplete)? {
            "action_required" => Check::Queued,
            "skipped" => Check::Passed,
            s => Check::parse(s, false),
        };
        details.push(Detail::new(
            name,
            check,
            url.as_str(),
            summary.as_str(),
            trace,
        ));
        checks.checks.push(check);
    }
    if v["total_count"].as_u64() != Some(rows.len() as u64) {
        return Err(E::Incomplete);
    }
    Ok(())
}
#[test]
fn forge_partial_details_never_go_green() {
    use serde_json::json;
    let mut r = Rollup {
        head: "abc".into(),
        ..Default::default()
    };
    let mut details = vec![];
    let mut page = json!({"total_count":2,"check_runs":[{"name":"unit","status":"completed","conclusion":"success","head_sha":"abc","output":{"text":"z".repeat(13000)}}]});
    r.complete = github_page(&page, false, &mut r, &mut details).is_ok();
    assert_eq!(r.state(), Check::Unknown);
    assert_eq!(details[0].excerpt.as_ref().unwrap().len(), 12000);
    page["total_count"] = 1.into();
    r.checks.clear();
    details.clear();
    r.complete = github_page(&page, false, &mut r, &mut details).is_ok();
    assert_eq!(r.state(), Check::Passed);
    let statuses = json!({"total_count":1,"statuses":[{"context":"integration","state":"pending","description":"queued"}]});
    github_page(&statuses, true, &mut r, &mut details).unwrap();
    assert_eq!(r.state(), Check::Queued);
    assert_eq!(details[1].summary.as_deref(), Some("queued"));
}
