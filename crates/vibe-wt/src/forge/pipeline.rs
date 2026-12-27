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
    pub details: Vec<super::super::ci::Detail>,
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
pub fn graph(c: &mut Client<'_>, pipeline: &Value, head: &str) -> Result<Graph, E> {
    prefix(c)?;
    let id = pipeline["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(E::Invalid)?;
    let mut result = Graph {
        jobs: vec![],
        details: vec![],
        rollup: Rollup {
            head: head.into(),
            ..Default::default()
        },
    };
    let synthetic=pipeline["ref"].as_str().is_some_and(|r|matches!(r.split('/').collect::<Vec<_>>().as_slice(),["refs","merge-requests",n,"merge"|"train"] if n.parse::<u64>().unwrap_or_default()>0));
    if (!synthetic && pipeline["sha"] != head) || !super::super::oid(head) {
        return Ok(result);
    }
    let root = (c.project.slug().to_owned(), id);
    let mut visited = HashSet::from([root.clone()]);
    let mut frontier = vec![(root, None::<Job>)];
    let mut rows = vec![];
    let mut metadata = std::collections::HashMap::new();
    let mut complete = true;
    for depth in 0..=4 {
        let mut next = vec![];
        let mut nodes = frontier.into_iter();
        loop {
            let batch: Vec<_> = nodes.by_ref().take(2).collect();
            if batch.is_empty() {
                break;
            }
            let paths: Vec<_> = batch
                .iter()
                .flat_map(|((project, id), _)| {
                    let base = format!("projects/{}/pipelines/{id}", project.replace('/', "%2F"));
                    [format!("{base}/jobs"), format!("{base}/bridges")]
                })
                .collect();
            let Ok(pages) = c.parallel_pages(&paths) else {
                return Ok(result);
            };
            let mut pages = pages.into_iter();
            for ((project, _), bridge) in batch {
                let (Some(Ok(jobs)), Some(bridge_result)) = (pages.next(), pages.next()) else {
                    complete = false;
                    rows.extend(bridge);
                    continue;
                };
                if let Some(b) = bridge
                    && !jobs.iter().any(|j| j["name"] == b.name)
                {
                    rows.push(b)
                }
                for j in jobs {
                    let Some(id) = j["id"].as_u64().filter(|n| *n > 0) else {
                        return Ok(result);
                    };
                    let Some(name) = j["name"].as_str() else {
                        return Ok(result);
                    };
                    metadata.insert(
                        id,
                        super::super::ci::Detail::new(
                            name,
                            status(&j),
                            j["web_url"].as_str(),
                            j["failure_reason"].as_str(),
                            j["trace"].as_str(),
                        ),
                    );
                    rows.push(Job {
                        id,
                        name: name.into(),
                        project: (project != c.project.slug()).then(|| project.clone()),
                        check: status(&j),
                    });
                }
                let Ok(bridges) = bridge_result else {
                    complete = false;
                    continue;
                };
                for b in bridges {
                    let child = &b["downstream_pipeline"];
                    let row = Job {
                        id: 0,
                        name: b["name"].as_str().unwrap_or_default().into(),
                        project: None,
                        check: if child["status"].is_string() {
                            status(child)
                        } else {
                            status(&b)
                        },
                    };
                    if let Some(key) =
                        child_project(c, child).zip(child["id"].as_u64().filter(|n| *n > 0))
                        && depth < 4
                        && visited.len() <= 20
                        && visited.insert(key.clone())
                    {
                        next.push((key, Some(row)))
                    } else {
                        complete = false;
                        rows.push(row)
                    }
                }
            }
        }
        frontier = next;
        if frontier.is_empty() {
            break;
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
    result.details = rows
        .iter()
        .map(|j| {
            metadata.remove(&j.id).unwrap_or_else(|| {
                super::super::ci::Detail::new(&j.name, j.check, None, None, None)
            })
        })
        .collect();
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
