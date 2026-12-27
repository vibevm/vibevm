#![deny(unsafe_code)]
use super::*;
impl ViewState {
    pub(super) fn sources(&self) -> Vec<&str> {
        let mut sources: Vec<_> = self.rows.iter().map(|r| r.source.as_str()).collect();
        sources.sort_unstable();
        sources.dedup();
        sources
    }
    pub(super) fn active_source(&self) -> &str {
        if self.rows.iter().any(|r| r.source == self.source) {
            &self.source
        } else {
            ""
        }
    }
    fn reset_cursor(&mut self) {
        self.cursor = 0;
        self.detail = false;
    }
    pub(super) fn cycle_source(&mut self) {
        let sources = self.sources();
        let i = sources
            .iter()
            .position(|s| *s == self.source)
            .map_or(0, |i| i + 1);
        self.source = sources.get(i).copied().unwrap_or_default().into();
        self.reset_cursor();
    }
    pub(super) fn cycle_preset(&mut self) {
        let presets = [
            "all",
            "issues",
            "prs",
            "my-issues",
            "my-prs",
            "review",
            "assigned",
            "created",
            "open",
            "waiting",
        ];
        let i = presets
            .iter()
            .position(|p| *p == self.preset)
            .unwrap_or_default();
        self.preset = presets[(i + 1) % presets.len()].into();
        self.reset_cursor();
    }
    pub(super) fn preset_label(&self, l: UiLang) -> &'static str {
        match self.preset.as_str() {
            "issues" => l.tr("Issues", "Задачи"),
            "prs" => l.tr("PRs", "Запросы"),
            "my-issues" => l.tr("My issues", "Мои задачи"),
            "my-prs" => l.tr("My PRs", "Мои запросы"),
            "review" | "review-requested" => l.tr("Review requested", "Ждут моего ревью"),
            "assigned" => l.tr("Assigned to me", "Мне назначено"),
            "created" => l.tr("Mine", "Мои"),
            "open" => l.tr("All open", "Все открытые"),
            "waiting" => l.tr("Waiting on me", "Ждут меня"),
            _ => l.tr("All", "Все"),
        }
    }
    pub(super) fn clear_scope(&mut self) {
        self.repos.clear();
        self.teams.clear();
        self.labels.clear();
        self.states.clear();
        self.filter = 0;
        self.reset_cursor();
    }
    #[cfg(test)]
    pub(super) fn includes(&self, r: &Row) -> bool {
        self.matches(r, &self.source)
    }
    pub(super) fn matches(&self, r: &Row, source: &str) -> bool {
        let t = &r.tracker;
        let state = match r.task.status {
            Status::Scheduled => "scheduled",
            Status::InProgress => "in-progress",
            Status::WaitingForYou => "waiting",
            Status::Done => "done",
            Status::Cancelled => "closed",
        };
        (source.is_empty() || source == r.source)
            && (self.repos.is_empty() || self.repos.contains(&t.repo))
            && (self.teams.is_empty() || self.teams.contains(&t.team))
            && (self.labels.is_empty()
                || r.labels
                    .split_whitespace()
                    .any(|s| self.labels.iter().any(|l| l == s)))
            && (self.states.is_empty()
                || self
                    .states
                    .iter()
                    .any(|s| s == state || (s == "open" && r.group() != 3)))
            && match self.preset.as_str() {
                "issues" => !t.pr,
                "prs" => t.pr,
                "review" | "review-requested" => t.pr && t.review,
                "my-issues" => !t.pr && t.mine,
                "my-prs" => t.pr && t.mine,
                "assigned" => r.forge.as_ref().map_or(t.mine, |i| i.assigned),
                "created" => t.mine,
                "waiting" => {
                    r.task.status == Status::WaitingForYou
                        || r.forge.as_ref().is_some_and(|i| i.waiting)
                }
                "open" => r.group() != 3,
                _ => true,
            }
    }
    pub(super) fn visible(&self) -> Vec<&Row> {
        let q = self.query.to_lowercase();
        let source = self.active_source();
        let mut rows = self
            .rows
            .iter()
            .filter(|r| {
                self.matches(r, source)
                    && (self.closed || r.group() != 3 || (self.mode == 3 && r.forge.is_none()))
                    && (self.filter == 0 || self.filter == 1 + r.group())
                    && (q.is_empty()
                        || format!(
                            "#{} {} {} {} {} {}",
                            r.task.item, r.task.title, r.task.brief, r.source, r.labels, r.task.id
                        )
                        .to_lowercase()
                        .contains(&q))
            })
            .collect::<Vec<_>>();
        match self.mode {
            1 => rows.sort_by_key(|r| (&r.source, &r.tracker.repo, r.task.item)),
            2 => rows.sort_by_key(|r| (&r.run, r.task.item)),
            3 => rows.sort_by_key(|r| (&r.run, r.task.dependencies.len(), r.task.item)),
            _ => rows.sort_by_key(|r| (r.group(), &r.source, r.task.item)),
        }
        rows
    }
    pub(super) fn defaults(&mut self, raw: &vibe_settings::loader::LayeredRaw) {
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
            .filter(|s| forge::supported(s) || *s == "local")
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
            self.labels = list("labels");
            self.states = list("states");
        }
    }
}
