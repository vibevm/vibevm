#![deny(unsafe_code)]
//! Shared Gitea, Forgejo and GitVerse review operations.
use super::{
    Forge, ForgeError as E, Project, Route,
    auth::Identity,
    ci::{Check, Rollup},
    circuit::{Client, Method},
    workflow::preflight,
};
use serde_json::{Value, json};
fn root(c: &Client<'_>) -> Result<String, E> {
    if !matches!(c.project.kind, Forge::Gitea | Forge::GitVerse) {
        return Err(E::Unavailable);
    }
    Ok(format!("repos/{}", c.project.slug()))
}
#[derive(Default)]
pub struct Scan {
    snapshot: Option<(Identity, u64, Vec<Value>)>,
}
impl Scan {
    pub fn invalidate(&mut self) {
        self.snapshot = None
    }
    pub fn discover(
        &mut self,
        c: &mut Client<'_>,
        branch: &str,
        source: &str,
        refresh: bool,
    ) -> Result<Option<Value>, E> {
        let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
        if branch.is_empty() {
            return Ok(None);
        }
        let path = format!("{}/pulls?state=all&sort=recentupdate", root(c)?);
        if refresh
            || !self.snapshot.as_ref().is_some_and(|(id, time, _)| {
                id == c.identity && c.now.checked_sub(*time).is_some_and(|d| d < 15)
            })
        {
            self.snapshot = None;
            let rows = c.pages(&path, 50)?;
            self.snapshot = Some((c.identity.clone(), c.now, rows))
        }
        let rows = &self.snapshot.as_ref().ok_or(E::Incomplete)?.2;
        Ok(rows
            .iter()
            .filter(|v| {
                v["head"]["ref"] == branch
                    && v["head"]["repo"]["full_name"] == source
                    && v["number"].as_u64().is_some_and(|n| n > 0)
            })
            .max_by_key(|v| (v["state"] == "open", v["updated_at"].as_str()))
            .cloned())
    }
    pub fn create(
        &mut self,
        c: &mut Client<'_>,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<Value, E> {
        preflight(head, base, title, false)?;
        let mut data = json!({"base":base,"head":head,"title":title,"body":body});
        if draft {
            if c.project.kind == Forge::GitVerse {
                return Err(E::Unavailable);
            } else if !["wip:", "[wip]"]
                .iter()
                .any(|w| title.to_ascii_lowercase().starts_with(w))
            {
                data["title"] = format!("WIP: {title}").into()
            }
        }
        let v = c.json(Method::Post, &format!("{}/pulls", root(c)?), Some(&data))?;
        self.invalidate();
        Ok(v)
    }
}
pub fn status(c: &mut Client<'_>, head: &str) -> Result<Rollup, E> {
    if !super::oid(head) {
        return Err(E::Invalid);
    }
    let v = c.json(
        Method::Get,
        &format!("{}/commits/{head}/status", root(c)?),
        None,
    )?;
    Ok(combined(head, &v))
}
pub fn combined(head: &str, v: &Value) -> Rollup {
    let mut r = Rollup {
        head: head.into(),
        ..Default::default()
    };
    if v["sha"].as_str().is_some_and(|sha| sha != head) {
        return r;
    }
    let Some(rows) = v["statuses"].as_array() else {
        return r;
    };
    if v["total_count"]
        .as_u64()
        .is_some_and(|n| n != rows.len() as u64)
    {
        return r;
    }
    r.complete = true;
    for row in rows {
        r.checks.push(Check::parse(
            row["status"]
                .as_str()
                .or_else(|| row["state"].as_str())
                .unwrap_or_default(),
            false,
        ))
    }
    if !rows.is_empty()
        && let Some(s) = v["state"].as_str()
    {
        let check = Check::parse(s, false);
        if matches!(check, Check::Queued | Check::Failed | Check::Unknown)
            && !r.checks.contains(&check)
        {
            r.checks.push(check)
        }
    }
    r
}
pub(super) fn route(p: &Project, n: u32) -> Route {
    let path = format!("repos/{}/pulls/{n}", p.repo);
    (
        Some("tea"),
        vec!["api".into(), "--login".into(), p.host(), format!("/{path}")],
        path,
        "GITEA_TOKEN",
        "application/json",
    )
}
