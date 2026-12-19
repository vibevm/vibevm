#![deny(unsafe_code)]
use super::*;

pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_DIFF,"vibe.diff";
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
        "revert.hunk", "Revert hunk", "Откатить фрагмент", "u", Mutating;
        "revert.lines", "Revert selected lines", "Откатить выбранные строки", "Shift+U", Mutating;
        "revert.file", "Revert whole file", "Откатить весь файл", "F8", Mutating;
        "close", "Close diff", "Закрыть сравнение", "Esc", Safe;
    }
    rows! {b,SCOPE_COMMIT_DIFF,"vibe.commit.diff";
        "stage.toggle", "Toggle hunk or line selection", "Выбрать или снять фрагмент или строку", "Space", Mutating;
        "hunk.expand", "Toggle line selection controls", "Показать или скрыть выбор строк", "s", Safe;
        "range.toggle", "Toggle selection range", "Переключить выделение диапазона", "Shift+V", Safe;
        "range.up", "Extend selection up", "Расширить выделение вверх", "Shift+Up", Safe;
        "range.down", "Extend selection down", "Расширить выделение вниз", "Shift+Down", Safe;
        "zoom", "Toggle full-width diff", "Развернуть или свернуть сравнение", "f", Safe;
    }
}
