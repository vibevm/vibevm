//! One catalogue for menu, key bar, search and selector filtering.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotActionId {
    SwitchProjects,
    SwitchBookmarks,
    SwitchContributions,
    Search,
    Menu,
    FilesInOpposite,
    OpenInDualFiles,
    OpenOrAgent,
    Copy,
    Move,
    RenameOrRelabel,
    Create,
    DeleteToTrash,
    PurgeNow,
    Merge,
    CycleView,
    QuickPreview,
    PropertiesCard,
    Undo,
    SwapSlots,
    CycleSlotProvider,
    MoreColumns,
    FewerColumns,
    HistoryBack,
    HistoryForward,
    HistoryMenu,
    VirtualPlaces,
}

impl SlotActionId {
    pub fn key(self) -> ratatui_crossterm::crossterm::event::KeyEvent {
        use SlotActionId::*;
        use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
        let (code, mods) = match self {
            SwitchProjects => (K::Char('1'), M::SHIFT),
            SwitchBookmarks => (K::Char('2'), M::SHIFT),
            SwitchContributions => (K::Char('3'), M::SHIFT),
            Search => (K::F(1), M::NONE),
            Menu => (K::F(2), M::NONE),
            FilesInOpposite => (K::F(3), M::NONE),
            OpenInDualFiles => (K::F(3), M::SHIFT),
            OpenOrAgent => (K::F(4), M::NONE),
            Copy => (K::F(5), M::NONE),
            Move => (K::F(6), M::NONE),
            RenameOrRelabel => (K::F(6), M::SHIFT),
            Create => (K::F(7), M::NONE),
            DeleteToTrash => (K::F(8), M::NONE),
            PurgeNow => (K::F(8), M::SHIFT),
            Merge => (K::Char('m'), M::NONE),
            CycleView => (K::Char('v'), M::NONE),
            QuickPreview => (K::Char(' '), M::NONE),
            PropertiesCard => (K::Char('i'), M::NONE),
            Undo => (K::Char('z'), M::CONTROL),
            SwapSlots => (K::Char('u'), M::CONTROL),
            CycleSlotProvider => (K::Char('t'), M::CONTROL),
            MoreColumns => (K::Char('>'), M::ALT),
            FewerColumns => (K::Char('<'), M::ALT),
            HistoryBack => (K::Char('y'), M::ALT),
            HistoryForward => (K::Char('u'), M::ALT),
            HistoryMenu => (K::Char('h'), M::ALT),
            VirtualPlaces => (K::Char('\\'), M::CONTROL),
        };
        KeyEvent::new(code, mods)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ActionContext {
    pub selector_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAction {
    pub id: SlotActionId,
    pub shortcut: &'static str,
    pub label_en: &'static str,
    pub label_ru: &'static str,
    pub enabled: bool,
    pub disabled_reason: Option<&'static str>,
    pub vwt_rule_note: Option<&'static str>,
}

struct ActionDef {
    id: SlotActionId,
    shortcut: &'static str,
    label_en: &'static str,
    label_ru: &'static str,
}

macro_rules! catalogue {
    ($(($id:ident, $shortcut:literal, $en:literal, $ru:literal)),* $(,)?) => {
        const ACTIONS: &[ActionDef] = &[$(ActionDef {
            id: SlotActionId::$id, shortcut: $shortcut, label_en: $en, label_ru: $ru,
        }),*];
    };
}

catalogue!(
    (SwitchProjects, "Shift+1", "Projects", "Проекты"),
    (SwitchBookmarks, "Shift+2", "Bookmarks", "Закладки"),
    (SwitchContributions, "Shift+3", "Contributions", "Вклад"),
    (Search, "F1 / Shift+Shift", "Search", "Поиск"),
    (Menu, "F2 / F9", "Menu", "Меню"),
    (
        FilesInOpposite,
        "F3",
        "Files in opposite slot",
        "Файлы в другом слоте"
    ),
    (
        OpenInDualFiles,
        "Shift+F3",
        "Open in Files",
        "Открыть в Файлах"
    ),
    (OpenOrAgent, "F4", "Open / agent", "Открыть / агент"),
    (Copy, "F5", "Copy", "Копировать"),
    (Move, "F6", "Move", "Переместить"),
    (
        RenameOrRelabel,
        "Shift+F6",
        "Rename / relabel",
        "Имя / метка"
    ),
    (Create, "F7 / n", "Create", "Создать"),
    (DeleteToTrash, "F8 / d", "Move to trash", "В корзину"),
    (
        PurgeNow,
        "Shift+F8 / Shift+Delete",
        "Purge permanently",
        "Удалить навсегда"
    ),
    (Merge, "m", "Merge", "Влить"),
    (CycleView, "v", "Next view", "Следующий вид"),
    (QuickPreview, "Space", "Quick preview", "Быстрый просмотр"),
    (PropertiesCard, "i", "Properties", "Свойства"),
    (Undo, "Ctrl+Z", "Undo last operation", "Отменить действие"),
    (SwapSlots, "Ctrl+U", "Swap slots", "Поменять слоты"),
    (
        CycleSlotProvider,
        "Ctrl+T",
        "Next slot provider",
        "Сменить содержимое слота"
    ),
    (MoreColumns, "Alt+>", "More columns", "Больше колонок"),
    (FewerColumns, "Alt+<", "Fewer columns", "Меньше колонок"),
    (HistoryBack, "Alt+Y", "Back", "Назад"),
    (HistoryForward, "Alt+U", "Forward", "Вперёд"),
    (HistoryMenu, "Alt+H", "History", "История"),
    (
        VirtualPlaces,
        "Ctrl+\\",
        "Virtual places",
        "Виртуальные места"
    ),
);

fn selector_forbidden(id: SlotActionId) -> bool {
    use SlotActionId::*;
    matches!(
        id,
        OpenOrAgent | Copy | Move | RenameOrRelabel | DeleteToTrash | PurgeNow | Merge | Undo
    )
}

/// Includes disabled entries so dispatch can reject stale menu/search selections.
pub fn resolve_actions(context: ActionContext) -> Vec<ResolvedAction> {
    ACTIONS
        .iter()
        .map(|def| {
            let enabled = !(context.selector_mode && selector_forbidden(def.id));
            let vwt_rule_note = match def.id {
                SlotActionId::CycleSlotProvider => {
                    Some("vwt: Ctrl+T changes provider; MC marks items")
                }
                SlotActionId::Undo => {
                    Some("vwt: Ctrl+Z undoes an operation; it does not suspend the shell")
                }
                SlotActionId::Search => Some("vwt: F1 searches actions; MC opens help"),
                SlotActionId::PurgeNow => Some(
                    "vwt: Shift+F8 purges only after a Cancel-default modal; unlike MC F8 deletion",
                ),
                _ => None,
            };
            ResolvedAction {
                id: def.id,
                shortcut: def.shortcut,
                label_en: def.label_en,
                label_ru: def.label_ru,
                enabled,
                disabled_reason: if enabled {
                    None
                } else {
                    Some("disabled in +wtui selector mode")
                },
                vwt_rule_note,
            }
        })
        .collect()
}

/// All visible surfaces consume this same projection of the registry.
pub fn visible_actions(context: ActionContext) -> Vec<ResolvedAction> {
    resolve_actions(context)
        .into_iter()
        .filter(|action| action.enabled)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualPlaceKind {
    Pinned,
    Recent,
    Trash,
    Leaks,
    SavedFilters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualPlace {
    pub kind: VirtualPlaceKind,
    pub label_en: &'static str,
    pub label_ru: &'static str,
}

pub const VIRTUAL_PLACES: &[VirtualPlace] = &[
    VirtualPlace {
        kind: VirtualPlaceKind::Pinned,
        label_en: "Pinned",
        label_ru: "Закреплённые",
    },
    VirtualPlace {
        kind: VirtualPlaceKind::Recent,
        label_en: "Recent",
        label_ru: "Недавние",
    },
    VirtualPlace {
        kind: VirtualPlaceKind::Trash,
        label_en: "Trash",
        label_ru: "Корзина",
    },
    VirtualPlace {
        kind: VirtualPlaceKind::Leaks,
        label_en: "Leaks",
        label_ru: "Утечки",
    },
    VirtualPlace {
        kind: VirtualPlaceKind::SavedFilters,
        label_en: "Saved filters",
        label_ru: "Готовые отборы",
    },
];
