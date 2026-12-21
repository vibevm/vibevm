#![deny(unsafe_code)]
use super::*;
impl RibbonState {
    pub(super) fn apply_availability(&mut self) {
        for tab in &mut self.tabs {
            let key = tab.physical();
            for c in tab.groups.iter_mut().flat_map(|g| &mut g.commands) {
                let name = c.action.rsplit('/').next().unwrap_or_default();
                let reason = match (key, name) {
                    (_, _) if self.toggles.in_code_injection && markdown_format(name) => tr(
                        self.lang,
                        "Markdown formatting is disabled inside a code block",
                        "Внутри блока кода разметка Markdown не действует",
                    ),
                    (Some('L'), "width.focus" | "layout.symmetric" | "margins.menu")
                        if self.toggles.size_locked =>
                    {
                        tr(
                            self.lang,
                            "Sheet size is locked — Ctrl+L or Layout → Lock",
                            "Размеры листа закреплены — Ctrl+L или Макет → Замок",
                        )
                    }
                    _ => continue,
                };
                c.disabled_reason = Some(reason.into());
            }
        }
        if let Dropdown { item_idx, .. } | StyleGallery { idx: item_idx } = self.focus {
            let item_idx = if matches!(self.focus, StyleGallery { .. }) {
                self.gallery()
            } else {
                item_idx
            };
            if self
                .tab()
                .items()
                .nth(item_idx)
                .is_some_and(|c| c.disabled_reason.is_some())
            {
                self.focus = TabBody { item_idx };
            }
        }
    }
    pub fn status_hint(&self, lang: UiLang, macos_option_no: bool, ascii: bool) -> Option<String> {
        let tab = if matches!(self.focus, FileMenu { .. }) {
            &self.tabs[0]
        } else {
            self.tab()
        };
        let sep = super::super::glyphs::ChromeGlyphs::hint_separator(ascii);
        let mut path = format!("F9 {}", tab.keytip?.letter(lang));
        let children = self.children();
        let item = match self.focus {
            Inactive => return None,
            TabStrip => {
                return Some(format!(
                    "{} {} {}: {path} {} Enter: {} {} Esc: {}",
                    tab.label,
                    sep,
                    tr(lang, "path", "путь"),
                    sep,
                    tr(lang, "open", "открыть"),
                    sep,
                    tr(lang, "editor", "в текст")
                ));
            }
            FileMenu { idx } | TabBody { item_idx: idx } => tab.items().nth(idx)?,
            Dropdown {
                item_idx: COLLAPSE, ..
            } => {
                return Some(
                    tr(
                        lang,
                        "Ribbon mode: choose visible rows",
                        "Режим ленты: выбрать видимые строки",
                    )
                    .into(),
                );
            }
            Dropdown { item_idx, sub_idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(item_idx)?.keytip.letter(lang)
                ));
                children.get(sub_idx)?
            }
            StyleGallery { idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(self.gallery())?.keytip.letter(lang)
                ));
                children.get(idx)?
            }
        };
        if item.disabled_reason.is_some() {
            return item.disabled_reason.clone();
        }
        let entry = self.catalog.get(item.action)?;
        path.push_str(&format!(" {}", item.keytip.letter(lang)));
        let name = entry.addr.name();
        let title = match name {
            "toggle.line.numbers" => tr(lang, "Line numbers", "Номера строк"),
            "bold" => tr(lang, "Bold", "Жирный"),
            "link" => tr(lang, "Link", "Ссылка"),
            "insert.codeblock" => tr(lang, "Code block", "Блок кода"),
            "toggle.zen" => tr(lang, "Zen mode", "Дзен-режим"),
            "toggle.wrap" => tr(lang, "Word wrap", "Перенос по словам"),
            "toggle.minimap" => tr(lang, "Minimap", "Мини-карта"),
            _ => entry.label(lang),
        };
        let pressed = self.toggles.pressed(item);
        if name.starts_with("review.") || name.starts_with("blame.") {
            // Change navigation shares the editor list shortcuts. Resolve the
            // live bindings, but retain the Review button’s own keytip path.
            let binding = match name {
                "review.prev" => self.catalog.get("action://vibe.editor.shell/goto.prev"),
                "review.next" => self.catalog.get("action://vibe.editor.shell/goto.next"),
                _ => None,
            }
            .unwrap_or(entry);
            let hint = binding
                .hint(lang, &path, macos_option_no)
                .replace("PageUp", "PgUp")
                .replace("PageDown", "PgDn");
            let label = match name {
                "review.reject" => tr(lang, "Reject change", "Отклонить изменение"),
                "review.accept.next" => tr(
                    lang,
                    "Accept and go to next change",
                    "Принять и перейти к следующему изменению",
                ),
                _ => title,
            };
            let text = format!("{label} {sep} {hint}");
            return Some(if ascii {
                super::super::glyphs::ascii_chrome(&text)
            } else {
                text
            });
        }
        let label = if name.starts_with("toggle.") || name == "layout.symmetric" {
            format!("{title}: {}", toggle_state(lang, name, pressed))
        } else {
            let mut label = format!("{title}: {}", description(lang, name));
            if item.kind == super::super::contribution::RibbonItemKind::Toggle {
                label.push_str(&format!(" ({})", toggle_state(lang, name, pressed)));
            }
            label
        };
        let mut text = format!("{label} {sep} {}", entry.hint(lang, &path, macos_option_no));
        if entry.addr.name() == "toggle.lock" {
            let (label, action) = if self.toggles.size_locked {
                (
                    tr(lang, "Size lock: locked", "Замок размеров: закрыт"),
                    tr(lang, "unlock", "открыть"),
                )
            } else {
                (
                    tr(lang, "Size lock: unlocked", "Замок размеров: открыт"),
                    tr(lang, "lock", "закрыть"),
                )
            };
            text = format!(
                "{label} {sep} {} {sep} Enter: {action} {sep} Esc: {}",
                entry.hint(lang, &path, macos_option_no),
                tr(lang, "back", "назад")
            );
        }
        Some(if ascii {
            super::super::glyphs::ascii_chrome(&text)
        } else {
            text
        })
    }
}

