#![deny(unsafe_code)]
use super::*;

pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_FILES_COMPARE,"vibe.files.compare";
        "up", "Move up", "Вверх", "Up,k", Safe;
        "down", "Move down", "Вниз", "Down,j", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "first", "First row", "Первая строка", "Home", Safe;
        "last", "Last row", "Последняя строка", "End", Safe;
        "open.diff", "Compare selected file", "Сравнить выбранный файл", "Enter,F3", Safe;
        "filter.all", "Show all files", "Показать все файлы", "a", Safe;
        "filter.left", "Left only", "Только слева", "l", Safe;
        "filter.right", "Right only", "Только справа", "r", Safe;
        "filter.diff", "Changed only", "Только изменённые", "d", Safe;
        "filter.equal", "Identical only", "Только одинаковые", "e", Safe;
        "filter.text", "Filter by path", "Фильтр по пути", "/", Safe;
        "copy.right", "Copy left to right", "Копировать слева направо", "F5,>", Mutating;
        "copy.left", "Copy right to left", "Копировать справа налево", "Shift+F5,<", Mutating;
        "sync", "Sync marked files", "Синхронизировать отмеченные", "s", Mutating;
        "mark", "Mark file", "Отметить файл", "Space,Insert", Safe;
        "method.cycle", "Cycle compare method", "Сменить метод сравнения", "m", Safe;
        "close", "Close comparison", "Закрыть сравнение", "Esc", Safe;
    }
    rows! {b,SCOPE_DIFF,"vibe.diff";
        "blame.toggle", "Toggle line blame", "Авторство строк", "b", Safe;
        "up", "Move up", "Вверх", "Up,k", Safe;
        "down", "Move down", "Вниз", "Down,j", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "first", "First row", "Первая строка", "Home", Safe;
        "last", "Last row", "Последняя строка", "End", Safe;
        "pan.left", "Scroll left", "Прокрутить влево", "Left,h", Safe;
        "pan.right", "Scroll right", "Прокрутить вправо", "Right,l", Safe;
        "mode.toggle", "Toggle side-by-side", "Переключить вид рядом", "v", Safe;
        "word-diff.toggle", "Highlight changed words", "Подсветить изменённые слова", "w", Safe;
        "whitespace.cycle", "Cycle whitespace mode", "Сменить режим пробелов", "Shift+W", Safe;
        "fold.toggle", "Toggle context fold", "Свернуть или раскрыть контекст", "z,Enter", Safe;
        "fold.all", "Toggle all folds", "Свернуть или раскрыть всё", "Shift+Z", Safe;
        "context.more", "More context", "Больше контекста", "+", Safe;
        "context.less", "Less context", "Меньше контекста", "-", Safe;
        "hunk.next", "Next hunk", "Следующий фрагмент", "],F7", Safe;
        "hunk.prev", "Previous hunk", "Предыдущий фрагмент", "[,Shift+F7", Safe;
        "file.next", "Next changed file", "Следующий изменённый файл", "Alt+Down,Shift+J", Safe;
        "file.prev", "Previous changed file", "Предыдущий изменённый файл", "Alt+Up,Shift+K", Safe;
        "edit", "Edit at current line", "Открыть на текущей строке", "e", Safe;
        "external", "Open in external diff tool", "Открыть во внешнем сравнении", "Alt+D", Safe;
        "revert.hunk", "Revert hunk", "Откатить фрагмент", "u", Mutating;
        "revert.lines", "Revert selected lines", "Откатить выбранные строки", "Shift+U", Mutating;
        "revert.file", "Revert whole file", "Откатить весь файл", "F8", Mutating;
        "close", "Close diff", "Закрыть сравнение", "Esc", Safe;
    }
    rows! {b,SCOPE_COMMIT_DIFF_STAGING,"vibe.commit.diff";
        "stage", "Stage / unstage hunk", "Кусок в индекс / из индекса", "Space", Mutating;
    }
    rows! {b,SCOPE_COMMIT_DIFF,"vibe.commit.diff";
        "mark", "Mark hunk", "Отметить кусок", "Space", Mutating;
        "hunk.expand", "Toggle line selection controls", "Показать или скрыть выбор строк", "s", Safe;
        "range.toggle", "Toggle selection range", "Переключить выделение диапазона", "Shift+V", Safe;
        "range.up", "Extend selection up", "Расширить выделение вверх", "Shift+Up", Safe;
        "range.down", "Extend selection down", "Расширить выделение вниз", "Shift+Down", Safe;
        "zoom", "Toggle full-width diff", "Развернуть или свернуть сравнение", "f", Safe;
    }
}
