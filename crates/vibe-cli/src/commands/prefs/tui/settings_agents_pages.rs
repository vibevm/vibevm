#![deny(unsafe_code)]
use super::{registry::PageDecl, settings::GROUP_AGENTS};
use crate::commands::tg_i18n::UiLang;
use crate::commands::workspace_tui::agents_stage::settings::Settings;

pub(super) const PAGES: [(&str, &str, &str); 11] = [
    ("general", "General", "Общие"),
    ("attention", "Attention & bell", "Внимание и колокол"),
    ("terminal", "Terminal", "Терминал"),
    ("delivery", "Delivery", "Доставка"),
    ("clipboard", "Clipboard", "Буфер обмена"),
    ("limits", "Limits", "Лимиты"),
    ("power", "Power", "Питание"),
    ("automations", "Automations", "Автоматизации"),
    ("hosts", "Hosts", "Хосты"),
    ("secrets", "Secrets", "Секреты"),
    ("mcp-skills", "MCP & Skills", "MCP и скиллы"),
];
pub(super) fn index(id: &str) -> Option<usize> {
    let suffix = id.strip_prefix("vibe.prefs.agents.")?;
    PAGES.iter().position(|p| p.0 == suffix)
}
pub(super) fn title(id: &str, l: UiLang) -> Option<&'static str> {
    if id == GROUP_AGENTS {
        return Some(l.tr("Agents", "Агенты"));
    }
    let (_, en, ru) = PAGES[index(id)?];
    Some(l.tr(en, ru))
}
pub(super) fn pages(l: UiLang) -> Vec<PageDecl> {
    let mut pages = vec![PageDecl::new(GROUP_AGENTS, l.tr("Agents", "Агенты"), "").with_weight(25)];
    for (i, (key, en, ru)) in PAGES.iter().enumerate() {
        pages.push(
            PageDecl::new(
                format!("{GROUP_AGENTS}.{key}"),
                l.tr(en, ru),
                description(i, l),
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
            "How text reaches agents: paste, files, Pocket and links.",
            "Как текст попадает к агентам: вставка, файлы, Карман и ссылки.",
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
            "Automatic actions in terminal windows.",
            "Автоматические действия в окнах терминала.",
        ),
        9 => l.tr(
            "Secret storage and protection",
            "Хранение и защита секретов",
        ),
        10 => l.tr(
            "Listener and owned entries",
            "Сервер и записи в сторонних файлах",
        ),
        _ => l.tr(
            "Shell commands on the local host.",
            "Команды оболочек на локальном хосте.",
        ),
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    Launch(usize),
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
    Follow,
    Plain,
    Windows,
    Powershell,
}
use Field::*;
pub(super) struct Row {
    pub field: Field,
    pub section: &'static str,
    pub label: String,
}
pub(super) fn rows(page: usize, l: UiLang, s: &Settings) -> Vec<Row> {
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
        }
        1 => {
            row!(Bell, "Terminal bell", "Звонок", "ATTENTION", "ВНИМАНИЕ");
            row!(Blink, "Blink cursor", "Мигание курсора");
        }
        2 => {
            row!(Shell, "Shell", "Оболочка", "SHELL", "ОБОЛОЧКА");
            row!(Args, "Shell arguments", "Аргументы оболочки");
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
                Click,
                "Link click in Console",
                "Щелчок по ссылке в Пульте",
                "LINKS",
                "ССЫЛКИ"
            );
            row!(
                Preview,
                "Load link description",
                "Загружать описание ссылки"
            );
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
            row!(Middle, "Middle-click paste", "Вставка средней кнопкой");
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
            row!(Awake, "System sleep", "Сон системы", "SLEEP", "СОН");
            row!(Screen, "Keep display awake", "Не выключать экран");
        }
        7 => {
            row!(
                Follow,
                "Follow output",
                "Следить за выводом",
                "AUTOMATIC ACTIONS",
                "АВТОДЕЙСТВИЯ"
            );
            row!(
                Preview,
                "Load link description",
                "Загружать описание ссылки"
            );
            row!(Plain, "Detect plain links", "Распознавать обычные ссылки");
        }
        _ => {
            row!(Shell, "Shell", "Оболочка", "LOCAL HOST", "ЛОКАЛЬНЫЙ ХОСТ");
            row!(Windows, "Windows shell", "Оболочка Windows");
            row!(Powershell, "PowerShell", "PowerShell");
        }
    }
    v
}
