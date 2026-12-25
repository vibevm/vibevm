#![deny(unsafe_code)]
use super::*;
pub(super) const SCOPES: [Scope; 9] = [
    Scope::All,
    Scope::Launch,
    Scope::Windows,
    Scope::Desktops,
    Scope::Sessions,
    Scope::Commands,
    Scope::Grids,
    Scope::Text,
    Scope::Settings,
];
impl Scope {
    pub(super) fn name(self, l: UiLang) -> &'static str {
        match self {
            Self::All => l.tr("All", "Всё"),
            Self::Windows => l.tr("Windows", "Окна"),
            Self::Sessions => l.tr("Sessions", "Сессии"),
            Self::Desktops => l.tr("Desktops", "Столы"),
            Self::Commands => l.tr("Commands", "Команды"),
            Self::Grids => l.tr("Grids", "Сетки"),
            Self::Text => l.tr("Text", "Текст"),
            Self::Settings => l.tr("Settings", "Настройки"),
            Self::Launch => l.tr("Launch", "Запуск"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Window(WindowId),
    WindowText(WindowId),
    Desktop(WindowId),
    Session(vibe_mux::protocol::SessionId),
    AddFavorite,
    Command(ShellAction),
    Grid(String),
    Setting(crate::shell::workflows::settings::Setting),
    Launch(String, LaunchAction),
}
impl Intent {
    pub(super) fn scope(&self) -> Scope {
        match self {
            Self::Window(_) => Scope::Windows,
            Self::WindowText(_) => Scope::Text,
            Self::Session(_) => Scope::Sessions,
            Self::AddFavorite => Scope::Launch,
            Self::Desktop(_) => Scope::Desktops,
            Self::Command(_) => Scope::Commands,
            Self::Grid(_) => Scope::Grids,
            Self::Setting(_) => Scope::Settings,
            Self::Launch(..) => Scope::Launch,
        }
    }
}

impl Search {
    pub fn reset(&mut self) {
        self.launcher.picking = false;
        self.scope = Scope::All;
        self.query.clear();
        self.selected = 0;
        self.action = None;
        self.hits.clear();
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn cycle_scope(&mut self, reverse: bool, items: &[Item], lang: UiLang) {
        let i = SCOPES.iter().position(|&s| s == self.scope).unwrap();
        let step = if reverse { SCOPES.len() - 1 } else { 1 };
        self.launcher.picking = false;
        self.scope = SCOPES[(i + step) % SCOPES.len()];
        self.selected = 0;
        self.action = None;
        self.refresh(items, lang);
    }

    /// In the dedicated launcher Tab toggles item actions instead of changing scope.
    pub(crate) fn actions_open(&self) -> bool {
        self.action.is_some()
    }
    pub fn tab(&mut self) {
        if matches!(self.activate(), Some(Intent::Launch(..))) {
            self.action = self.action.is_none().then_some(0);
        }
    }
}

#[test]
fn cycle_filters_and_wraps() {
    let mut search = Search::default();
    let items = [
        Item::window(WindowId(1), "git", "", None),
        Item {
            name: "git".into(),
            preview: String::new(),
            intent: Intent::Command(ShellAction::Sessions),
        },
    ];
    let lang = UiLang::En;
    search.set(Scope::All, "git", &items, lang);
    for scope in SCOPES.into_iter().skip(1).chain([Scope::All]) {
        search.cycle_scope(false, &items, lang);
        assert_eq!(search.scope(), scope);
        if matches!(scope, Scope::Windows | Scope::Commands) {
            assert_eq!(search.hits.len(), 1);
            assert_eq!(search.activate().unwrap().scope(), scope);
        }
    }
    search.cycle_scope(true, &items, lang);
    assert_eq!(search.scope(), Scope::Settings);
}

pub(crate) fn options(
    items: &mut Vec<Item>,
    l: UiLang,
    p: crate::shell::workflows::settings::Preview,
) {
    use crate::{
        input::ShellAction as A,
        shell::{desktop::ribbon, workflows::settings::Setting::*},
    };
    let toggle = |on| {
        if on {
            l.tr("On", "Вкл.")
        } else {
            l.tr("Off", "Выкл.")
        }
        .to_owned()
    };
    for (setting, en, ru, preview) in [
        (Leader, "Leader", "Клавиша входа", format!("{:?}", p.leader)),
        (Ribbon, "Ribbon", "Лента", format!("{:?}", p.ribbon)),
        (Dock, "Dock", "Dock", format!("{:?}", p.dock)),
        (
            Motion,
            "Reduce motion",
            "Меньше движения",
            toggle(p.reduce_motion),
        ),
        (Theme, "Theme", "Тема", format!("{:?}", p.theme)),
        (Mouse, "Mouse", "Мышь", toggle(p.mouse)),
        (Slim, "Slim bar", "Тонкая строка", toggle(p.slim)),
        (
            Broadcast,
            "Broadcast",
            "Ввод во все окна",
            toggle(p.broadcast),
        ),
    ] {
        items.push(Item {
            name: l.tr(en, ru).into(),
            preview,
            intent: Intent::Setting(setting),
        });
    }
    let mut add = |name: &str, shortcut: String, a| {
        items.push(Item {
            name: format!("{name}\t{shortcut}"),
            preview: shortcut,
            intent: Intent::Command(a),
        })
    };
    for (id, name, key) in ribbon::commands(l, p.leader) {
        add(
            name,
            key,
            match id {
                "rename-desktop" => A::RenameWindow,
                "scroll" => A::EnterScroll,
                "close-window" => A::KillPane,
                _ => A::RibbonAction(id),
            },
        );
    }
    for (en, ru, key, a) in [
        (
            "Search everywhere",
            "Поиск везде",
            "Space",
            A::SearchEverywhere,
        ),
        ("Window menu", "Меню окна", ">", A::GreenMenu(WindowId(0))),
        (
            "Restore window",
            "Восстановить окно",
            "H",
            A::RestoreLastMinimized,
        ),
        ("Detach", "Отключиться", "d", A::Detach),
        ("Zoom window", "Развернуть окно", "z", A::ZoomPane),
        ("Next window", "Следующее окно", "o", A::NextPane),
        ("Last window", "Предыдущее окно", ";", A::LastPane),
        (
            "Split vertically",
            "Разделить вертикально",
            "\"",
            A::SplitVertical,
        ),
        (
            "Split horizontally",
            "Разделить горизонтально",
            "%",
            A::SplitHorizontal,
        ),
        ("Show windows", "Показать окна", "q", A::DisplayPanes),
        (
            "Swap previous window",
            "Поменять с предыдущим окном",
            "{",
            A::SwapPreviousPane,
        ),
        (
            "Swap next window",
            "Поменять со следующим окном",
            "}",
            A::SwapNextPane,
        ),
    ] {
        add(l.tr(en, ru), ribbon::chord(p.leader, key), a);
    }
}