fn markdown_format(name: &str) -> bool {
    matches!(
        name,
        "bold"
            | "italic"
            | "strike"
            | "underline"
            | "spoiler"
            | "code"
            | "clear.formatting"
            | "styles.gallery"
            | "quote"
            | "task.toggle"
            | "indent"
            | "outdent"
            | "image"
            | "link"
            | "link.edit"
            | "link.remove"
            | "insert.table"
            | "insert.codeblock"
            | "insert.hr"
            | "insert.html.comment"
            | "insert.linebreak"
    ) || name.starts_with("list.")
        || name.starts_with("table.")
}
fn toggle_state(lang: UiLang, name: &str, on: bool) -> &'static str {
    let (yes, no) = match name {
        "toggle.line.numbers" | "toggle.marks" => ("включены", "выключены"),
        "toggle.minimap" | "quote" => ("включена", "выключена"),
        "layout.symmetric" | "toggle.fit" => ("включено", "выключено"),
        _ => ("включён", "выключен"),
    };
    if on {
        tr(lang, "on", yes)
    } else {
        tr(lang, "off", no)
    }
}
fn description(lang: UiLang, name: &str) -> &'static str {
    let (en, ru) = match name {
        "bold" => ("wrap selection in **text**", "**текст** вокруг выделения"),
        "italic" => ("wrap selection in *text*", "*текст* вокруг выделения"),
        "strike" => ("cross out selected text", "зачеркнуть выделенный текст"),
        "underline" => ("underline selected text", "подчеркнуть выделение"),
        "spoiler" => ("hide selected text", "скрыть выделенный текст"),
        "code" => (
            "wrap text in backticks",
            "заключить текст в обратные кавычки",
        ),
        "clear.formatting" => ("remove Markdown formatting", "снять разметку Markdown"),
        "styles.gallery" => ("choose a paragraph style", "выбрать стиль абзаца"),
        "list.bullet" => ("mark lines with bullets", "добавить маркеры к строкам"),
        "list.numbered" => ("number the lines", "пронумеровать строки"),
        "list.task" => ("turn lines into tasks", "превратить строки в задачи"),
        "task.toggle" => ("change task completion", "изменить отметку выполнения"),
        "outdent" => ("decrease list depth", "уменьшить вложенность списка"),
        "indent" => ("increase list depth", "увеличить вложенность списка"),
        "quote" => ("mark lines as a quote", "оформить строки как цитату"),
        "insert.hr" => ("separate sections", "разделить части документа"),
        "paste" => ("insert clipboard contents", "вставить содержимое буфера"),
        "copy" => (
            "copy selection to clipboard",
            "скопировать выделение в буфер",
        ),
        "cut" => (
            "move selection to clipboard",
            "переместить выделение в буфер",
        ),
        "undo" => ("undo last change", "отменить последнюю правку"),
        "redo" => ("restore undone change", "вернуть отменённую правку"),
        "select.all" => ("select the entire document", "выделить весь документ"),
        "find" => ("search this document", "поиск по документу"),
        "replace" => ("find and replace text", "найти и заменить текст"),
        "goto" | "goto.open" | "goto.line" => ("jump to a line", "перейти к строке"),
        "insert.table" => ("new Markdown table", "новая таблица Markdown"),
        "image" => (
            "insert an image reference",
            "добавить ссылку на изображение",
        ),
        "link" | "link.edit" => ("insert or edit a link", "вставить или изменить ссылку"),
        "insert.codeblock" => ("insert a fenced code block", "ограждённый блок кода"),
        "insert.html.comment" => ("insert an HTML comment", "вставить комментарий HTML"),
        "insert.symbol" => ("choose a character", "выбрать символ для вставки"),
        "insert.date" => ("insert today’s date", "вставить текущую дату"),
        "insert.linebreak" => ("force a line break", "начать новую строку в абзаце"),
        "table.row.above" | "table.row.below" => ("add an empty row", "добавить пустую строку"),
        "table.col.left" | "table.col.right" => ("add an empty column", "добавить пустой столбец"),
        "table.delete" => (
            "remove a row, column or table",
            "удалить строку, столбец или таблицу",
        ),
        "table.delete.row" => ("remove the current row", "убрать текущую строку"),
        "table.delete.col" => ("remove the current column", "убрать текущий столбец"),
        "table.align.left" | "table.align.center" | "table.align.right" => {
            ("align the current column", "выровнять содержимое столбца")
        }
        "table.format" => ("pad cells with spaces", "дополнить ячейки пробелами"),
        "codeblock.unwrap" => ("remove code fences", "снять ограждение блока"),
        "codeblock.language" => ("set the block language", "задать язык блока"),
        "codeblock.copy" => ("copy code without fences", "скопировать код без ограждения"),
        "link.open" => ("follow the link", "перейти по ссылке"),
        "link.remove" => ("keep only link text", "оставить только текст ссылки"),
        "duplicate.line" => ("copy current line below", "добавить копию строки ниже"),
        "delete.line" => ("remove current line", "убрать текущую строку"),
        "move.line.up" | "move.line.down" => {
            ("swap adjacent lines", "поменять соседние строки местами")
        }
        "last.edit.location" => ("jump to last change", "перейти к последней правке"),
        "back" => (
            "return to previous location",
            "вернуться к предыдущей позиции",
        ),
        "forward" => ("advance in history", "перейти вперёд по истории"),
        "syntax.language" => ("choose syntax highlighting", "выбрать язык подсветки"),
        "mode.reading" => ("show rendered text", "показать готовый текст"),
        "mode.live" => ("preview while editing", "просмотр при редактировании"),
        "mode.source" => ("edit raw Markdown", "редактировать разметку Markdown"),
        "split" => ("show source and preview", "показать исходник и результат"),
        "style.normal" => ("remove heading level", "снять уровень заголовка"),
        "one" | "two" | "three" | "four" | "five" | "six" => {
            ("set heading level", "задать уровень заголовка")
        }
        "width.focus" => ("choose text width", "выбрать ширину текста"),
        "margins.menu" => ("choose sheet margins", "выбрать поля листа"),
        "margins.dialog" => ("set each margin", "задать каждое поле отдельно"),
        "spacing.menu" => ("adjust block gaps", "изменить расстояние между блоками"),
        "markup.more" => ("show more markup", "показать больше разметки"),
        "markup.less" => ("show less markup", "показать меньше разметки"),
        "save" => ("write changes to disk", "записать изменения на диск"),
        "file.info" => ("show file properties", "показать свойства файла"),
        "file.stats" => ("count words and characters", "подсчитать слова и символы"),
        "open.appearance" => ("edit display settings", "открыть настройки оформления"),
        "layout.save.default" => ("reuse this layout", "сохранить макет для новых документов"),
        "layout.reset.doc" => ("restore default layout", "вернуть макет по умолчанию"),
        "ribbon.mode" => ("choose visible rows", "выбрать видимые строки ленты"),
        "keytips.mode" => ("choose when to show keys", "настроить показ клавиш"),
        "ruler.menu" => ("choose ruler display", "настроить показ линейки"),
        _ => ("run editor command", "выполнить команду редактора"),
    };
    tr(lang, en, ru)
}
