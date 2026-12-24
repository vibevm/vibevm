#![deny(unsafe_code)]
use super::*;

/// Keep the full action description in hints and search results.
pub(in super::super) fn short_label(lang: UiLang, name: &str) -> Option<&'static str> {
    let (en, ru) = match name {
        "review.show.final" => ("Final", "Итог"),
        "review.show.review" => ("Review", "Правки"),
        "review.show.original" => ("Original", "Как было"),
        "review.base.head" => ("HEAD", "HEAD"),
        "review.base.index" => ("Index", "Индекс"),
        "review.base.branch" => ("Branch…", "Ветка…"),
        "review.base.revision" => ("Revision…", "Ревизия…"),
        "review.base.history" => ("History…", "История…"),
        "review.base.disk" => ("Disk", "Диск"),
        "review.prev" => ("Prev.", "Пред."),
        "review.next" => ("Next", "След."),
        "blame.toggle" => ("Blame", "Авторство"),
        "review.popup" => ("Hunk", "Пометка"),
        "review.accept" => ("Accept", "Принять"),
        "review.reject" => ("Reject", "Отклонить"),
        "review.accept.next" => ("Accept & next", "Принять и далее"),
        "review.unstage" => ("Unstage", "Снять"),
        "review.accept.all" => ("Accept all", "Принять всё"),
        "review.reject.all" => ("Reject all", "Отклонить всё"),
        "review.move-changelist" => ("To list…", "В список…"),
        "copy.with.context" => ("Copy with context", "Копировать с контекстом"),
        "paste.plain" => ("Paste as plain text", "Вставить без форматирования"),
        "gutter.copy.abs" => (
            "Copy absolute path and line",
            "Копировать полный путь со строкой",
        ),
        "gutter.copy.rel" => (
            "Copy relative path and line",
            "Копировать относительный путь со строкой",
        ),
        "gutter.copy.remote_url" => ("Copy link (Git)", "Копировать ссылку (Git)"),
        "preview.quote_selection" => ("Quote selection", "Цитировать выделение"),
        "paste" => ("Paste", "Вставить"),
        "cut" => ("Cut", "Вырезать"),
        "copy" => ("Copy", "Копировать"),
        "clear.formatting" => ("Clear", "Очистить"),
        "quote" => ("Quote", "Цитата"),
        "styles.gallery" => ("Styles", "Стили"),
        "replace" => ("Replace", "Заменить"),
        "find" => ("Find", "Найти"),
        "table.row.above" => ("Row above", "Строка выше"),
        "table.row.below" => ("Row below", "Строка ниже"),
        "table.col.left" => ("Col left", "Столбец слева"),
        "table.col.right" => ("Col right", "Столбец справа"),
        "table.delete" => ("Delete", "Удалить"),
        "syntax.language" => ("Lang", "Язык"),
        "insert.table" => ("Table", "Таблица"),
        "link" => ("Link", "Ссылка"),
        "insert.codeblock" => ("Code block", "Блок кода"),
        "insert.symbol" => ("Symbol", "Символ"),
        "insert.date" => ("Date", "Дата"),
        "insert.linebreak" => ("Line break", "Разрыв строки"),
        "toggle.zen" => ("Zen", "Дзен"),
        "spacing.menu" => ("Spacing", "Интервал"),
        "table.align.left" => ("Align left", "По левому краю"),
        "table.align.center" => ("Center", "По центру"),
        "table.align.right" => ("Align right", "По правому краю"),
        "table.format" => ("Align with spaces", "Выровнять пробелами"),
        "select.all" => ("Select all", "Выделить всё"),
        "duplicate.line" => ("Duplicate", "Дублировать"),
        "delete.line" => ("Delete", "Удалить"),
        "move.line.up" => ("Line up", "Строку вверх"),
        "move.line.down" => ("Line down", "Строку вниз"),
        "goto.line" => ("Go to line", "Перейти к строке"),
        "last.edit.location" => ("Last edit", "Последняя правка"),
        "back" => ("Back", "Назад"),
        "forward" => ("Forward", "Вперёд"),
        "image" => ("Image", "Изображение"),
        "insert.html.comment" => ("HTML comment", "HTML-комментарий"),
        "keytips.mode" => ("Key tips", "Подсказки клавиш"),
        "layout.save.default" => ("Set as default", "Сделать по умолчанию"),
        "layout.reset.doc" => ("Reset for document", "Сбросить для документа"),
        "layout.symmetric" => ("Symmetric", "Симметрично"),
        "margins.dialog" => ("Margins…", "Поля…"),
        "toggle.lock" => ("Lock", "Замок"),
        "toggle.compact" => ("Compact view", "Компактный вид"),
        "mode.reading" => ("Reading", "Чтение"),
        "mode.live" => ("Live", "Живой"),
        "mode.source" => ("Source", "Исходник"),
        "split" => ("Side by side", "Рядом"),
        "toggle.wrap" => ("Word wrap", "Перенос по словам"),
        "toggle.marks" => ("Marks", "Знаки"),
        "ribbon.mode" => ("Ribbon", "Лента"),
        "insert.hr" => ("Rule", "Линия"),
        "width.focus" => ("Width", "Ширина"),
        "margins.menu" => ("Margins", "Поля"),
        "markup.more" => ("Markup", "Разметка"),
        "goto.open" => ("Go to…", "Перейти…"),
        "codeblock.language" => ("Language", "Язык"),
        "codeblock.copy" => ("Copy block", "Копировать блок"),
        _ => return None,
    };
    Some(tr(lang, en, ru))
}

