//! Context help is passive: no settings loads, transport probes or action dispatch.
use super::*;
use crate::commands::tree::tui::ui::{
    PAD_X, PAD_Y, Window,
    modal_frame::{ModalAir, popup_size},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind};
#[derive(Default)]
pub(super) struct Help {
    pub open: bool,
    pub(super) offset: usize,
}
impl Help {
    pub fn handle(&mut self, event: &Event) -> bool {
        if !self.open {
            return false;
        }
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Char('?') | KeyCode::Esc => {
                    self.open = false;
                    self.offset = 0;
                }
                KeyCode::Down => self.offset = self.offset.saturating_add(1),
                KeyCode::Up => self.offset = self.offset.saturating_sub(1),
                KeyCode::PageDown => self.offset = self.offset.saturating_add(5),
                KeyCode::PageUp => self.offset = self.offset.saturating_sub(5),
                _ => {}
            }
        }
        true
    }
    pub fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        screen: Screen,
        hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
    ) {
        if !self.open {
            return;
        }
        let mut rows = lines(lang, screen);
        let mut title = lang
            .tr(
                "Keyboard Shortcuts · Esc close",
                "Сочетания клавиш · Esc закрыть",
            )
            .to_owned();
        if theme.tier().uses_ascii_frames() {
            for row in rows.iter_mut().chain(std::iter::once(&mut title)) {
                *row = row.replace("◆", "*").replace("·", "|").replace("–", "-");
            }
        }
        let max_w = area.width.saturating_sub(4).min(92).max(1).min(area.width);
        let max_h = area.height.saturating_sub(2).max(1).min(area.height);
        let max_line_cols = rows
            .iter()
            .map(|s| ratatui_core::text::Line::raw(s.as_str()).width())
            .max()
            .unwrap_or(0) as u16;
        let cols = max_line_cols.min(max_w.saturating_sub(2 + 2 * PAD_X));
        let count = (rows.len() as u16).min(max_h.saturating_sub(2 + 2 * PAD_Y));
        let (width, height) = popup_size(
            area,
            cols,
            count,
            0,
            36.min(max_w),
            max_w,
            8.min(max_h),
            max_h,
        );
        let inner = Window::centered(area, buf, title, width, height, theme);
        use crate::commands::tree::tui::ui::hit_map::HitTarget;
        hits.push(
            area,
            HitTarget::Key(
                KeyCode::Esc,
                ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
            ),
        );
        hits.block(Rect::new(
            inner.x.saturating_sub(1),
            inner.y.saturating_sub(1),
            inner.width.saturating_add(2),
            inner.height.saturating_add(2),
        ));
        let content = ModalAir::for_inner(inner, count, 0, cols).content_rect(inner);
        let start = self
            .offset
            .min(rows.len().saturating_sub(content.height as usize));
        for (i, line) in rows
            .iter()
            .skip(start)
            .take(content.height as usize)
            .enumerate()
        {
            buf.set_stringn(
                content.x,
                content.y + i as u16,
                line,
                content.width as usize,
                if line.starts_with("*") || line.starts_with('◆') {
                    theme.accent()
                } else {
                    theme.text()
                },
            );
        }
    }
}
fn lines(l: UiLang, s: Screen) -> Vec<String> {
    let mut rows = vec![
        l.tr("◆ Workspace", "◆ Рабочая область"),
        l.tr(
            "1 Projects · Shift+1..3 · 2–9 Screens · 0 Settings",
            "1 Проекты · Shift+1..3 · 2–9 Экраны · 0 Настройки",
        ),
        l.tr(
            "F1 / Ctrl+P / Ctrl+Shift+P / Shift twice   Search everywhere",
            "F1 / Ctrl+P / Ctrl+Shift+P / два Shift   Поиск везде",
        ),
        l.tr(
            "?   Help       Esc / Ctrl+W   Back       q   Quit",
            "?   Справка       Esc / Ctrl+W   Назад       q   Выход",
        ),
    ];
    rows.push(l.tr(
        "Ctrl+K: open Commit in Worktrees block; focus message in Commit",
        "Ctrl+K: открыть Коммит в блоке рабочих деревьев; перейти к сообщению в Коммите",
    ));
    rows.extend([
        l.tr(
            "[1] Projects · [2] Files · [3] Commit · [4] Log · [5] Worktrees",
            "[1] Проекты · [2] Файлы · [3] Коммит · [4] Журнал · [5] Рабочие деревья",
        ),
        l.tr(
            "[6] Branches · [7] Tree · [8] Repos · [9] Network · [0] Settings",
            "[6] Ветки · [7] Дерево · [8] Репозитории · [9] Сеть · [0] Настройки",
        ),
    ]);
    let keybar;
    rows.extend(match s {
        Screen::Log => [
 l.tr("◆ [4] Log", "◆ [4] Журнал"),
 l.tr("Tab: panes · b: branches · Enter: filter/details/file · /: filters · f: family · Ctrl+G: go to · Ctrl+R: refresh", "Tab: панели · b: ветки · Enter: фильтр/детали/файл · /: фильтры · f: семья · Ctrl+G: перейти · Ctrl+R: обновить"),
 l.tr("Space/Ins: mark · y: copy hash · t: tag · F8: delete tag · Ctrl+Z: undo · F2/F9: menu · F3: diff · F4: files · n/F7: branch help · w/c/x: unavailable", "Space/Ins: отметить · y: хеш · t: тег · F8: удалить тег · Ctrl+Z: отмена · F2/F9: меню · F3: изменения · F4: файлы · n/F7: о ветках · w/c/x: недоступно"),
 ],
 Screen::Projects | Screen::Bookmarks => [
            s.label(l, false),
            s.stub_description(l).unwrap_or(""),
            "F1: Search · 0: Settings",
        ],
        Screen::Commit => [
            l.tr("◆ [3] Commit", "◆ [3] Коммит"),
            l.tr("Space: check · g: group · F2/F9: menu · F4: files · i: Properties", "Space: выбрать · g: группы · F2/F9: меню · F4: файлы · i: Свойства"),
            l.tr("Ctrl+K: message · Ctrl+S/Ctrl+Enter: Commit · Ctrl+Z: undo text / vwt", "Ctrl+K: сообщение · Ctrl+S/Ctrl+Enter: Коммит · Ctrl+Z: отмена ввода / vwt"),
        ],
        Screen::Worktrees => {
            keybar = super::worktrees::format_keybar(false, l, false);
            [
                l.tr("◆ [5] Worktrees", "◆ [5] Рабочие деревья"),
                keybar.as_str(),
                l.tr(
                    "v: View · h: Family · z: Files · f: Compare · F11: Zen/Full",
                    "v: Вид · h: Семья · z: Файлы · f: Сравнить · F11: Дзен/Полный",
                ),
            ]
        }
        Screen::Branches => [
            l.tr("◆ [6] Branches", "◆ [6] Ветки"),
            l.tr(
                "F3: Snapshot/Files · F4: Open · F6: Place · F7: Create",
                "F3: Снимок/Файлы · F4: Открыть · F6: Место · F7: Создать",
            ),
            l.tr(
                "Shift+F6: Rename · F8: Delete · Ctrl+Z: Undo\n○ clean · ✎ dirty/shelved · ☁ remote · ! missing",
                "Shift+F6: Переименовать · F8: Удалить · Ctrl+Z: Отменить\n○ чисто · ✎ правки/полка · ☁ сервер · ! нет",
            ),
        ],
        Screen::Files => [l.tr("◆ [2] Files", "◆ [2] Файлы"), "F11: Zen / Full", ""],
        Screen::Tree => [
            l.tr(
                "◆ Project tree · Alt+W Worktrees",
                "◆ Дерево проекта · Alt+W Рабочие деревья",
            ),
            l.tr(
                "↑ ↓   Select     Enter   Inspect      /   Search",
                "↑ ↓   Выбор     Enter   Карточка      /   Поиск",
            ),
            l.tr(
                "g   Published package      Ctrl+O   Open project",
                "g   Опубликованный пакет      Ctrl+O   Открыть проект",
            ),
        ],
        Screen::Repos => [
            l.tr("◆ Repositories", "◆ Репозитории"),
            l.tr(
                "Tab   Panes      Enter   Profile      a / F2   Actions",
                "Tab   Панели      Enter   Карточка      a / F2   Действия",
            ),
            l.tr(
                "F5   Copy between repos     C   Cache     /   Filter",
                "F5   Копирование     C   Кэш     /   Фильтр",
            ),
        ],
        Screen::Network => [
            l.tr("◆ Network", "◆ Сеть"),
            l.tr(
                "Space   Fold     Enter   Open repository     a / F2   Actions",
                "Пробел   Свернуть     Enter   Открыть репозиторий     a / F2   Действия",
            ),
            l.tr(
                "l   Login     C   Local cache     /   Filter",
                "l   Вход     C   Локальный кэш     /   Фильтр",
            ),
        ],
        Screen::Contribute => [
            l.tr("◆ Contributions", "◆ Вклад"),
            l.tr(
                "Tab   Panes     Space   Stage     +   Add package",
                "Tab   Панели     Пробел   Выбрать     +   Добавить пакет",
            ),
            l.tr(
                "e   Publish settings     P   Review staged deployment",
                "e   Настройки публикации     P   Просмотр плана публикации",
            ),
        ],
        Screen::Settings => [
            l.tr("◆ Settings", "◆ Настройки"),
            l.tr(
                "Tab   Tree/form     Enter   Edit     Ctrl+S   Save",
                "Tab   Дерево/форма     Enter   Изменить     Ctrl+S   Сохранить",
            ),
            l.tr(
                "Esc   Back or review unsaved changes",
                "Esc   Назад или просмотр несохранённых изменений",
            ),
        ],
    });
    rows.extend([
        l.tr("◆ Editor", "◆ Редактор"),
        l.tr(
            "F2 / Ctrl+S   Save     Esc / F10 / Ctrl+W   Close     F9   Actions menu",
            "F2 / Ctrl+S   Сохранить     Esc / F10 / Ctrl+W   Закрыть     F9   Меню действий",
        ),
        l.tr(
            "F7 / Ctrl+F   Find     Ctrl+R   Replace     Ctrl+G   Go to line",
            "F7 / Ctrl+F   Найти     Ctrl+R   Заменить     Ctrl+G   Перейти к строке",
        ),
        l.tr(
            "Ctrl+D   Duplicate line     Alt+V   Minimap",
            "Ctrl+D   Дублировать строку     Alt+V   Миникарта",
        ),
        l.tr(
            "Ctrl+Z   Undo     Ctrl+Y / Ctrl+Shift+Z   Redo",
            "Ctrl+Z   Отменить     Ctrl+Y / Ctrl+Shift+Z   Повторить",
        ),
        l.tr(
            "Alt+Left / Alt+Right   Back / Forward     Alt+E   Last edit location",
            "Alt+Left / Alt+Right   Назад / Вперёд     Alt+E   Место последней правки",
        ),
        l.tr("◆ Markdown editor", "◆ Редактор Markdown"),
        l.tr(
            "F3 / Ctrl+E   Cycle view     F4 / Alt+P   Split     Alt+T   Telegram mode",
            "F3 / Ctrl+E   Вид     F4 / Alt+P   Разделить     Alt+T   Режим Telegram",
        ),
        l.tr(
            "Alt+Z   Fit/column     Alt+[ / ] or Ctrl+- / =   Width",
            "Alt+Z   Колонка/по ширине     Alt+[ / ] или Ctrl+- / =   Ширина",
        ),
        l.tr(
            "Ctrl+B/I/U/K   Bold / italic / underline / link",
            "Ctrl+B/I/U/K   Жирный / курсив / подчёркивание / ссылка",
        ),
        l.tr(
            "Alt+S/O/C   Strike / spoiler / code     Alt+1/2/3   Heading",
            "Alt+S/O/C   Зачёркивание / спойлер / код     Alt+1/2/3   Заголовок",
        ),
        l.tr(
            "Alt+Q   Quote      Alt+G   Image",
            "Alt+Q   Цитата      Alt+G   Изображение",
        ),
    ]);
    rows.into_iter()
        .flat_map(str::lines)
        .map(String::from)
        .collect()
}

#[test]
fn branches_help_includes_a_separate_glyph_legend() {
    let rows = lines(UiLang::En, Screen::Branches);
    assert!(
        rows.iter()
            .any(|r| r == "○ clean · ✎ dirty/shelved · ☁ remote · ! missing")
    );
}

#[cfg(test)]
#[path = "z1_z2_t0_tests.rs"]
mod z1_z2_t0_tests;
