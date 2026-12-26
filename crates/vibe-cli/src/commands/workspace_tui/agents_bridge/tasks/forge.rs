#![deny(unsafe_code)]
use super::*;
use std::{collections::BTreeMap, time::Duration};
use vibe_wt::forge::{ReqwestTransport, workflow::State, workspace};

#[derive(Default)]
pub(super) struct Cache {
    last: Option<Instant>,
    pending: Option<std::thread::JoinHandle<(Vec<Row>, Vec<String>)>>,
}

pub(super) struct Item {
    pub key: String,
    pub head: String,
    pub assigned: bool,
    pub waiting: bool,
}

pub(super) fn supported(source: &str) -> bool {
    matches!(
        source,
        "github"
            | "gitlab"
            | "gitea"
            | "forgejo"
            | "gitverse"
            | "azure"
            | "azure-devops"
            | "bitbucket"
            | "linear"
            | "jira"
    )
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect::<String>()
        .trim()
        .to_owned()
}

// A supplied snapshot is a JSON array under the local agent state directory.
// Each entry has source, repo, kind, number (or key), title and optional
// url, branch, project, team, labels, state and personal filter flags.
pub(super) fn project(v: &Value) -> Option<Row> {
    let field = |key: &str| clean(v[key].as_str().unwrap_or_default());
    let source = field("source").to_ascii_lowercase();
    let repo = field("repo");
    let title = field("title");
    if !supported(&source) || repo.is_empty() || title.is_empty() {
        return None;
    }
    let pr = match field("kind").as_str() {
        "pr" | "mr" | "pull_request" | "merge_request" => true,
        "issue" | "todo" => false,
        _ => return None,
    };
    let key = v["number"]
        .as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| field("key"));
    if key.len() > 64 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let item = key.rsplit('-').next()?.parse().ok()?;
    if item == 0 {
        return None;
    }
    let status = match field("state").as_str() {
        "closed" | "merged" | "done" => Status::Cancelled,
        _ => Status::Scheduled,
    };
    let kind = if pr { "pr" } else { "task" };
    let url = field("url");
    let mut brief = format!("{source} · {repo}");
    if !field("project").is_empty() {
        brief.push_str(&format!(" · {}", field("project")));
    }
    if url.starts_with("https://") && !url.contains(['@', ' ', '\\']) {
        brief.push_str(&format!("\n{url}"));
    }
    let labels = v["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(clean)
        .collect::<Vec<_>>()
        .join(" ");
    Some(Row {
        branch: launch::seed(kind, &key, &title),
        task: Task {
            id: format!("forge:{source}:{repo}:{kind}:{key}"),
            item,
            title,
            brief,
            status,
            ..Default::default()
        },
        run: format!("{source} · {repo}"),
        tracker: Tracker {
            repo,
            team: field("team"),
            pr,
            mine: v["mine"] == true || v["created"] == true,
            review: v["review_requested"] == true,
        },
        forge: Some(Item {
            key,
            head: field("branch"),
            assigned: v["assigned"] == true,
            waiting: field("kind") == "todo",
        }),
        source,
        labels,
        ..Default::default()
    })
}

fn cached(path: &Path, root: &Path) -> (Vec<Row>, Vec<String>) {
    let mut offline = Vec::new();
    let mut rows = BTreeMap::new();
    let file = path.join("forge-tasks.json");
    if file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 4_194_304)
        && let Ok(data) = std::fs::read(file)
        && let Ok(items) = serde_json::from_slice::<Vec<Value>>(&data)
    {
        // A disconnected optional tracker alone is not evidence of configuration.
        for item in &items {
            if item["connected"] == false
                && let Some(source) = item["source"].as_str()
            {
                let source = source.to_ascii_lowercase();
                if supported(&source)
                    && (!optional_tracker(&source)
                        || item["configured"] == true
                        || items.iter().any(|r| {
                            r["source"]
                                .as_str()
                                .is_some_and(|s| s.eq_ignore_ascii_case(&source))
                                && project(r).is_some()
                        }))
                    && !offline.contains(&source)
                {
                    offline.push(source);
                }
            }
        }
        for row in items.iter().filter_map(project) {
            rows.insert(row.task.id.clone(), row);
        }
    }
    // Only consult the existing checkout cache. No credentials, host wake or network.
    let _ = workspace::refresh(root, true, &ReqwestTransport, |s| {
        let Some(s) = s else { return };
        let (source, route) = if s.mr {
            ("gitlab", "-/merge_requests")
        } else {
            ("github", "pull")
        };
        let state = match s.review.state {
            State::Absent => return,
            State::Closed | State::Merged => "closed",
            _ => "open",
        };
        if let Some(row) = project(
            &json!({"source":source,"repo":s.repository,"kind":"pr","number":s.review.number,"title":s.review.title,"branch":s.branch,"state":state,"url":format!("https://{}/{route}/{}",s.repository,s.review.number)}),
        ) {
            rows.entry(row.task.id.clone()).or_insert(row);
        }
    });
    (rows.into_values().collect(), offline)
}

impl ViewState {
    fn replace(&mut self, forge: bool, rows: Vec<Row>) {
        let selected = self.visible().get(self.cursor).map(|r| r.task.id.clone());
        self.rows.retain(|r| r.forge.is_some() != forge);
        self.rows.extend(rows);
        self.cursor = self
            .visible()
            .iter()
            .position(|r| Some(&r.task.id) == selected.as_ref())
            .unwrap_or_default();
    }
    pub(super) fn replace_local(&mut self, rows: Vec<Row>) {
        self.replace(false, rows)
    }
    pub(super) fn refresh_forge(&mut self, path: &Path) {
        if self
            .cache
            .pending
            .as_ref()
            .is_some_and(|job| job.is_finished())
            && let Some(job) = self.cache.pending.take()
            && let Ok((rows, offline)) = job.join()
        {
            self.offline = offline;
            self.replace(true, rows);
        }
        if self.cache.pending.is_some()
            || self
                .cache
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
        {
            return;
        }
        let Ok(root) = std::env::current_dir() else {
            return;
        };
        let path = path.to_owned();
        self.cache.last = Some(Instant::now());
        self.cache.pending = std::thread::Builder::new()
            .spawn(move || cached(&path, &root))
            .ok();
    }
}

pub(super) fn optional_tracker(source: &str) -> bool {
    source.eq_ignore_ascii_case("jira") || source.eq_ignore_ascii_case("linear")
}
