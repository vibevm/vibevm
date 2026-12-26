#![deny(unsafe_code)]
use super::*;

pub const RESERVED_EDITOR_SHELL_CHORDS: &[(&str, &str)] = &[
    ("Alt+M", "editor.bookmark.toggle"),
    ("Ctrl+F11", "editor.bookmark.named"),
    ("Shift+F11", "editor.bookmark.list"),
    ("Ctrl+Alt+Z", "editor.review.reject"),
];

pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_EDITOR_SHELL,"vibe.editor.shell";
        "scm.send.review.notes","Send review notes","Отправить замечания","",Safe;
        "symbol.workspace","Go to workspace symbol","К символу проекта","",Safe;
        "review.note","Add review note","Добавить заметку","",Safe;
        "blame.toggle", "Toggle line blame", "Авторство строк", "Alt+B", Safe;
        "goto.open", "Go to...", "Перейти…", "F5", Safe;
        "goto.next", "Next in list", "Следующее в списке", "Alt+PageDown", Safe;
        "goto.prev", "Previous in list", "Предыдущее в списке", "Alt+PageUp", Safe;
        "markup.less", "Less markup", "Разметка меньше", "Alt+-", Safe;
        "markup.more", "More markup", "Разметка больше", "Alt+=", Safe;
        "toggle.wrap", "Toggle word wrap", "Перенос по словам", "Alt+Z,Shift+F5", Safe;
        "toggle.fit", "Fit to window", "По ширине окна", "Alt+U", Safe;
        "toggle.marks", "Formatting marks", "Непечатаемые знаки", "Alt+8,Shift+F8", Safe;
        "toggle.lock", "Size lock", "Замок размеров", "Ctrl+L", Safe;
        "width.narrow", "Narrow sheet", "Текст уже", "Alt+,,Alt+[,Ctrl+-", Safe;
        "width.widen", "Widen sheet", "Текст шире", "Alt+.,Alt+],Ctrl+=,Ctrl++", Safe;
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
        "tab.review", "Review tab", "Вкладка «Рецензирование»", "Alt+R", Safe;
        "review.popup", "Hunk actions", "Окно пометки", "Alt+Shift+R", Safe;
        "review.show.final", "Show: Final", "Показ: Итог", "", Safe;
        "review.show.review", "Show: Review", "Показ: Правки", "", Safe;
        "review.show.original", "Show: Original", "Показ: Как было", "", Safe;
        "review.base.head", "Compare with: HEAD", "Сравнить с: HEAD", "", Safe;
        "review.base.index", "Compare with: Index", "Сравнить с: Индекс", "", Safe;
        "review.base.branch", "Compare with: Branch...", "Сравнить с: Ветка...", "", Safe;
        "review.base.revision", "Compare with: Revision...", "Сравнить с: Ревизия...", "", Safe;
        "review.base.history", "Compare with: History...", "Сравнить с: Запись истории...", "", Safe;
        "review.base.disk", "Compare with: Saved", "Сравнить с: Сохранённое", "", Safe;
        "review.accept", "Accept change", "Принять изменение", "", Safe;
        "review.unstage", "Unstage change", "Снять с индекса", "", Safe;
        "review.reject", "Reject", "Отклонить", "", Safe;
        "review.accept.next", "Accept & next", "Принять и далее", "", Safe;
        "review.accept.all", "Accept all changes", "Принять все изменения", "", Safe;
        "review.reject.all", "Reject all changes", "Отклонить все изменения", "", Safe;
        "review.next", "Next change", "Следующее изменение", "", Safe;
        "review.prev", "Previous change", "Предыдущее изменение", "", Safe;
        "review.move-changelist", "Move to changelist...", "В список изменений...", "", Safe;
        "tab.context", "Context tab", "Контекстная вкладка", "Alt+J", Safe;
        "file.info", "File information", "Сведения о файле", "", Safe;
        "file.stats", "Statistics", "Статистика", "", Safe;
        "open.appearance", "Appearance settings", "Оформление…", "", Safe;
        "width.focus", "Focus width", "Ширина для чтения", "", Safe;
        "layout.symmetric", "Symmetric layout", "Симметрично", "", Safe;
        "margins.menu", "Margins", "Поля", "", Safe;
        "margins.dialog", "Custom margins", "Поля…", "", Safe;
        "spacing.menu", "Block spacing", "Интервал между блоками", "", Safe;
        "toggle.compact", "Compact layout", "Компактный вид", "", Safe;
        "layout.save.default", "Save layout as default", "Сделать по умолчанию", "", Safe;
        "layout.reset.doc", "Reset document layout", "Сбросить для документа", "", Safe;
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
