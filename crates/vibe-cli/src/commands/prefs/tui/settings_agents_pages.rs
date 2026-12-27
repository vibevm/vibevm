#![deny(unsafe_code)]
use super::{registry::PageDecl, settings::GROUP_AGENTS};
use crate::commands::tg_i18n::UiLang;
use crate::commands::workspace_tui::agents_stage::settings::Settings;

pub(super) const PAGES: [(&str, &str, &str); 14] = [
    ("general", "Launch", "Запуск"),
    ("attention", "Attention", "Внимание"),
    ("terminal", "Terminal", "Терминал"),
    ("delivery", "Delivery", "Доставка"),
    ("clipboard", "Clipboard", "Буфер обмена"),
    ("limits", "Limits", "Лимиты"),
    ("power", "Power", "Питание"),
    ("automations", "Automations", "Автоматизации"),
    ("secrets", "Secrets", "Секреты"),
    ("mcp-skills", "MCP & Skills", "MCP и скиллы"),
    ("links", "Links", "Ссылки"),
    ("chat", "Chat", "Чат"),
    ("bots", "Bots", "Боты"),
    ("history", "History", "История"),
];
// Keep the renderer and selection slots stable; slot 8 was the retired Hosts page.
pub(super) fn slot(i: usize) -> usize {
    if i >= 8 { i + 1 } else { i }
}
fn position(id: &str) -> Option<usize> {
    let suffix = id.strip_prefix("vibe.prefs.agents.")?;
    PAGES.iter().position(|p| p.0 == suffix)
}
pub(super) fn index(id: &str) -> Option<usize> {
    position(id).map(slot)
}
pub(super) fn title(id: &str, l: UiLang) -> Option<&'static str> {
    if id == GROUP_AGENTS {
        return Some(l.tr("Agents", "Агенты"));
    }
    let (_, en, ru) = PAGES[position(id)?];
    Some(l.tr(en, ru))
}
pub(super) fn pages(l: UiLang) -> Vec<PageDecl> {
    let mut pages = vec![PageDecl::new(GROUP_AGENTS, l.tr("Agents", "Агенты"), "").with_weight(25)];
    for (i, (key, en, ru)) in PAGES.iter().enumerate() {
        pages.push(
            PageDecl::new(
                format!("{GROUP_AGENTS}.{key}"),
                l.tr(en, ru),
                description(slot(i), l),
            )
            .with_parent(GROUP_AGENTS)
            .with_weight(i as u32 + 1),
        );
    }
    pages
}
pub(super) fn description(i: usize, l: UiLang) -> &'static str {
    match i {
        0 => l.tr(
            "Choose which providers appear at launch.",
            "Какие программы доступны при запуске.",
        ),
        1 => l.tr(
            "Notifications from terminal windows.",
            "Уведомления из окон терминалов.",
        ),
        2 => l.tr(
            "Shell, scrolling and agent and terminal window behavior.",
            "Оболочка, прокрутка и поведение окон агентов и терминалов.",
        ),
        3 => l.tr(
            "How text reaches agents: paste, files, and Pocket.",
            "Как текст попадает к агентам: вставка, файлы, Карман.",
        ),
        4 => l.tr(
            "Copy, paste and program permissions.",
            "Копирование, вставка и права программ.",
        ),
        5 => l.tr(
            "Limit concurrent windows to control memory usage.",
            "Ограничьте число окон, чтобы сократить расход памяти.",
        ),
        6 => l.tr(
            "System sleep and display settings.",
            "Сон системы и отключение экрана.",
        ),
        7 => l.tr(
            "Workspace and session defaults for automated runs.",
            "Рабочее дерево и сеанс для автоматических запусков.",
        ),
        12 => l.tr("Chat layout and messages.", "Вид чата и сообщения."),
        13 => l.tr(
            "Bot identity and proactive scans.",
            "Имя бота и автоматические проверки.",
        ),
        9 => l.tr(
            "Secret storage and protection",
            "Хранение и защита секретов",
        ),
        10 => l.tr(
            "Listener and owned entries",
            "Сервер и записи в сторонних файлах",
        ),
        14 => l.tr(
            "Local search index. Changes apply immediately.",
            "Локальный индекс поиска. Изменения применяются сразу.",
        ),
        11 => l.tr(
            "Link actions, previews and trusted UNC hosts.",
            "Действия со ссылками, описание и доверенные хосты UNC.",
        ),
        _ => l.tr(
            "Shell commands on the local host.",
            "Команды оболочек на локальном хосте.",
        ),
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    SearchHistory,
    DeleteIndex,
    Activity(usize),
    Launch(usize),
    Teams,
    Notifications,
    Outside,
    Notice(&'static str),
    Muted,
    TargetWindows,
    Bell,
    Shell,
    Args,
    Scroll,
    Speed,
    Cursor,
    Blink,
    Copy,
    Separators,
    Guard,
    History,
    Wrap,
    Threshold,
    Ring,
    Click,
    Preview,
    Policy,
    Reset,
    Trim,
    Right,
    Middle,
    Limit,
    Awake,
    Screen,
    Sleep,
    SleepMinutes,
    Follow,
    Unc,
    Bright,
    Dim,
    Windows,
    Powershell,
}
use Field::*;
pub(super) struct Row {
    pub field: Field,
    pub section: &'static str,
    pub label: String,
}
pub(super) const TEAMS: [&str; 3] = ["off", "in-process", "native-panes-shim"];
#[derive(Clone, PartialEq)]
pub(super) struct Notices {
    pub flags: std::collections::BTreeMap<&'static str, bool>,
    pub muted: Vec<String>,
}
impl Default for Notices {
    fn default() -> Self {
        Self {
            flags: [("asking", true), ("review", true), ("shell-bell", false)].into(),
            muted: vec![],
        }
    }
}
impl Notices {
    pub fn toggle(&mut self, name: &str) {
        let flag = self.flags.get_mut(name).expect("known switch");
        *flag = !*flag;
    }
}
pub(super) fn rows(
    page: usize,
    l: UiLang,
    s: &Settings,
    windows: bool,
    multiple: bool,
) -> Vec<Row> {
    let mut v = vec![];
    macro_rules! row {(@title)=>{""};(@title $a:literal,$b:literal)=>{l.tr($a,$b)};($f:expr,$en:literal,$ru:literal $(,$e:literal,$r:literal)?)=>{v.push(Row{field:$f,label:l.tr($en,$ru).into(),section:row!(@title $($e,$r)?)})}}
    match page {
        0 => {
            for (i, (id, _)) in s.launch.iter().enumerate() {
                v.push(Row {
                    field: Launch(i),
                    label: id.clone(),
                    section: if i == 0 {
                        l.tr("LAUNCH MENU", "МЕНЮ ЗАПУСКА")
                    } else {
                        ""
                    },
                })
            }
            row!(
                Teams,
                "Claude Agent Teams",
                "Команды агентов Claude",
                "CLAUDE",
                "CLAUDE"
            );
        }
        1 => {
            row!(Notifications, "Notifications", "Уведомления");
            if s.notifications {
                row!(Outside, "Outside the current set", "Вне текущей подборки");
                row!(Notice("asking"), "Agent needs input", "Агент ждёт ответа");
                row!(Notice("review"), "Task complete", "Задача выполнена");
                row!(Notice("shell-bell"), "Shell bell", "Звонок оболочки");
                if multiple {
                    row!(Muted, "Muted hosts", "Беззвучные хосты");
                }
            }
        }
        2 => {
            if !cfg!(windows) {
                row!(Shell, "Shell", "Оболочка", "SHELL", "ОБОЛОЧКА");
                row!(Args, "Shell arguments", "Аргументы оболочки");
            }
            if !cfg!(windows) && multiple {
                row!(TargetWindows, "Windows target", "Целевой хост Windows");
            }
            if windows {
                row!(Windows, "Windows shell", "Оболочка Windows");
                row!(Powershell, "PowerShell version", "Версия PowerShell");
            }
            row!(
                Scroll,
                "Scrollback lines",
                "Строк в истории",
                "SCROLLING",
                "ПРОКРУТКА"
            );
            row!(Speed, "Mouse wheel", "Прокрутка колесом");
            row!(
                Cursor,
                "Cursor shape",
                "Форма курсора",
                "CURSOR AND APPEARANCE",
                "КУРСОР И ВИД"
            );
            row!(Blink, "Blink cursor", "Мигание курсора");
            row!(
                Copy,
                "Copy on selection",
                "Копировать при выделении",
                "MOUSE AND COPY",
                "МЫШЬ И КОПИРОВАНИЕ"
            );
            row!(Separators, "Word separators", "Разделители слов");
            row!(
                Guard,
                "Ask before stopping the shell",
                "Спрашивать перед остановкой оболочки",
                "SAFETY",
                "БЕЗОПАСНОСТЬ"
            );
            row!(
                History,
                "Command history",
                "История команд",
                "OTHER",
                "ПРОЧЕЕ"
            );
            row!(Bell, "Bell", "Звонок");
            row!(Bright, "Bold as bright", "Жирный как яркий");
            row!(Dim, "Dim inactive panes", "Приглушать окна вне фокуса");
            #[cfg(not(target_os = "windows"))]
            row!(Middle, "Middle-click paste", "Вставка средней кнопкой");
            row!(Follow, "Focus follows mouse", "Фокус следует за мышью");
            row!(Wrap, "Line wrapping", "Переносы строк");
        }
        3 => {
            row!(
                Threshold,
                "Send as a file if longer than",
                "Передать файлом, если длиннее",
                "PASTE",
                "ВСТАВКА"
            );
            row!(Ring, "Pocket keeps", "Карман хранит");
            row!(
                Policy,
                "Clipboard writes from programs",
                "Запись в буфер от программ в окнах",
                "CLIPBOARD",
                "БУФЕР ОБМЕНА"
            );
            row!(Reset, "Reset permissions…", "Сбросить разрешения…");
        }
        4 => {
            row!(
                Copy,
                "Copy on selection",
                "Копировать при выделении",
                "COPY",
                "КОПИРОВАНИЕ"
            );
            row!(Trim, "Trim whitespace", "Убирать пробелы в конце");
            row!(Right, "Right-click paste", "Вставка правой кнопкой");

            row!(
                Policy,
                "Clipboard writes from programs",
                "Запись в буфер от программ в окнах",
                "ACCESS",
                "ДОСТУП"
            );
            row!(Reset, "Reset permissions…", "Сбросить разрешения…");
        }
        5 => row!(
            Limit,
            "Concurrent windows",
            "Одновременных окон",
            "WINDOWS",
            "ОКНА"
        ),
        6 => {
            row!(
                Awake,
                "Prevent sleep",
                "Не давать компьютеру уснуть",
                "SLEEP",
                "СОН"
            );
            row!(Screen, "Keep display on", "Не гасить экран");
            row!(Sleep, "Park idle agents", "Усыплять простаивающих агентов");
            row!(
                SleepMinutes,
                "Minutes before parking (1–1440)",
                "Минут до сна (1–1440)"
            );
        }
        7 | 12 | 13 => return super::agents_activity::rows(page, l),
        14 => {
            row!(
                SearchHistory,
                "Search session text",
                "Поиск по тексту сессий"
            );
            row!(DeleteIndex, "Delete index", "Удалить индекс");
        }
        11 => {
            row!(
                Click,
                "Link clicks in Desk",
                "Щелчок по ссылке в Пульте",
                "LINKS",
                "ССЫЛКИ"
            );
            row!(Preview, "Load link preview", "Загружать описание ссылки");
            row!(Unc, "UNC hosts", "Хосты UNC");
        }
        _ => {
            row!(Shell, "Shell", "Оболочка", "LOCAL HOST", "ЛОКАЛЬНЫЙ ХОСТ");
        }
    }
    v
}

pub(super) fn persist_controls(
    app: &super::state::PrefsApp,
    old: &Settings,
    new: &Settings,
) -> anyhow::Result<()> {
    use vibe_settings::{
        agents::{Writer, save_setting},
        loader::Layer,
    };
    let fields = |s: &Settings| {
        [
            (
                "agents.agent_teams_mode",
                toml::Value::from(TEAMS[s.teams_mode]),
            ),
            ("agents.terminal.windows_shell", s.windows.clone().into()),
            (
                "agents.terminal.windows_powershell_version",
                s.powershell.clone().into(),
            ),
            ("agents.attention.enabled", s.notifications.into()),
            (
                "agents.attention.call_outside_set",
                Settings::OUTSIDE[s.outside_set].into(),
            ),
        ]
    };
    let path = app.paths.path(Layer::L1);
    for ((_, before), (key, value)) in fields(old).into_iter().zip(fields(new)) {
        if before != value {
            save_setting(path, Layer::L1, Writer::InteractiveTui, key, value)?;
        }
    }
    let a = &app.agents;
    for (&name, &flag) in &a.notices.flags {
        if a.saved_notices.flags[name] != flag {
            save_setting(
                path,
                Layer::L1,
                Writer::InteractiveTui,
                &format!("agents.attention.notify.{name}"),
                flag.into(),
            )?;
        }
    }
    if a.saved_notices.muted != a.notices.muted {
        save_setting(
            path,
            Layer::L1,
            Writer::InteractiveTui,
            "agents.attention.muted_hosts",
            toml::Value::try_from(&a.notices.muted)?,
        )?;
    }
    a.activity.persist(&app.paths)
}

#[test]
fn launch_and_attention_edit_canonical_settings() -> anyhow::Result<()> {
    use super::vis1a_settings_frames::{fixture, key, text};
    use crate::commands::tree::tui::theme::Tier;
    use ratatui_crossterm::crossterm::event::KeyCode as K;
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    for page in [0, 1] {
        let mut app = fixture(page, UiLang::En, Tier::T3);
        app.bind_paths(
            path.clone(),
            tmp.path().join("repo"),
            tmp.path().join("local"),
        );
        if page == 0 {
            key(&mut app, K::End);
            let frame = text(&mut app, 120, 40);
            assert!(frame.contains("Anthropic") && frame.contains("Windows") == cfg!(windows));
        }
        if page == 1 {
            key(&mut app, K::Down);
            key(&mut app, K::Left);
            key(&mut app, K::Down);
            key(&mut app, K::Right);
            key(&mut app, K::Home);
        }
        key(&mut app, K::Right);
        if page == 1 {
            assert!(!text(&mut app, 120, 40).contains("Outside"));
        }
        key(&mut app, K::F(2));
        assert_eq!(app.agents.dirty, 0, "{:?}", app.flash);
    }
    let raw = vibe_settings::loader::load_layer(&path)?;
    assert_eq!(
        raw["agents"]["agent_teams_mode"].as_str(),
        Some("in-process")
    );
    assert_eq!(raw["agents"]["attention"]["enabled"].as_bool(), Some(false));
    assert_eq!(
        raw["agents"]["attention"]["call_outside_set"].as_str(),
        Some("never")
    );
    assert_eq!(
        raw["agents"]["attention"]["notify"]["asking"].as_bool(),
        Some(false)
    );
    assert!(!raw.contains_key("agents_native"));
    Ok(())
}

pub(super) fn cycle(value: &mut String, options: &[&str], back: bool) {
    let i = options.iter().position(|v| *v == value).unwrap_or(0);
    *value = options[(i + if back { options.len() - 1 } else { 1 }) % options.len()].into();
}
impl super::agents_pages_state::AgentsPagesState {
    pub(super) fn windows(&self) -> bool {
        cfg!(windows) || self.target_windows
    }
    pub(super) fn page_rows(&self, page: usize, l: UiLang) -> Vec<Row> {
        let multiple = self.hosts.len() > 1
            || !matches!(self.draft.launch_host.as_str(), "" | "local" | "here");
        rows(page, l, &self.draft, self.windows(), multiple)
    }
}
impl super::state::PrefsApp {
    pub(super) fn load_controls(&mut self) {
        use vibe_settings::{
            agents::AgentSettings,
            loader::{Layer, LayeredRaw, load_layer},
        };
        let a = &mut self.agents;
        if a.controls_loaded || a.dirty != 0 {
            return;
        }
        a.controls_loaded = true;
        a.search_history = false;
        a.activity = super::agents_activity::Activity::load(&self.paths);
        let path = self.paths.path(Layer::L1);
        if !path.is_file() {
            return;
        }
        let Ok(l1) = load_layer(path) else {
            return;
        };
        let Ok(settings) = AgentSettings::resolve(&LayeredRaw {
            l1,
            ..Default::default()
        }) else {
            return;
        };
        a.search_history = settings
            .values
            .get("session_history")
            .and_then(|v| v.get("search_enabled"))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false);
        let prefs = settings.preferences;
        for (&name, flag) in &mut a.notices.flags {
            *flag = settings.values["attention"]["notify"][name]
                .as_bool()
                .expect("resolved switch");
        }
        a.notices.muted = prefs.attention.muted_hosts;
        a.saved_notices = a.notices.clone();
        for s in [&mut a.draft, &mut a.saved] {
            s.notifications = prefs.attention.enabled;
            s.outside_set = Settings::OUTSIDE
                .iter()
                .position(|v| *v == prefs.attention.call_outside_set)
                .unwrap_or(0);
            s.teams_mode = TEAMS
                .iter()
                .position(|v| *v == prefs.agent_teams_mode)
                .unwrap_or(0);
            s.windows.clone_from(&prefs.terminal.windows_shell);
            s.powershell
                .clone_from(&prefs.terminal.windows_powershell_version);
        }
    }
}

#[path = "settings_agents_pages_history.rs"]
mod settings_history_page;
