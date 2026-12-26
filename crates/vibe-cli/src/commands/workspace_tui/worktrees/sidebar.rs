#![deny(unsafe_code)]
use super::*;
use crate::commands::tg_i18n::UiLang;
use vibe_agents::AttentionState as State;
use vibe_wt::cards::{Agent, Rank, representative};
use vibe_wt::lifetime::cleanup::{Hold, Picker, picker};
#[derive(Default, Clone, Copy, PartialEq)]
enum Sort {
    #[default]
    Smart,
    Recent,
    Name,
    Project,
    Manual,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Group {
    #[default]
    None,
    Project,
    Status,
}
#[derive(Default)]
pub(super) struct Sidebar {
    sort: Sort,
    group: Group,
    tasks: HashMap<PathBuf, String>,
    template: Option<vibe_wt::cards::Template>,
    live: bool,
    hide_sleeping: bool,
    cleanup: bool,
    sleeping: HashSet<PathBuf>,
    created: HashMap<PathBuf, u64>,
    marks: HashMap<PathBuf, Agent>,
    order: HashMap<SelectionKey, usize>,
    stopped: HashSet<PathBuf>,
}
fn recent(created: u64, activity: u64, now: u64) -> u64 {
    let until = created.saturating_add(300_000);
    if created != 0 && now < until {
        activity.max(until)
    } else {
        activity
    }
}
impl Sidebar {
    pub(super) fn install(&mut self, model: &WorktreeModel, same: bool) {
        if !same {
            *self = Default::default();
        }
        let Some(common) = &model.common else { return };
        let env = vibe_wt::WtEnv::from_process();
        self.tasks = vibe_wt::recipe::catalog::Catalog::load(&env)
            .unwrap_or_default()
            .rows
            .into_iter()
            .filter(|p| {
                !p.hidden && p.host == "local" && p.kind == vibe_wt::recipe::catalog::Kind::Task
            })
            .map(|p| (p.root, p.name))
            .collect();
        self.template = env.vwt_config_dir().and_then(|d| {
            let path = d.join("workspace-card.json");
            let m = path.symlink_metadata().ok()?;
            if !m.is_file() || m.len() > 65536 {
                return None;
            }
            vibe_wt::cards::Template::parse(&std::fs::read(path).ok()?)
        });
        if let Ok(rows) = vibe_wt::ops_sleep::read_sleep_records_readonly(common) {
            self.sleeping = rows.into_iter().map(|r| r.worktree_path).collect();
        }
        if let Ok(rows) = vibe_wt::lifetime::read_lifetimes_readonly(common) {
            self.created = rows
                .into_iter()
                .map(|r| {
                    (
                        r.worktree_path,
                        r.created_at_epoch_secs.saturating_mul(1000),
                    )
                })
                .collect();
        }
    }
    fn classify(&self, n: &inventory::Node) -> Picker {
        let mut blockers = std::collections::BTreeSet::new();
        if n.primary {
            blockers.insert(Hold::Root);
        }
        if n.label.ends_with(" [locked]") {
            blockers.insert(Hold::GitLocked);
        }
        if self.stopped.contains(&n.key.path) {
            blockers.insert(Hold::StoppedWsl);
        }
        picker(true, &blockers)
    }
    pub(super) fn title(&self, n: &inventory::Node, title: String, l: UiLang) -> String {
        let mut prefix = String::new();
        if let Some(agent) = self.marks.get(&n.key.path) {
            prefix.push_str(&agent.mark);
            prefix.push(' ');
            if agent.rank == Rank::WaitingPage {
                prefix.push_str(l.tr("Page waiting for response · ", "Страница ждёт ответа · "));
            }
        }
        if self.sleeping.contains(&n.key.path) {
            prefix.push_str(l.tr("[sleeping] ", "[спит] "));
        }
        if self.cleanup {
            match self.classify(n) {
                Picker::Locked(Hold::StoppedWsl) => {
                    prefix.push_str(l.tr("[WSL stopped] ", "[WSL остановлена] "))
                }
                Picker::Locked(_) => prefix.push_str(l.tr("[Git locked] ", "[Блокировка Git] ")),
                _ => (),
            }
        }
        if let Some(task) = self.task(n) {
            prefix.push_str(&format!("{}: {} · ", l.tr("Task", "Задача"), task));
        }
        match self.group {
            Group::Project => prefix.push_str(&format!("{} · ", self.project(n))),
            Group::Status => prefix.push_str(self.status(n, l)),
            Group::None => (),
        }
        let custom = self.template.as_ref().and_then(|t| {
            t.render_text(
                serde_json::json!({"title":title,"branch":n.branch,"project":self.project(n)}),
            )
        });
        super::super::agents_bridge::display_text(
            &(prefix + custom.as_deref().unwrap_or(&title)),
            false,
            l,
        )
    }
    fn task(&self, n: &inventory::Node) -> Option<&str> {
        n.key
            .path
            .ancestors()
            .find_map(|p| self.tasks.get(p).map(String::as_str))
    }
    fn project(&self, n: &inventory::Node) -> String {
        self.task(n).map(str::to_owned).unwrap_or_else(|| {
            n.key
                .common
                .as_deref()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
    }
    fn status(&self, n: &inventory::Node, l: UiLang) -> &'static str {
        match self
            .marks
            .get(&n.key.path)
            .map(|a| a.rank)
            .unwrap_or_default()
        {
            Rank::Attention | Rank::WaitingPage => l.tr("Waiting · ", "Ожидание · "),
            Rank::Working => l.tr("Working · ", "В работе · "),
            Rank::Review => l.tr("Review · ", "Проверка · "),
            Rank::Unknown => l.tr("Unknown · ", "Неизвестно · "),
            Rank::Idle => l.tr("Idle · ", "Свободно · "),
        }
    }
    pub(super) fn ordered(&self, m: &WorktreeModel, set: &[usize]) -> Vec<usize> {
        let mut ids = set.to_vec();
        ids.retain(|i| {
            let n = &m.nodes[*i];
            (!self.hide_sleeping || !self.sleeping.contains(&n.key.path))
                && (!self.cleanup || self.classify(n) != Picker::Hidden)
        });
        ids.sort_by_key(|i| {
            self.order
                .get(&m.nodes[*i].key)
                .copied()
                .unwrap_or(usize::MAX)
        });
        ids
    }
    fn rank(&mut self, m: &WorktreeModel, freeze: bool, now: u64) {
        if freeze && !self.order.is_empty() {
            return;
        }
        let mut rows = m.nodes.iter().collect::<Vec<_>>();
        if self.sort == Sort::Smart && self.live {
            rows.sort_by_key(|n| {
                let agent = self.marks.get(&n.key.path);
                let rank = agent.map_or(Rank::Idle, |a| a.rank);
                let time = agent.map_or(0, |a| a.finished.unwrap_or(a.started));
                let created = self.created.get(&n.key.path).copied().unwrap_or_default();
                let activity = if rank == Rank::Idle {
                    recent(created, time, now)
                } else {
                    time
                };
                (std::cmp::Reverse((rank, activity)), n.key.path.clone())
            });
        }
        match self.sort {
            Sort::Recent => rows.sort_by_key(|n| {
                let a = self.marks.get(&n.key.path);
                (
                    std::cmp::Reverse(recent(
                        *self.created.get(&n.key.path).unwrap_or(&0),
                        a.map_or(0, |a| a.finished.unwrap_or(a.started)),
                        now,
                    )),
                    n.key.clone(),
                )
            }),
            Sort::Name => rows.sort_by_key(|n| (n.label.to_lowercase(), n.key.clone())),
            Sort::Project => rows.sort_by_key(|n| (self.project(n), n.key.clone())),
            _ => (),
        }
        match self.group {
            Group::None => (),
            Group::Project => rows.sort_by_key(|n| self.project(n)),
            Group::Status => rows.sort_by_key(|n| {
                std::cmp::Reverse(
                    self.marks
                        .get(&n.key.path)
                        .map(|a| a.rank)
                        .unwrap_or_default(),
                )
            }),
        }
        self.order = rows
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n.key.clone(), i))
            .collect();
    }
}
impl WorkspaceApp {
    pub(super) fn update_sidebar(&mut self) {
        let w = &mut self.worktrees;
        let frozen = w.has_blocking_overlay();
        let s = &mut w.sidebar;
        let mut grouped: HashMap<PathBuf, Vec<Agent>> = HashMap::new();
        for row in &self.roster.snapshot.rows {
            if row.ended || row.owner.workspace.host.0 != "local" {
                continue;
            }
            let Some(provider) = row.owner.provider else {
                continue;
            };
            let path = PathBuf::from(&row.owner.workspace.worktree_id);
            if s.sleeping.contains(&path) || !w.model.nodes.iter().any(|n| n.key.path == path) {
                continue;
            }
            let rank = match row.attention_state {
                State::Asking | State::Failed => Rank::Attention,
                State::Review => Rank::Review,
                State::Working => Rank::Working,
                State::Unknown => Rank::Unknown,
                _ => Rank::Idle,
            };
            let agent = Agent {
                mark: provider
                    .slug()
                    .chars()
                    .take(1)
                    .collect::<String>()
                    .to_uppercase(),
                rank,
                started: row.received_ms,
                finished: row.outcome.is_some().then_some(row.received_ms),
                ..Default::default()
            };
            grouped.entry(path).or_default().push(agent);
        }
        s.marks = grouped
            .into_iter()
            .filter_map(|(path, agents)| Some((path, representative(&agents)?.clone())))
            .collect();
        s.live |= !s.marks.is_empty();
        s.rank(
            &w.model,
            frozen,
            vibe_wt::lifetime::now_epoch_secs().saturating_mul(1000),
        );
    }
    pub(super) fn sidebar_key(&mut self, code: K) -> bool {
        let w = &mut self.worktrees;
        let l = self.lang;
        match code {
            K::Char('o') | K::Char('g') => {
                let msg = if code == K::Char('o') {
                    w.sidebar.sort = match w.sidebar.sort {
                        Sort::Smart => Sort::Recent,
                        Sort::Recent => Sort::Name,
                        Sort::Name => Sort::Project,
                        Sort::Project => Sort::Manual,
                        Sort::Manual => Sort::Smart,
                    };
                    match w.sidebar.sort {
                        Sort::Smart => l.tr("Smart", "Умная сортировка"),
                        Sort::Recent => l.tr("Recent", "По активности"),
                        Sort::Name => l.tr("Name", "По имени"),
                        Sort::Project => l.tr("Project", "По проекту"),
                        Sort::Manual => l.tr("Manual", "Ручной порядок"),
                    }
                } else {
                    w.sidebar.group = match w.sidebar.group {
                        Group::None => Group::Project,
                        Group::Project => Group::Status,
                        Group::Status => Group::None,
                    };
                    match w.sidebar.group {
                        Group::None => l.tr("Ungrouped", "Без групп"),
                        Group::Project => l.tr("By project", "Группы по проекту"),
                        Group::Status => l.tr("By status", "Группы по статусу"),
                    }
                };
                w.sidebar.rank(
                    &w.model,
                    false,
                    vibe_wt::lifetime::now_epoch_secs().saturating_mul(1000),
                );
                self.worktree_notice(msg);
            }
            K::Char('b') => {
                w.sidebar.hide_sleeping = !w.sidebar.hide_sleeping;
                let msg = l.tr("Show sleeping", "Показывать спящие");
                let enabled = !w.sidebar.hide_sleeping;
                self.worktree_notice(&format!("{msg}: {enabled}"));
            }
            K::Char('x') => {
                w.sidebar.cleanup = !w.sidebar.cleanup;
                let locked = w
                    .model
                    .nodes
                    .iter()
                    .filter(|n| w.sidebar.classify(n) != Picker::Selectable)
                    .count();
                let msg = if w.sidebar.cleanup {
                    format!(
                        "{}: {locked}",
                        l.tr("Cleanup · All · Locked", "Очистка · Все · Заблокировано")
                    )
                } else {
                    l.tr("Worktrees", "Рабочие деревья").to_owned()
                };
                self.worktree_notice(&msg);
            }
            K::F(8) | K::Enter if w.sidebar.cleanup => {
                let Some(i) = w.cursor() else { return true };
                let n = &w.model.nodes[i];
                match w.sidebar.classify(n){Picker::Selectable=>return false,Picker::Hidden=>return true,Picker::Locked(Hold::StoppedWsl)=>self.worktree_notice(l.tr("Start WSL and retry","Запустите WSL и повторите")),Picker::Locked(_)=>self.worktree_notice(l.tr("Locked by Git. Run git worktree unlock <worktree-path> and retry","Дерево заблокировано Git. Выполните git worktree unlock <worktree-path> и повторите"))}
                return true;
            }
            _ => return false,
        }
        let w = &mut self.worktrees;
        let order = w
            .sidebar
            .ordered(&w.model, &(0..w.model.nodes.len()).collect::<Vec<_>>());
        if !w.cursor().is_some_and(|i| order.contains(&i)) {
            w.selected = None;
            if let Some(&i) = order.first() {
                w.select(i)
            }
        }
        w.clear_geometry();
        true
    }
}
#[cfg(test)]
#[test]
fn worktrees_sidebar_capture() {
    use super::super::projects::captures::{ansi, save};
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let mut app = tests_views::app(9, false);
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::RosePine, Tier::T3);
    app.worktree_prefs.default_view = View::List;
    for (n, title) in app.worktrees.model.nodes.iter_mut().zip([
        "main",
        "feat/поиск",
        "fix/импорт [locked]",
        "docs/примеры",
        "release/2.4",
        "test/сеть",
        "fix/меню",
        "perf/запуск",
        "docs/справка",
    ]) {
        n.label = title.into();
    }
    let s = &mut app.worktrees.sidebar;
    s.stopped.insert("repo/tree-003".into());
    s.sleeping.insert("repo/tree-005".into());
    s.tasks.insert("repo/tree-004".into(), "Выпуск".into());
    s.marks.insert(
        "repo/tree-001".into(),
        Agent {
            mark: "A".into(),
            rank: Rank::Working,
            ..Default::default()
        },
    );
    app.sidebar_key(K::Char('g'));
    app.sidebar_key(K::Char('g'));
    app.sidebar_key(K::Char('x'));
    let frame = ansi(&tests_views::draw(&mut app, 120, 36));
    assert!(frame.contains("Блокировка Git"));
    assert!(frame.contains("WSL остановлена"));
    save("08-worktrees-sidebar-cleanup", &frame);
}
#[test]
fn grace_expires_at_five_minutes() {
    assert_eq!(recent(100, 200, 300099), 300100);
    assert_eq!(recent(100, 200, 300100), 200);
}

#[cfg(test)]
#[test]
fn smart_order_waits_for_live_signal_and_holds_during_dialog() {
    let mut app = super::tests_views::app(3, false);
    let w = &mut app.worktrees;
    w.select(1);
    let key = w.selected.clone();
    let last = w.model.nodes[2].key.path.clone();
    let s = &mut w.sidebar;
    s.marks.insert(
        last,
        Agent {
            mark: "A".into(),
            rank: Rank::Attention,
            ..Default::default()
        },
    );
    let set = [0, 1, 2];
    s.rank(&w.model, false, 0);
    assert_eq!(s.ordered(&w.model, &set), set);
    s.live = true;
    s.rank(&w.model, true, 0);
    assert_eq!(s.ordered(&w.model, &set), set);
    s.rank(&w.model, false, 0);
    assert_eq!(s.ordered(&w.model, &set), [2, 0, 1]);
    assert_eq!(w.selected, key);
    let mut next = super::tests_views::model(3, false);
    next.nodes.swap(0, 1);
    w.install(next);
    assert_eq!(w.cursor(), Some(0));
    assert_eq!(w.selected, key);
}
