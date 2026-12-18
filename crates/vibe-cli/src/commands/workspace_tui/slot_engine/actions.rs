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
    localized_actions(context, crate::commands::tg_i18n::UiLang::En)
}

fn localized_actions(
    context: ActionContext,
    lang: crate::commands::tg_i18n::UiLang,
) -> Vec<ResolvedAction> {
    ACTIONS
        .iter()
        .map(|def| {
            let enabled = !(context.selector_mode && selector_forbidden(def.id));
            let vwt_rule_note = match def.id {
                SlotActionId::CycleSlotProvider => Some(lang.tr(
                    "Worktree: Ctrl+T changes provider; MC marks items",
                    "Рабочее дерево: Ctrl+T меняет источник; в MC отмечает элементы",
                )),
                SlotActionId::Undo => Some(lang.tr(
                    "Worktree: Ctrl+Z undoes an operation; it does not suspend the shell",
                    "Рабочее дерево: Ctrl+Z отменяет операцию, не приостанавливая оболочку",
                )),
                SlotActionId::Search => Some(lang.tr(
                    "Worktree: F1 searches actions; MC opens help",
                    "Рабочее дерево: F1 открывает поиск действий; в MC открывает справку",
                )),
                SlotActionId::PurgeNow => Some(lang.tr(
                    "Worktree: Shift+F8 asks first and defaults to Cancel, unlike MC F8 deletion",
                    "Рабочее дерево: Shift+F8 требует подтверждения; по умолчанию выбрана отмена, в отличие от F8 в MC",
                )),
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
                    Some(lang.tr("Unavailable in selector mode", "Недоступно в режиме выбора"))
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

/// Word wrapping shared by the action columns; widths are terminal cells.
pub(crate) fn wrap_action_text(text: &str, width: u16) -> Vec<String> {
    use ratatui_core::text::Line;
    let width = usize::from(width.max(1));
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && Line::raw(format!("{line} {word}")).width() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        for c in word.chars() {
            if !line.is_empty() && Line::raw(format!("{line}{c}")).width() > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(c);
        }
    }
    lines.push(line);
    lines
}

/// One visual-row layout for both hosts, including the selected note continuation.
pub(crate) fn draw_action_menu(
    area: ratatui_core::layout::Rect,
    buf: &mut ratatui_core::buffer::Buffer,
    theme: &crate::commands::tree::tui::theme::Theme,
    lang: crate::commands::tg_i18n::UiLang,
    title: &str,
    context: ActionContext,
    selected: usize,
) {
    draw_mapped_menu(area, buf, theme, lang, title, context, selected, |a| {
        a.shortcut.to_owned()
    });
}
pub(crate) fn draw_mapped_menu(
    area: ratatui_core::layout::Rect,
    buf: &mut ratatui_core::buffer::Buffer,
    theme: &crate::commands::tree::tui::theme::Theme,
    lang: crate::commands::tg_i18n::UiLang,
    title: &str,
    context: ActionContext,
    selected: usize,
    shortcut: impl Fn(&ResolvedAction) -> String,
) {
    use crate::commands::tree::tui::ui::Window;
    use ratatui_core::layout::Rect;
    let width = area.width.min(92);
    let inner_w = width.saturating_sub(2);
    let gap = if inner_w >= 90 { 1 } else { 2 };
    let key_w = 23.min(inner_w / 3);
    let act_w = 22.min(inner_w / 3);
    let note_w = inner_w.saturating_sub(key_w + act_w + 2 * gap);
    let mut visual = Vec::new();
    let mut selected_start = 0;
    let mut selected_end = 0;
    for (i, a) in localized_actions(context, lang).iter().enumerate() {
        let keys = wrap_action_text(&shortcut(a), key_w);
        let labels = wrap_action_text(lang.tr(a.label_en, a.label_ru), act_w);
        let notes = wrap_action_text(a.disabled_reason.or(a.vwt_rule_note).unwrap_or(""), note_w);
        if i == selected {
            selected_start = visual.len();
        }
        for row in 0..keys.len().max(labels.len()).max(notes.len()) {
            visual.push((
                i,
                a.enabled,
                keys.get(row).cloned().unwrap_or_default(),
                labels.get(row).cloned().unwrap_or_default(),
                notes.get(row).cloned().unwrap_or_default(),
            ));
        }
        if i == selected {
            selected_end = visual.len();
        }
    }
    let height = (visual.len() as u16 + 3).min(area.height);
    let inner = Window::centered(area, buf, title.to_owned(), width, height, theme);
    if inner.is_empty() {
        return;
    }
    let act_x = inner.x.saturating_add(key_w + gap).min(inner.right());
    let note_x = act_x.saturating_add(act_w + gap).min(inner.right());
    let overflow = visual.len() > inner.height as usize && inner.height >= 2;
    let visible_h = inner.height - u16::from(overflow);
    let start = selected_end
        .saturating_sub(visible_h as usize)
        .min(selected_start);
    for (y, (i, enabled, key, label, note)) in visual
        .iter()
        .skip(start)
        .take(visible_h as usize)
        .enumerate()
    {
        let y = inner.y + y as u16;
        let style = if *i == selected {
            theme.selection()
        } else if *enabled {
            theme.text()
        } else {
            theme.dim()
        };
        if *i == selected {
            buf.set_style(Rect::new(inner.x, y, inner.width, 1), style);
        }
        buf.set_stringn(inner.x, y, key, key_w as usize, style);
        buf.set_stringn(
            act_x,
            y,
            label,
            usize::from(act_w.min(inner.right() - act_x)),
            style,
        );
        buf.set_stringn(
            note_x,
            y,
            note,
            note_w as usize,
            if *i == selected { style } else { theme.dim() },
        );
    }
    if overflow {
        let below = visual.len().saturating_sub(start + visible_h as usize);
        let indicator = format!("↑ {start} more · ↓ {below} more · ↑↓ scroll");
        buf.set_stringn(
            inner.x,
            inner.bottom() - 1,
            indicator,
            inner.width as usize,
            theme.dim(),
        );
    }
}

#[test]
fn localized_menu_rows_are_clean() {
    use crate::commands::tg_i18n::UiLang;
    for lang in [UiLang::En, UiLang::Ru] {
        for selector_mode in [true, false] {
            for a in localized_actions(ActionContext { selector_mode }, lang) {
                for text in [
                    a.shortcut,
                    lang.tr(a.label_en, a.label_ru),
                    a.disabled_reason.unwrap_or_default(),
                    a.vwt_rule_note.unwrap_or_default(),
                ] {
                    super::super::quick_actions::assert_clean_label(text);
                }
            }
        }
    }
}
