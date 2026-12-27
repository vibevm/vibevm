#![deny(unsafe_code)]
use super::{
    Forge, ForgeError as E, Project, Route,
    ci::{Check, Rollup},
    circuit::{Client, Method},
    workflow::{State, preflight},
};
use serde_json::{Value, json};

fn prefix(c: &Client<'_>) -> Result<String, E> {
    if c.project.kind != Forge::GitLab {
        return Err(E::Unavailable);
    }
    Ok(format!("projects/{}", c.project.slug().replace('/', "%2F")))
}
pub struct Checkout<'a> {
    pub branch: &'a str,
    pub head: &'a str,
    pub default_branch: &'a str,
    pub source: u64,
    pub target: u64,
    pub rebase_equivalent: bool,
}
pub fn discover(c: &mut Client<'_>, work: &Checkout<'_>) -> Result<Option<Value>, E> {
    let branch = work
        .branch
        .strip_prefix("refs/heads/")
        .unwrap_or(work.branch);
    if branch.is_empty() {
        return Ok(None);
    }
    if work.source == 0 || work.target == 0 {
        return Err(E::Invalid);
    }
    let root = format!("{}/merge_requests", prefix(c)?);
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("source_branch", branch)
        .finish();
    let rows = c.pages(
        &format!("{root}?state=all&{query}&order_by=updated_at&sort=desc"),
        100,
    )?;
    let matches = |v: &Value| {
        v["source_project_id"] == work.source
            && v["target_project_id"] == work.target
            && v["source_branch"] == branch
    };
    let active = |v: &Value| matches!(v["state"].as_str(), Some("opened" | "locked"));
    let Some(candidate) = rows
        .iter()
        .filter(|v| {
            matches(v)
                && (active(v)
                    || branch != work.default_branch
                        && matches!(v["state"].as_str(), Some("merged" | "closed")))
        })
        .max_by_key(|v| (active(v), v["updated_at"].as_str()))
    else {
        return Ok(None);
    };
    let id = candidate["iid"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(E::Invalid)?;
    let mut mr = c.json(Method::Get, &format!("{root}/{id}"), None)?;
    if !matches(&mr) || mr["iid"] != id {
        return Err(E::Conflict);
    }
    if !active(&mr) {
        if branch == work.default_branch
            || !matches!(mr["state"].as_str(), Some("merged" | "closed"))
        {
            return Ok(None);
        }
        if mr["sha"] != work.head && !(mr["state"] == "merged" && work.rebase_equivalent) {
            match c.pages(&format!("{root}/{id}/commits"), 100) {
                Ok(rows) if rows.iter().any(|r| r["id"] == work.head) => (),
                Err(_) if mr["state"] == "closed" => (),
                _ => return Ok(None),
            }
        }
    }
    mr["project_id"] = work.target.into();
    Ok(Some(mr))
}
pub fn state(mr: &Value) -> State {
    if mr["state"] == "merged" {
        return State::Merged;
    }
    if mr["state"] == "closed" {
        return State::Closed;
    }
    if mr["has_conflicts"] == true {
        return State::Conflicting;
    }
    if mr["state"] != "opened"
        || mr["draft"]
            .as_bool()
            .or_else(|| mr["work_in_progress"].as_bool())
            .unwrap_or_else(|| mr["title"].as_str().is_some_and(|s| s.starts_with("WIP:")))
    {
        return State::Blocked;
    }
    match mr["detailed_merge_status"].as_str() {
        Some("mergeable") => State::Ready,
        Some("not_approved" | "requested_changes" | "discussions_not_resolved") => {
            State::ReviewRequired
        }
        Some("conflict") => State::Conflicting,
        Some("ci_still_running") => State::Pending,
        Some("ci_must_pass") => State::ChecksFailing,
        _ => State::Blocked,
    }
}
pub fn create(
    c: &mut Client<'_>,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<Value, E> {
    preflight(branch, base, title, false)?;
    let root = format!("{}/merge_requests", prefix(c)?);
    let title = if draft && !title.starts_with("Draft:") {
        format!("Draft: {title}")
    } else {
        title.into()
    };
    c.json(
        Method::Post,
        &root,
        Some(
            &json!({"source_branch":branch,"target_branch":base,"title":title,"description":body}),
        ),
    )
}
pub fn set_draft(c: &mut Client<'_>, iid: u64, title: &str, draft: bool) -> Result<Value, E> {
    let mut clean = title.trim();
    for mark in ["Draft:", "WIP:", "[Draft]", "(WIP)"] {
        clean = clean.strip_prefix(mark).unwrap_or(clean).trim()
    }
    if clean.is_empty() || iid == 0 {
        return Err(E::Invalid);
    }
    let title = if draft {
        format!("Draft: {clean}")
    } else {
        clean.to_string()
    };
    c.json(
        Method::Put,
        &format!("{}/merge_requests/{iid}", prefix(c)?),
        Some(&json!({"title":title})),
    )
}
#[derive(Clone, Copy)]
pub enum Merge {
    Merge,
    Squash,
    Rebase,
    AfterChecks,
}
pub fn merge(
    c: &mut Client<'_>,
    iid: u64,
    expected: &str,
    checks: &Rollup,
    method: Merge,
) -> Result<Value, E> {
    let root = format!("{}/merge_requests/{iid}", prefix(c)?);
    let mr = c.json(Method::Get, &root, None)?;
    let current = mr["sha"].as_str().ok_or(E::Invalid)?;
    if mr["iid"] != iid
        || iid == 0
        || current != expected
        || checks.head != expected
        || !super::oid(expected)
    {
        return Err(E::Conflict);
    }
    let scheduled = matches!(method, Merge::AfterChecks);
    let pending = matches!(checks.state(), Check::Queued | Check::Running);
    if !(scheduled && pending && matches!(state(&mr), State::Pending | State::Ready))
        && (state(&mr) != State::Ready || checks.gate(expected, current, false).is_err())
    {
        return Err(E::Conflict);
    }
    let mut data = json!({"sha":expected,"squash":matches!(method,Merge::Squash)});
    if scheduled {
        data["auto_merge"] = true.into()
    }
    if matches!(method, Merge::Rebase) {
        data["merge_method"] = "rebase".into()
    }
    c.json(Method::Put, &format!("{root}/merge"), Some(&data))
}
pub fn discussions(c: &mut Client<'_>, iid: u64) -> Result<Vec<Value>, E> {
    let mut rows = c.pages(
        &format!("{}/merge_requests/{iid}/discussions", prefix(c)?),
        100,
    )?;
    rows.retain_mut(|d| {
        if d["individual_note"] == true {
            return false;
        }
        let Some(notes) = d["notes"].as_array_mut() else {
            return false;
        };
        notes.retain(|n| n["system"] != true);
        for n in notes.iter_mut() {
            let pos = &n["position"];
            let left = pos["new_line"].is_null();
            let line = pos[if left { "old_line" } else { "new_line" }].clone();
            if line.is_number() {
                n["line"] = line;
                n["side"] = if left { "LEFT" } else { "RIGHT" }.into()
            }
        }
        !notes.is_empty()
    });
    Ok(rows)
}
pub fn approved(c: &mut Client<'_>, iid: u64) -> Result<bool, E> {
    let root = format!("{}/merge_requests/{iid}", prefix(c)?);
    let summary = c.json(Method::Get, &format!("{root}/approvals"), None)?;
    let rules = c.json(Method::Get, &format!("{root}/approval_state"), None)?;
    Ok(summary["approved"] == true
        && rules["rules"]
            .as_array()
            .ok_or(E::Incomplete)?
            .iter()
            .all(|r| r["approvals_required"] == 0 || r["approved"] == true))
}
pub fn issues(
    c: &mut Client<'_>,
    state: &str,
    search: &str,
    assigned: bool,
) -> Result<Vec<Value>, E> {
    if !matches!(state, "opened" | "closed" | "all") || search.len() > 2048 {
        return Err(E::Invalid);
    }
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    q.append_pair("state", state)
        .append_pair("order_by", "updated_at")
        .append_pair("sort", "desc");
    if assigned {
        q.append_pair("scope", "assigned_to_me");
    }
    if let Some(n) = search
        .strip_prefix('#')
        .filter(|n| n.parse::<u64>().is_ok_and(|n| n > 0))
    {
        q.append_pair("iids[]", n);
    } else if !search.is_empty() {
        q.append_pair("search", search);
    }
    c.pages(&format!("{}/issues?{}", prefix(c)?, q.finish()), 100)
}
pub fn work_item(c: &mut Client<'_>, iid: u64) -> Result<(Value, Vec<Value>), E> {
    let path = format!("{}/issues/{iid}", prefix(c)?);
    let item = c.json(Method::Get, &path, None)?;
    if item["iid"] != iid {
        return Err(E::Invalid);
    }
    Ok((item, c.pages(&format!("{path}/notes"), 100)?))
}
pub fn todos(c: &mut Client<'_>) -> Result<Vec<Value>, E> {
    prefix(c)?;
    let v = c.json(Method::Get, "todos?state=pending&per_page=50", None)?;
    Ok(v.as_array()
        .ok_or(E::Invalid)?
        .iter()
        .take(50)
        .cloned()
        .collect())
}

pub(super) fn route(p: &Project, n: u32) -> Route {
    let path = format!("projects/{}/merge_requests/{n}", p.repo.replace('/', "%2F"));
    (
        Some("glab"),
        vec!["api".into(), "--hostname".into(), p.host(), path.clone()],
        path,
        "GITLAB_TOKEN",
        "application/json",
    )
}

#[path = "pipeline.rs"]
pub mod pipeline;
