#![deny(unsafe_code)]
use super::{Check, Client, E, Method, Rollup, Value, prefix};
use std::collections::HashSet;
use url::Url;
#[derive(Debug)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub project: Option<String>,
    pub check: Check,
}
pub struct Graph {
    pub jobs: Vec<Job>,
    pub rollup: Rollup,
}
fn status(v: &Value) -> Check {
    Check::parse(
        v["status"].as_str().unwrap_or_default(),
        v["allow_failure"] == true,
    )
}
fn child_project(c: &Client<'_>, v: &Value) -> Option<String> {
    if let Some(raw) = v["web_url"].as_str() {
        let url = Url::parse(raw).ok()?;
        if url.origin() != c.project.web.origin() {
            return None;
        }
        let base = c
            .project
            .api_url()
            .path()
            .trim_end_matches('/')
            .strip_suffix("/api/v4")
            .unwrap_or("");
        let (slug, _) = url
            .path()
            .strip_prefix(base)?
            .trim_start_matches('/')
            .split_once("/-/pipelines/")?;
        if !slug.contains('/') || !slug.split('/').all(super::super::segment) {
            return None;
        }
        return Some(slug.into());
    }
    v["project_id"]
        .as_u64()
        .filter(|n| *n > 0)
        .map(|id| id.to_string())
}
fn jobs(c: &mut Client<'_>, project: &str, id: u64) -> Result<Vec<Job>, E> {
    let path = format!(
        "projects/{}/pipelines/{id}/jobs",
        project.replace('/', "%2F")
    );
    c.pages(&path, 100)?
        .iter()
        .map(|row| {
            Ok(Job {
                id: row["id"].as_u64().filter(|n| *n > 0).ok_or(E::Incomplete)?,
                name: row["name"].as_str().ok_or(E::Incomplete)?.into(),
                project: (project != c.project.slug()).then(|| project.to_string()),
                check: status(row),
            })
        })
        .collect()
}
pub fn graph(c: &mut Client<'_>, pipeline: &Value, head: &str) -> Result<Graph, E> {
    let root = prefix(c)?;
    let id = pipeline["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(E::Invalid)?;
    let mut result = Graph {
        jobs: vec![],
        rollup: Rollup {
            head: head.into(),
            ..Default::default()
        },
    };
    if pipeline["sha"] != head || !super::super::oid(head) {
        return Ok(result);
    }
    let mut rows = match jobs(c, c.project.slug(), id) {
        Ok(rows) => rows,
        Err(_) => return Ok(result),
    };
    let Ok(bridges) = c.pages(&format!("{root}/pipelines/{id}/bridges"), 100) else {
        return Ok(result);
    };
    let mut visited = HashSet::new();
    let mut complete = true;
    for bridge in bridges {
        let child = &bridge["downstream_pipeline"];
        let name = bridge["name"].as_str().unwrap_or_default();
        let mut collapsed = false;
        if let Some((project, id)) =
            child_project(c, child).zip(child["id"].as_u64().filter(|n| *n > 0))
            && visited.len() < 20
            && visited.insert((project.clone(), id))
        {
            match jobs(c, &project, id) {
                Ok(mut children) => {
                    collapsed = children.iter().any(|j| j.name == name);
                    rows.append(&mut children)
                }
                Err(E::Incomplete) => return Ok(result),
                Err(_) => complete = false,
            }
        } else if !child.is_null() {
            complete = false
        }
        if !collapsed {
            rows.push(Job {
                id: 0,
                name: name.into(),
                project: None,
                check: if child["status"].is_string() {
                    status(child)
                } else {
                    status(&bridge)
                },
            })
        }
    }
    let mut seen = HashSet::new();
    rows.retain(|j| j.id == 0 || seen.insert(j.id));
    result.rollup.checks = rows.iter().map(|j| j.check).collect();
    let pipeline_status = status(pipeline);
    if !matches!(pipeline_status, Check::Passed | Check::Neutral)
        && !result.rollup.checks.contains(&pipeline_status)
    {
        result.rollup.checks.push(pipeline_status)
    }
    result.jobs = rows;
    result.rollup.complete = complete;
    Ok(result)
}
fn job_path(c: &Client<'_>, job: &Job) -> Result<String, E> {
    prefix(c)?;
    let project = job.project.as_deref().unwrap_or(c.project.slug());
    if job.id == 0 || !project.split('/').all(super::super::segment) {
        return Err(E::Invalid);
    }
    Ok(format!(
        "projects/{}/jobs/{}",
        project.replace('/', "%2F"),
        job.id
    ))
}
pub fn trace(c: &mut Client<'_>, job: &Job) -> Result<String, E> {
    let path = job_path(c, job)?;
    let r = c.send(Method::Get, &format!("{path}/trace"), None)?;
    Ok(super::super::ci::excerpt(&r.body))
}
pub fn retry(c: &mut Client<'_>, job: &Job) -> Result<Value, E> {
    let path = job_path(c, job)?;
    c.json(Method::Post, &format!("{path}/retry"), None)
}