pub(in super::super) fn style_name(lang: UiLang, i: usize) -> String {
    if i == 0 {
        tr(lang, "Normal", "Обычный").into()
    } else {
        format!("{} {i}", tr(lang, "Heading", "Заголовок"))
    }
}
pub(in super::super) fn caption(
    v: &super::super::ribbon_render::RibbonView<'_>,
    s: &super::super::ribbon::RibbonState,
    c: &Command,
) -> String {
    let g = v.glyphs;
    let t = |en, ru| tr(v.lang, en, ru);
    let name = c.action.rsplit('/').next().unwrap_or_default();
    let label = short_label(v.lang, name)
        .or_else(|| s.catalog.get(c.action).map(|entry| entry.label(v.lang)))
        .unwrap_or_default();
    let view = s.tab().physical() == Some('W');
    let text = match name {
        "bold" => t("B", "Ж"),
        "italic" => t("I", "К"),
        "strike" => t("S", "З"),
        "underline" => t("U", "Ч"),
        "spoiler" => {
            if g.ascii() {
                "||"
            } else {
                "‖"
            }
        }
        "code" => {
            if g.ascii() {
                "`"
            } else {
                "‹›"
            }
        }
        "list.bullet" => return format!("{}{}", g.ribbon_icon("•", "-"), g.list),
        "list.numbered" => return format!("{}{}", g.ribbon_icon("№", "1."), g.list),
        "list.task" => {
            if g.ascii() {
                "[]"
            } else {
                g.unchecked
            }
        }
        "task.toggle" => {
            if g.ascii() {
                "[x]"
            } else {
                g.checked
            }
        }
        "insert.hr" => {
            let hr = g.ribbon_icon("──", "--");
            return format!("{hr} {label}");
        }
        "indent" => g.indent,
        "outdent" => g.outdent,
        "undo" if !g.undo.is_empty() => g.undo,
        "redo" if !g.redo.is_empty() => g.redo,
        "toggle.marks" if view => return format!("{} {label} {}", g.paragraph, g.list),
        "toggle.marks" => g.paragraph,
        "toggle.wrap" if !g.ascii() => return format!("↪ {label}"),
        "find" if !g.find.is_empty() => return format!("{} {label}", g.find),
        "goto" if c.keytip.physical == 'G' => g.list,
        "toggle.lock" => {
            return format!(
                "{} {label}",
                if s.toggles.size_locked {
                    g.locked
                } else {
                    g.unlocked
                }
            );
        }
        "width.focus" => {
            let width = if s.toggles.text_width == 0 {
                78
            } else {
                s.toggles.text_width
            };
            let clamp = s
                .toggles
                .clamped_width
                .map_or_else(String::new, |w| format!(" ({w})"));
            return format!("{label} {} {} {width}{clamp} {}", g.list, g.left, g.right);
        }
        "syntax.language" => {
            let language = if s.toggles.active_lang.is_empty() {
                t("Plain", "Текст")
            } else {
                &s.toggles.active_lang
            };
            return format!("{language} {}", g.list);
        }
        _ if matches!(c.kind, Gallery | Menu) => return format!("{label} {}", g.list),
        _ => label,
    };
    if g.ascii() {
        super::super::glyphs::ascii_chrome(text)
    } else {
        text.into()
    }
}
