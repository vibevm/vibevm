#![deny(unsafe_code)]
use super::*;
use serde_json::{Value, json};
use std::path::Path;
use vibe_agents::orchestration::{Actor, Engine, Status, Task};
mod render;
pub(super) use screen::draw;
#[cfg(test)]
mod frames;
mod screen;
#[derive(Default)]
struct Row {
    task: Task,
    run: String,
    source: String,
    tracker: Tracker,
    labels: String,
    linked: String,
    age: String,
    gate: String,
    suffix: String,
    branch: String,
}
#[derive(Default)]
struct Tracker {
    repo: String,
    team: String,
    pr: bool,
    mine: bool,
    review: bool,
}
fn tracker(t: &Value, run: &Value, task: &Task) -> (String, Tracker) {
    let field = |key: &str| {
        t["tracker"][key]
            .as_str()
            .or(t[key].as_str())
            .or(run[key].as_str())
            .unwrap_or_default()
    };
    let mut source = field("source").to_lowercase();
    let mut info = Tracker {
        repo: field("repo").into(),
        team: field("team").into(),
        pr: matches!(field("kind"), "pr" | "pull_request" | "merge_request"),
        mine: t["mine"] == true,
        review: t["review_requested"] == true,
    };
    if !matches!(source.as_str(), "github" | "gitlab" | "linear" | "jira") {
        source.clear();
        // Local orchestration tasks can carry a tracker link in the title or brief.
        for word in task
            .title
            .split_whitespace()
            .chain(task.brief.split_whitespace())
        {
            let Some(url) = word.strip_prefix("https://") else {
                continue;
            };
            let parts = url.split("/").collect::<Vec<_>>();
            match parts.as_slice() {
                [host @ ("github.com" | "gitlab.com"), rest @ ..] => {
                    let Some(i) = rest
                        .iter()
                        .position(|k| matches!(*k, "issues" | "pull" | "merge_requests"))
                    else {
                        continue;
                    };
                    source = host.trim_end_matches(".com").into();
                    info.repo = rest[..i].join("/").trim_end_matches("/-").into();
                    info.pr = rest[i] != "issues";
                }
                ["linear.app", _, "issue", id, ..] => {
                    source = "linear".into();
                    info.team = id.split("-").next().unwrap_or_default().into();
                }
                [host, "browse", id, ..] if host.ends_with(".atlassian.net") => {
                    source = "jira".into();
                    info.team = id.split("-").next().unwrap_or_default().into();
                }
                _ => continue,
            }
            break;
        }
    }
    (source, info)
}
impl Row {
    fn group(&self) -> usize {
        match self.task.status {
            Status::Scheduled => 0,
            Status::InProgress | Status::WaitingForYou => 1,
            Status::Done => 2,
            Status::Cancelled => 3,
        }
    }
    fn status(&self, l: UiLang) -> &'static str {
        match self.task.status {
            Status::Scheduled => l.tr("planned", "запланирована"),
            Status::InProgress => l.tr("in progress", "в работе"),
            Status::WaitingForYou => l.tr("waiting for you", "ждёт вас"),
            Status::Done => l.tr("done", "готово"),
            Status::Cancelled => l.tr("cancelled", "отменена"),
        }
    }
}
#[derive(Default)]
pub(super) struct ViewState {
    initialized: bool,
    source: String,
    preset: String,
    repos: Vec<String>,
    teams: Vec<String>,
    rows: Vec<Row>,
    mode: usize,
    cursor: usize,
    query: String,
    pub(super) search: bool,
    closed: bool,
    expanded: bool,
    filter: usize,
    notice: String,
    detail: bool,
}
impl ViewState {
    fn defaults(&mut self, raw: &vibe_settings::loader::LayeredRaw) {
        let Ok(settings) = vibe_settings::agents::AgentSettings::resolve(raw) else {
            return;
        };
        let Some(tasks) = settings.values.get("tasks") else {
            return;
        };
        let text = |key: &str| tasks.get(key).and_then(toml::Value::as_str);
        self.preset = text("default_group_by")
            .or_else(|| text("default_view_preset"))
            .unwrap_or("all")
            .into();
        self.source = text("default_source")
            .filter(|s| matches!(*s, "github" | "gitlab" | "linear" | "jira"))
            .unwrap_or_default()
            .into();
        if let Some(filters) = tasks
            .get("default_filters")
            .or_else(|| tasks.get("default_filter_selections"))
        {
            let list = |key: &str| {
                filters
                    .get(key)
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                    .map(String::from)
                    .collect::<Vec<_>>()
            };
            self.repos = list("repositories");
            self.repos.extend(list("repos"));
            self.teams = list("teams");
        }
    }
    fn includes(&self, r: &Row) -> bool {
        if r.source.is_empty() {
            return matches!(self.preset.as_str(), "" | "all");
        }
        let t = &r.tracker;
        let scope = if matches!(r.source.as_str(), "github" | "gitlab") {
            self.repos.is_empty() || self.repos.contains(&t.repo)
        } else {
            self.teams.is_empty() || self.teams.contains(&t.team)
        };
        (self.source.is_empty() || self.source == r.source)
            && scope
            && match self.preset.as_str() {
                "issues" => !t.pr,
                "prs" => t.pr,
                "review" => t.pr && t.review,
                "my-issues" => !t.pr && t.mine,
                "my-prs" => t.pr && t.mine,
                _ => true,
            }
    }
    fn visible(&self) -> Vec<&Row> {
        let q = self.query.to_lowercase();
        let mut rows = self
            .rows
            .iter()
            .filter(|r| {
                (self.mode == 3
                    || self.includes(r)
                        && (self.closed || r.group() != 3)
                        && (self.filter == 0 || self.filter == 1 + r.group()))
                    && format!(
                        "#{} {} {} {} {}",
                        r.task.item, r.task.title, r.task.brief, r.source, r.labels
                    )
                    .to_lowercase()
                    .contains(&q)
            })
            .collect::<Vec<_>>();
        match self.mode {
            1 => rows.sort_by(|a, b| a.source.cmp(&b.source)),
            2 => rows.sort_by(|a, b| a.run.cmp(&b.run)),
            3 => {}
            _ => rows.sort_by_key(|r| r.group()),
        }
        rows
    }
}
fn load(e: &Engine) -> vibe_agents::orchestration::Result<(Vec<Row>, Vec<Value>)> {
    let a = Actor {
        session: "human",
        person: true,
    };
    let mut rows = vec![];
    let mut pending = vec![];
    let mut page = json!({"full":true,"limit":1000});
    loop {
        let runs = e.call(a, "run_list", &page)?;
        for run in runs["items"].as_array().into_iter().flatten() {
            let p = json!({"run":run["id"]});
            let gates = e.call(a, "gate_list", &p)?;
            let tasks = e.call(a, "task_list", &p)?;
            let mut query = json!({"run":run["id"],"types":"question","limit":1000});
            let mut asked = std::collections::BTreeSet::new();
            loop {
                let mail = e.call(a, "inbox", &query)?;
                for m in mail["items"].as_array().into_iter().flatten().filter(|m| {
                    m["status"] == "pending"
                        && (m["to"] == format!("run:{}", run["id"].as_str().unwrap_or_default())
                            || m["to"] == "human")
                }) {
                    if let Some(id) = m["gate"].as_str() {
                        asked.insert(id.to_owned());
                    }
                    pending.push(m.clone());
                }
                if mail["cursor"].is_null() {
                    break;
                }
                query["cursor"] = mail["cursor"].clone();
            }
            for mut v in gates
                .as_array()
                .into_iter()
                .flatten()
                .filter(|g| {
                    g["resolution"].is_null()
                        && !asked.contains(g["id"].as_str().unwrap_or_default())
                })
                .cloned()
            {
                v["run"] = run["id"].clone();
                v["type"] = json!("gate");
                if let Some(task) = tasks
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|t| t["id"] == v["task"])
                {
                    v["task_title"] = task["title"].clone();
                    if v["body"].is_null() {
                        v["body"] = task["note"]
                            .as_str()
                            .map_or_else(|| task["brief"].clone(), |note| json!(note));
                    }
                    for field in ["command", "files", "branch", "reason"] {
                        if v[field].is_null() && !task[field].is_null() {
                            v[field] = task[field].clone();
                        }
                    }
                }
                pending.push(v);
            }
            for mut v in e
                .call(a, "approvals", &p)?
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| v["status"] == "pending")
                .cloned()
            {
                v["run"] = run["id"].clone();
                v["type"] = json!("approval");
                pending.push(v);
            }
            for t in tasks.as_array().into_iter().flatten() {
                let task: Task = serde_json::from_value(t.clone())?;
                let gate = gates
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|g| g["task"] == task.id && g["resolution"].is_null())
                    .filter_map(|g| g["question"].as_str())
                    .collect::<Vec<_>>()
                    .join("; ");
                let (source, tracker) = tracker(t, run, &task);
                rows.push(Row {
                    source,
                    tracker,
                    run: run["id"].as_str().unwrap_or_default().into(),
                    suffix: t["suffix"].as_str().unwrap_or_default().into(),
                    linked: task.dependencies.join(", "),
                    task,
                    gate,
                    ..Default::default()
                });
            }
        }
        if runs["cursor"].is_null() {
            break;
        }
        page["cursor"] = runs["cursor"].clone();
    }
    Ok((rows, pending))
}
pub(super) fn refresh(r: &mut Roster, path: &Path) {
    if !r.tasks_active && !r.inbox_active && !r.pult.crew.open {
        return;
    }
    if r.tasks_active && !r.tasks.initialized {
        r.tasks.initialized = true;
        if let Ok(root) = std::env::current_dir()
            && let Ok(loaded) = crate::commands::prefs::load(&root)
        {
            r.tasks.defaults(&loaded.raw);
        }
    }
    if !path.join("orch.db").is_file() {
        r.tasks.rows.clear();
        r.decisions.replace(vec![]);
        r.pult.crew.reset();
        return;
    }
    let online = crate::commands::agents::runtime::request("service.health", json!({}))
        .is_ok_and(|v| v["running"] == true);
    if !online {
        r.pult.crew.reset();
        r.tasks.rows.clear();
        r.decisions.offline();
        r.tasks.notice = if r.pult.stage.ru {
            "Хост недоступен"
        } else {
            "Host offline"
        }
        .into();
        return;
    }
    if matches!(r.tasks.notice.as_str(), "Host offline" | "Хост недоступен") {
        r.tasks.notice.clear();
    }
    let Ok(engine) = Engine::observer(path) else {
        r.pult.crew.reset();
        r.decisions.replace(vec![]);
        r.tasks.rows.clear();
        return;
    };
    let current = r.pult.selected().cloned();
    if r.pult.crew.open {
        r.pult.crew.refresh(&engine, &r.pult.stage, current);
        return;
    }
    if let Ok((rows, pending)) = load(&engine) {
        let id = r
            .tasks
            .visible()
            .get(r.tasks.cursor)
            .map(|t| t.task.id.clone());
        r.tasks.rows = rows;
        r.tasks.cursor = r
            .tasks
            .visible()
            .iter()
            .position(|t| Some(&t.task.id) == id.as_ref())
            .unwrap_or_default();
        r.decisions.replace(pending)
    } else {
        r.decisions.replace(vec![]);
        r.tasks.rows.clear();
    }
}
pub(super) fn input(app: &mut WorkspaceApp, k: KeyEvent) -> Option<Control<AppEvent>> {
    if k.kind == ratatui_crossterm::crossterm::event::KeyEventKind::Release {
        return Some(Control::Changed);
    }
    let r = &mut app.roster;
    let v = &mut r.tasks;
    let l = app.lang;
    let st = &mut r.pult.stage;
    if v.search {
        match k.code {
            K::Esc => {
                v.search = false;
                v.query.clear()
            }
            K::Enter => v.search = false,
            K::Backspace => {
                v.query.pop();
            }
            K::Char(c) => v.query.push(c),
            _ => {}
        }
        v.cursor = 0;
        return Some(Control::Changed);
    }
    v.notice.clear();
    let rows = v.visible();
    let selected = rows.get(v.cursor);
    match k.code {
        K::Up => v.cursor = v.cursor.saturating_sub(1),
        K::Down => v.cursor = (v.cursor + 1).min(rows.len().saturating_sub(1)),
        K::Tab | K::Char('m' | 'M' | 'ь' | 'Ь') => {
            v.mode = if k.code == K::Tab {
                3
            } else {
                (v.mode + 1) % 4
            };
            v.detail = false;
            v.cursor = 0
        }
        K::Char('/') => v.search = true,
        K::Char(c @ '1'..='4') if v.expanded => {
            v.mode = c as usize - '1' as usize;
            v.detail = false;
            v.cursor = 0;
        }
        K::F(9) => v.expanded = !v.expanded,
        K::Left | K::Right => {
            v.filter = (v.filter + if k.code == K::Right { 1 } else { 3 }) % 4;
            v.cursor = 0
        }
        K::Char(' ') => {
            v.closed = !v.closed;
            v.cursor = 0
        }
        K::Esc if v.detail => v.detail = false,
        K::Esc => r.tasks_active = false,
        K::Enter
        | K::Char('q' | 'Q' | 'ц' | 'Ц' | 'p' | 'P' | 'в' | 'В' | 'o' | 'O' | 'о' | 'О') => {
            let Some(row) = selected else {
                return Some(Control::Changed);
            };
            let t = &row.task;
            let title = format!("#{} {}", t.item, t.title);
            let text = format!("{title}\n{}", t.brief);
            match k.code {
                K::Enter
                    if t.status == Status::Scheduled
                        && row.suffix.is_empty()
                        && row.gate.is_empty() =>
                {
                    let branch = row.branch.clone();
                    let provider = st.settings.providers().first().copied().unwrap_or_default();
                    app.open_new_agent(provider);
                    if let Some(d) = &mut app.roster.pult.new_dialog {
                        d.task = text;
                        d.branch = branch
                    }
                }
                K::Enter => v.detail = !v.detail,
                K::Char('q' | 'Q' | 'ц' | 'Ц') => {
                    st.compose(Some((title, t.brief.clone())));
                    r.tasks_active = false
                }
                K::Char('p' | 'P' | 'в' | 'В') => {
                    use vibe_agents::transfer::{Fragment, Provenance};
                    let ok = st
                        .pocket
                        .capture(Fragment::output(
                            &text,
                            None,
                            Provenance {
                                terminal_title: Some(title),
                                captured_at_ms: r.pult.now_ms,
                                ..Default::default()
                            },
                        ))
                        .unwrap_or(false);
                    v.notice = if ok {
                        l.tr("Saved to Pocket", "В Кармане")
                    } else {
                        l.tr("Not saved", "Не сохранено")
                    }
                    .into()
                }
                _ => {
                    let cwd = Path::new(".");
                    if let Some(target) = text.split_whitespace().find_map(|s| {
                        agents_stage::links::resolve(s, cwd, cwd, st.layout.view.focus)
                            .filter(|x| matches!(x, agents_stage::links::Target::Browser(_)))
                    }) {
                        st.requests
                            .push_back(agents_stage::Request::Navigate(target));
                        r.tasks_active = false
                    } else {
                        v.notice = l.tr("No link", "Нет ссылки").into()
                    }
                }
            }
        }
        _ => return None,
    }
    Some(Control::Changed)
}

#[cfg(test)]
mod prefs_effects_tests;
