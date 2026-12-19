#![deny(unsafe_code)]
use super::*;

pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_EDITOR_SHELL,"vibe.editor.shell";
        "toggle.wrap", "Toggle word wrap", "Перенос строк", "Alt+Z,Shift+F5", Safe;
        "toggle.fit", "Fit to window", "По ширине окна", "Alt+U", Safe;
        "toggle.marks", "Formatting marks", "Знаки форматирования", "Alt+8,Shift+F8", Safe;
        "toggle.lock", "Lock editing", "Блокировка редактирования", "Ctrl+L", Safe;
        "width.narrow", "Narrow sheet", "Сузить лист", "Alt+,,Alt+[,Ctrl+-", Safe;
        "width.widen", "Widen sheet", "Расширить лист", "Alt+.,Alt+],Ctrl+=,Ctrl++", Safe;
        "ribbon.menu", "Open ribbon", "Открыть ленту", "F9,Ctrl+T", Safe;
        "all.commands", "All commands", "Все команды", "", Safe;
        "ribbon.pin", "Pin ribbon", "Закрепить ленту", "Shift+F9,Ctrl+F1", Safe;
        "ribbon.mode", "Ribbon mode", "Режим ленты", "", Safe;
        "keytips.mode", "Key tips", "Подсказки клавиш", "", Safe;
        "ruler.menu", "Ruler", "Линейка", "", Safe;
        "focus.next", "Next focus area", "Следующая область", "F6", Safe;
        "focus.prev", "Previous focus area", "Предыдущая область", "Shift+F6", Safe;
        "tab.file", "File tab", "Вкладка «Файл»", "Alt+F", Safe;
        "tab.layout", "Layout tab", "Вкладка «Макет»", "Alt+L", Safe;
        "tab.view", "View tab", "Вкладка «Вид»", "Alt+W", Safe;
        "tab.context", "Context tab", "Контекстная вкладка", "Alt+J", Safe;
        "file.info", "File information", "Сведения о файле", "", Safe;
        "file.stats", "Statistics", "Статистика", "", Safe;
        "open.appearance", "Appearance settings", "Настройки внешнего вида", "", Safe;
        "width.focus", "Focus width", "Ширина для чтения", "", Safe;
        "layout.symmetric", "Symmetric layout", "Симметричный макет", "", Safe;
        "margins.menu", "Margins", "Поля", "", Safe;
        "margins.dialog", "Custom margins", "Настроить поля", "", Safe;
        "spacing.menu", "Line spacing", "Межстрочный интервал", "", Safe;
        "toggle.compact", "Compact layout", "Компактный макет", "", Safe;
        "layout.save.default", "Save layout as default", "Сохранить макет по умолчанию", "", Safe;
        "layout.reset.doc", "Reset document layout", "Сбросить макет документа", "", Safe;
    }
    for (group, old, target) in [
        ("vibe.editor", "toggle.wrap", "toggle.wrap"),
        ("vibe.editor", "toggle.marks", "toggle.marks"),
        ("vibe.markdown.editor", "width", "toggle.fit"),
        ("vibe.markdown.editor", "narrow", "width.narrow"),
        ("vibe.markdown.editor", "wide", "width.widen"),
        ("vibe.editor", "menu", "ribbon.menu"),
        ("vibe.markdown.editor", "menu", "ribbon.menu"),
    ] {
        b.registry
            .alias(
                ActionAddr::new(group, old).unwrap(),
                ActionAddr::new("vibe.editor.shell", target).unwrap(),
            )
            .expect("unique legacy editor address");
    }
}
