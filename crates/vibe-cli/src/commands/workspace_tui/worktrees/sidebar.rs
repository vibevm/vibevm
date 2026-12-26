#![deny(unsafe_code)]
use super::*;
#[cfg(test)]
#[path = "effect_witnesses.rs"]
mod effect_witnesses;
mod settings;
mod template;
use crate::commands::tg_i18n::UiLang;
use vibe_agents::AttentionState as State;
use vibe_wt::cards::{Agent, Rank, representative};
use vibe_wt::lifetime::cleanup::{Hold, Picker, picker};
#[derive(Default, Clone, Copy, PartialEq)]
enum Sort {
    #[default]
    Smart,
    Recent,
    Created,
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
    Host,
    Attention,
    PrStatus,
}
#[derive(Default)]
pub(super) struct Sidebar {
    view: settings::ViewSettings,
    pub(super) git: vibe_wt::forge::preferences::GitPreferences,
    pub(super) cleanup_policy: Option<vibe_wt::lifetime::cleanup::Policy>,
    facts: HashMap<PathBuf, settings::Facts>,
    sort: Sort,
    group: Group,
    tasks: HashMap<PathBuf, String>,
    template: template::Cache,
    live: bool,
    hide_sleeping: bool,
    pub(super) cleanup: bool,
    sleeping: HashSet<PathBuf>,
    created: HashMap<PathBuf, u64>,
    marks: HashMap<PathBuf, Agent>,
    order: HashMap<SelectionKey, usize>,
    stopped: HashSet<PathBuf>,
    now: u64,
    #[cfg(test)]
    fixture: bool,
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
        self.load_facts(model, common);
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
        let fallback = env.vwt_config_dir().and_then(|d| {
            let path = d.join("workspace-card.json");
            let m = path.symlink_metadata().ok()?;
            if !m.is_file() || m.len() > 65536 {
                return None;
            }
            std::fs::read(path).ok()
        });
        self.cleanup_policy = None;
        self.git = Default::default();
        self.view = Default::default();
        if let Some(root) = model.nodes.iter().find(|n| n.primary).map(|n| &n.key.path)
            && let Ok(loaded) = crate::commands::prefs::load(root)
            && let Ok(resolved) = vibe_settings::agents::AgentSettings::resolve_checked(&loaded.raw)
        {
            self.configure_with_fallback(&resolved.values, fallback);
            self.git = resolved
                .values
                .get("git")
                .cloned()
                .and_then(|v| v.try_into().ok())
                .unwrap_or_default();
            self.cleanup_policy = resolved
                .values
                .get("cleanup")
                .and_then(|v| v.as_table())
                .and_then(|t| {
                    vibe_wt::lifetime::cleanup::Policy::from_settings(t, Default::default()).ok()
                });
            self.default_branch(if self.view.flag("hide_default_branch") {
                vibe_wt::RepoContext::discover(root)
                    .and_then(|r| r.default_branch_with_offline(true))
                    .ok()
                    .map(|d| d.branch)
            } else {
                None
            });
        } else {
            self.template.load(fallback);
        }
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
        if let Some(task) = self.task(n) {
            prefix.push_str(&format!("{}: {} · ", l.tr("Task", "Задача"), task));
        }
        match self.group {
            Group::PrStatus => prefix.push_str(&format!("{} · ", self.pr(n))),
            Group::Project => (),
            Group::Host => prefix.push_str("local · "),
            Group::Attention | Group::Status => (),
            Group::None => (),
        }
        let title = self.decorate(n, title);
        let custom = self.template.as_ref().and_then(|t| {
            t.render_text(
                serde_json::json!({"title":title,"branch":n.branch,"project":self.project(n)}),
            )
        });
        let label = custom.as_deref().unwrap_or(&title);
        // Tiles abbreviate hierarchical names from the left; preserve their final component.
        let path_label = label.contains('/');
        if self.group == Group::Project && path_label {
            prefix.push_str(&format!("{} · ", self.project(n)));
        }
        prefix.push_str(label);
        if self.group == Group::Project && !path_label {
            prefix.push_str(&format!(" · {}", self.project(n)));
        }
        super::super::agents_bridge::display_text(&prefix, false, l)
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
    pub(super) fn group_label(&self, l: UiLang) -> &str {
        match self.group {
            Group::PrStatus => l.tr("PR status", "Статус PR"),
            Group::Host => l.tr("Host", "Хост"),
            Group::Attention => l.tr("Attention", "Внимание"),
            Group::Status => l.tr("Status", "Статус"),
            Group::Project => l.tr("Project", "Проект"),
            Group::None => l.tr("None", "Нет"),
        }
    }
    pub(super) fn info(
        &self,
        n: &inventory::Node,
        l: UiLang,
        theme: &Theme,
    ) -> (&str, ratatui_core::style::Style, &str, String) {
        use crate::commands::tree::tui::theme::Role;
        let path = &n.key.path;
        let agent = self.marks.get(path);
        let (state, color) = if self.stopped.contains(path) {
            (
                l.tr("WSL off", "WSL выкл"),
                theme.role_fg_bold(Role::Subtext),
            )
        } else if n.label.ends_with(" [locked]") {
            (
                l.tr("locked", "заблокировано"),
                theme.role_fg_bold(Role::Rose),
            )
        } else if self.sleeping.contains(path) {
            (l.tr("sleeping", "спит"), theme.role_fg_bold(Role::Gold))
        } else {
            match agent.map_or(Rank::Idle, |a| a.rank) {
                Rank::Attention | Rank::WaitingPage => (
                    l.tr("waiting", "ждёт ответа"),
                    theme.role_fg_bold(Role::Gold),
                ),
                Rank::Working => (l.tr("working", "работает"), theme.success()),
                Rank::Review => (l.tr("review", "проверка"), theme.role_fg_bold(Role::Iris)),
                Rank::Unknown => (
                    l.tr("unknown", "неизвестно"),
                    theme.role_fg_bold(Role::Subtext),
                ),
                Rank::Idle => (l.tr("idle", "свободно"), theme.role_fg(Role::Subtext)),
            }
        };
        let age = match self
            .created
            .get(path)
            .copied()
            .filter(|t| *t > 0 && *t <= self.now)
        {
            None => "—".to_owned(),
            Some(t) => match (self.now - t) / 60_000 {
                m @ 0..60 => format!("{m} {}", l.tr("min", "мин")),
                m @ 60..1440 => format!("{} {}", m / 60, l.tr("h", "ч")),
                m => format!("{} {}", m / 1440, l.tr("d", "дн")),
            },
        };
        (state, color, agent.map_or("—", |a| a.mark.as_str()), age)
    }
    pub(super) fn ordered(&self, m: &WorktreeModel, set: &[usize]) -> Vec<usize> {
        let mut ids = set.to_vec();
        ids.retain(|i| {
            let n = &m.nodes[*i];
            self.visible(n)
                && (!self.hide_sleeping || !self.sleeping.contains(&n.key.path))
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
            Sort::Created => rows.sort_by_key(|n| {
                std::cmp::Reverse(self.created.get(&n.key.path).copied().unwrap_or_default())
            }),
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
            Group::None | Group::Host => (),
            Group::Attention => rows.sort_by_key(|n| {
                !self
                    .marks
                    .get(&n.key.path)
                    .is_some_and(|a| a.rank >= Rank::WaitingPage)
            }),
            Group::PrStatus => rows.sort_by_key(|n| self.pr(n)),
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
        #[cfg(test)]
        if s.fixture {
            return;
        }
        s.refresh_facts(&w.model, &self.roster.snapshot.rows);
        s.now = vibe_wt::lifetime::now_epoch_secs().saturating_mul(1000);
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
                mark: provider.slug().to_owned(),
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
                        Sort::Recent | Sort::Created => Sort::Name,
                        Sort::Name => Sort::Project,
                        Sort::Project => Sort::Manual,
                        Sort::Manual => Sort::Smart,
                    };
                    match w.sidebar.sort {
                        Sort::Smart => l.tr("Smart", "Умная сортировка"),
                        Sort::Recent | Sort::Created => l.tr("Recent", "По активности"),
                        Sort::Name => l.tr("Name", "По имени"),
                        Sort::Project => l.tr("Project", "По проекту"),
                        Sort::Manual => l.tr("Manual", "Ручной порядок"),
                    }
                } else {
                    w.sidebar.group = match w.sidebar.group {
                        Group::None => Group::Project,
                        Group::Project => Group::Status,
                        Group::Status => Group::PrStatus,
                        Group::PrStatus | Group::Host | Group::Attention => Group::None,
                    };
                    match w.sidebar.group {
                        Group::PrStatus => l.tr("By PR status", "По статусу PR"),
                        Group::None => l.tr("Ungrouped", "Без групп"),
                        Group::Project => l.tr("By project", "Группы по проекту"),
                        Group::Host | Group::Attention | Group::Status => {
                            l.tr("By status", "Группы по статусу")
                        }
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
        n.branch = Some(title.trim_end_matches(" [locked]").into());
    }
    let s = &mut app.worktrees.sidebar;
    s.fixture = true;
    s.now = 1_800_000_000_000;
    for (node, minutes) in app
        .worktrees
        .model
        .nodes
        .iter()
        .zip([9000, 5, 120, 4320, 22, 6500, 18, 44, 960])
    {
        s.created
            .insert(node.key.path.clone(), s.now - minutes * 60_000);
    }
    s.stopped.insert("repo/tree-003".into());
    s.sleeping.insert("repo/tree-005".into());
    s.tasks.insert("repo/tree-004".into(), "Выпуск".into());
    s.marks.insert(
        "repo/tree-001".into(),
        Agent {
            mark: "codex".into(),
            rank: Rank::Working,
            ..Default::default()
        },
    );
    s.group = Group::Status;
    s.cleanup = true;
    app.worktrees.select(1);
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    super::super::shell::draw(area, &mut buf, &mut app);
    let frame = ansi(&buf);
    let plain: String = buf.content.iter().map(|c| c.symbol()).collect();
    for word in [
        "vibevm ▸ Рабочие деревья",
        "заблокировано",
        "WSL выкл",
        "работает",
        "codex",
        "спит",
        "5 мин",
        "2 ч",
        "3 дн",
        "F10",
    ] {
        assert!(plain.contains(word), "{word}: {plain}");
    }
    assert!(!frame.contains("[locked]") && !frame.contains("связанное"));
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
    s.sort = Sort::Smart;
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

#[cfg(test)]
mod prefs_effects_tests;
