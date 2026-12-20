#![deny(unsafe_code)]
use super::contribution::{
    CaretContext, ContextTabKind, EditorShellContribution, KeyTip, RibbonCommandSpec as Command,
    RibbonGroupSpec as Group, RibbonItemKind::*, RibbonTabSpec as Tab,
};
use crate::commands::tg_i18n::UiLang;

pub(super) fn tr<'a>(lang: UiLang, en: &'a str, ru: &'a str) -> &'a str {
    if matches!(lang, UiLang::Ru) { ru } else { en }
}
impl KeyTip {
    pub fn letter(self, lang: UiLang) -> char {
        if matches!(lang, UiLang::Ru) {
            self.ru
        } else {
            self.physical
        }
    }
}
fn tip(physical: char) -> KeyTip {
    let ru = "QWERTYUIOPASDFGHJKLZXCVBNM"
        .chars()
        .zip("ЙЦУКЕНГШЩЗФЫВАПРОЛДЯЧСМИТЬ".chars())
        .find(|(k, _)| *k == physical)
        .map_or(physical, |(_, c)| c);
    KeyTip { physical, ru }
}
fn command(key: char, action: &'static str) -> Command {
    let kind = match action.rsplit('/').next().unwrap_or_default() {
        "styles.gallery" => Gallery,
        "find" if action.contains("markdown") => SplitButton,
        "width.focus" | "markup.more" | "ruler.menu" | "margins.menu" | "spacing.menu"
        | "ribbon.mode" | "keytips.mode" | "insert.table" | "insert.symbol" | "table.delete"
        | "codeblock.language" => Menu,
        "bold" | "italic" | "underline" | "strike" | "spoiler" | "code" | "layout.symmetric"
        | "quote" | "split" => Toggle,
        id if ["list.", "toggle.", "mode."]
            .iter()
            .any(|p| id.starts_with(p)) =>
        {
            Toggle
        }
        _ => Button,
    };
    Command {
        action,
        keytip: tip(key),
        kind,
        pressed: false,
        disabled_reason: None,
    }
}
macro_rules! commands {
    ($owner:literal; $($key:literal:$id:literal),+)=>{vec![$(command($key,concat!("action://vibe.",$owner,"/",$id))),+]};
}
fn group(label: &str, commands: Vec<Command>) -> Group {
    Group {
        label: label.into(),
        commands,
    }
}
fn tab(key: char, label: &str, groups: Vec<Group>) -> Tab {
    Tab {
        keytip: Some(tip(key)),
        label: label.into(),
        groups,
    }
}

pub(crate) fn markdown_ribbon_tabs(lang: UiLang, telegram: bool, can_indent: bool) -> Vec<Tab> {
    let t = |en, ru| tr(lang, en, ru);
    let mut font = commands!("markdown.editor"; '1':"bold",'2':"italic",'4':"strike",'K':"code",'E':"clear.formatting",'3':"underline",'5':"spoiler");
    font.retain(|c| telegram || !matches!(c.keytip.physical, '3' | '5'));
    let mut paragraph = commands!("markdown.editor"; 'U':"list.bullet",'N':"list.numbered",'T':"list.task",'M':"task.toggle",'A':"outdent",'I':"indent",'Q':"quote",'H':"insert.hr");
    if !can_indent {
        for c in paragraph
            .iter_mut()
            .filter(|c| matches!(c.keytip.physical, 'A' | 'I'))
        {
            c.disabled_reason=Some(t("Markdown paragraphs have no indent: four spaces would turn the paragraph into a code block", "У абзаца Markdown нет отступа: четыре пробела сделают его блоком кода").into());
        }
    }
    paragraph.extend(commands!("editor.shell";'8':"toggle.marks"));
    vec![
        tab(
            'H',
            t("Home", "Главная"),
            vec![
                group(
                    t("Clipboard", "Буфер обмена"),
                    commands!("markdown.editor";'V':"paste",'X':"cut",'C':"copy",'Z':"undo",'Y':"redo"),
                ),
                group(t("Font", "Начертание"), font),
                group(t("Paragraph", "Абзац"), paragraph),
                group(
                    t("Styles", "Стили"),
                    commands!("markdown.editor";'L':"styles.gallery"),
                ),
                group(
                    t("Editing", "Правка"),
                    commands!("markdown.editor";'F':"find",'R':"replace",'G':"goto"),
                ),
            ],
        ),
        tab(
            'N',
            t("Insert", "Вставка"),
            vec![
                group(
                    t("Objects", "Объекты"),
                    commands!("markdown.editor";'T':"insert.table",'G':"image",'K':"link"),
                ),
                group(
                    t("Blocks", "Блоки"),
                    commands!("markdown.editor";'C':"insert.codeblock",'Q':"quote",'H':"insert.hr",'M':"insert.html.comment"),
                ),
                group(
                    t("Text", "Текст"),
                    commands!("markdown.editor";'S':"insert.symbol",'D':"insert.date",'B':"insert.linebreak"),
                ),
            ],
        ),
    ]
}
pub(crate) fn markdown_context_tab(lang: UiLang, kind: ContextTabKind) -> Option<Tab> {
    let t = |en, ru| tr(lang, en, ru);
    let (label, items) = match kind {
        ContextTabKind::Table => {
            return Some(tab(
                'J',
                t("Table", "Таблица"),
                vec![
                    group(
                        t("Rows & Columns", "Строки и столбцы"),
                        commands!("markdown.editor";'A':"table.row.above",'B':"table.row.below",'L':"table.col.left",'R':"table.col.right",'D':"table.delete"),
                    ),
                    group(
                        t("Alignment", "Выравнивание"),
                        commands!("markdown.editor";'1':"table.align.left",'2':"table.align.center",'3':"table.align.right"),
                    ),
                    group(
                        t("Data", "Данные"),
                        commands!("markdown.editor";'F':"table.format"),
                    ),
                ],
            ));
        }
        ContextTabKind::CodeBlock => (
            t("Code block", "Блок кода"),
            commands!("markdown.editor";'U':"codeblock.unwrap"),
        ),
        ContextTabKind::Link => (
            t("Link", "Ссылка"),
            commands!("markdown.editor";'E':"link.edit",'O':"link.open",'U':"link.remove"),
        ),
        ContextTabKind::Other(_) => return None,
    };
    Some(tab('J', label, vec![group(label, items)]))
}
pub(crate) fn source_ribbon_tabs(lang: UiLang) -> Vec<Tab> {
    let t = |en, ru| tr(lang, en, ru);
    vec![tab(
        'K',
        t("Code", "Код"),
        vec![
            group(
                t("Clipboard", "Буфер обмена"),
                commands!("editor";'V':"paste",'X':"cut",'C':"copy",'Z':"undo",'Y':"redo",'A':"select.all"),
            ),
            group(
                t("Lines", "Строки"),
                commands!("editor";'D':"duplicate.line",'K':"delete.line",'U':"move.line.up",'J':"move.line.down"),
            ),
            group(
                t("Find", "Поиск"),
                commands!("editor";'F':"find",'R':"replace",'G':"goto.line"),
            ),
            group(
                t("Navigate", "Переход"),
                commands!("editor";'E':"last.edit.location",'B':"back",'N':"forward"),
            ),
            group(
                t("Language", "Язык"),
                commands!("editor";'L':"syntax.language"),
            ),
        ],
    )]
}
pub(crate) fn markdown_view_groups(lang: UiLang) -> Vec<Group> {
    vec![group(
        tr(lang, "Mode", "Режим"),
        commands!("markdown.editor";'R':"mode.reading",'L':"mode.live",'S':"mode.source",'P':"split"),
    )]
}
pub(crate) fn source_view_groups(lang: UiLang) -> Vec<Group> {
    vec![group(
        tr(lang, "Code", "Код"),
        commands!("editor";'N':"toggle.line.numbers",'V':"toggle.minimap"),
    )]
}
pub(super) fn submenu(action: &str) -> Vec<Command> {
    match action {
        "action://vibe.markdown.editor/styles.gallery" => {
            commands!("markdown.editor";'0':"style.normal",'1':"one",'2':"two",'3':"three",'4':"four",'5':"five",'6':"six")
        }
        "action://vibe.markdown.editor/goto" => {
            commands!("markdown.editor";'G':"goto",'A':"select.all")
        }
        "action://vibe.markdown.editor/table.delete" => {
            commands!("markdown.editor";'R':"table.delete.row",'C':"table.delete.col",'T':"table.delete")
        }
        "action://vibe.editor.shell/width.focus" => {
            commands!("editor.shell";'1':"width.focus",'2':"width.focus",'3':"width.focus",'4':"width.focus")
        }
        "action://vibe.editor.shell/margins.menu" => {
            commands!("editor.shell";'1':"margins.menu",'2':"margins.menu",'3':"margins.menu",'4':"margins.dialog")
        }
        "action://vibe.editor.shell/markup.more" => {
            commands!("editor.shell";'+':"markup.more",'-':"markup.less")
        }
        _ => vec![],
    }
}
pub(crate) fn ribbon_tabs(
    lang: UiLang,
    editor: &dyn EditorShellContribution,
    caret: CaretContext,
) -> Vec<Tab> {
    let t = |en, ru| tr(lang, en, ru);
    let (mut file, mut window) = if editor.prose() {
        (
            commands!("markdown.editor";'S':"save"),
            commands!("markdown.editor";'F':"toggle.zen"),
        )
    } else {
        (
            commands!("editor";'S':"save"),
            commands!("editor";'F':"toggle.zen"),
        )
    };
    file.extend(commands!("editor.shell";'I':"file.info",'W':"file.stats",'A':"open.appearance"));
    let mut groups = vec![group(t("File", "Файл"), file)];
    groups.extend(editor.file_groups());
    let mut tabs = vec![tab('F', t("File", "Файл"), groups)];
    tabs.extend(editor.tabs());
    tabs.push(tab(
        'L',
        t("Layout", "Макет"),
        vec![
            group(
                t("Sheet", "Лист"),
                commands!("editor.shell";'W':"width.focus",'S':"layout.symmetric"),
            ),
            group(
                t("Margins", "Поля"),
                commands!("editor.shell";'M':"margins.menu"),
            ),
            group(
                t("Spacing", "Интервал"),
                commands!("editor.shell";'P':"spacing.menu",'K':"toggle.compact"),
            ),
            group(
                t("Size", "Размеры"),
                commands!("editor.shell";'L':"toggle.lock"),
            ),
            group(
                t("Document", "Документ"),
                commands!("editor.shell";'D':"layout.save.default",'R':"layout.reset.doc"),
            ),
        ],
    ));
    window.extend(commands!("editor.shell";'B':"ribbon.mode",'K':"keytips.mode"));
    let mut navigate = commands!("editor.shell";'T':"goto.open");
    navigate.extend(if editor.prose() {
        commands!("markdown.editor";'A':"back",'D':"forward")
    } else {
        commands!("editor";'A':"back",'D':"forward")
    });
    let mut view = editor.view_groups();
    view.extend([
        group(
            t("Show", "Показать"),
            commands!("editor.shell";'G':"ruler.menu",'8':"toggle.marks",'Z':"toggle.wrap",'M':"markup.more"),
        ),
        group(t("Navigate","Переход"),navigate),
        group(t("Window", "Окно"), window),
        group(
            t("Width", "Ширина"),
            commands!("editor.shell";'U':"toggle.fit"),
        ),
    ]);
    tabs.push(tab('W', t("View", "Вид"), view));
    let review = editor.review_groups();
    if !review.is_empty() || editor.annotations().is_some() {
        tabs.push(tab('R', t("Review", "Рецензирование"), review));
    }
    if let Some((kind, context)) = editor.context_tab(caret) {
        let mut context = if kind == ContextTabKind::CodeBlock {
            let label = t("Code block", "Блок кода");
            let mut groups = vec![group(
                label,
                commands!("markdown.editor";'L':"codeblock.language",'C':"codeblock.copy"),
            )];
            let segments = editor.status_segments();
            let lang = segments
                .iter()
                .find(|s| s.id == super::contribution::status_id::LANGUAGE)
                .and_then(|s| s.compact.as_deref())
                .unwrap_or_default();
            groups.extend(editor.code_block_groups(lang));
            tab('J', label, groups)
        } else {
            markdown_context_tab(lang, kind).unwrap_or(context)
        };
        context.keytip = Some(tip('J'));
        tabs.push(context);
    }
    tabs
}
impl Tab {
    pub fn items(&self) -> impl Iterator<Item = &Command> {
        self.groups.iter().flat_map(|g| &g.commands)
    }
    pub fn physical(&self) -> Option<char> {
        self.keytip.map(|k| k.physical)
    }
}

/// Keep the full action description in hints and search results.
pub(super) fn short_label(lang: UiLang, name: &str) -> Option<&'static str> {
    let (en, ru) = match name {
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

pub(super) fn style_name(lang: UiLang, i: usize) -> String {
    if i == 0 {
        tr(lang, "Normal", "Обычный").into()
    } else {
        format!("{} {i}", tr(lang, "Heading", "Заголовок"))
    }
}
pub(super) fn caption(
    v: &super::ribbon_render::RibbonView<'_>,
    s: &super::ribbon::RibbonState,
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
            if g.mono {
                "||"
            } else {
                "‖"
            }
        }
        "code" => {
            if g.mono {
                "`"
            } else {
                "‹›"
            }
        }
        "list.bullet" => return format!("{}{}", g.ribbon_icon("•", "-"), g.list),
        "list.numbered" => return format!("{}{}", g.ribbon_icon("№", "1."), g.list),
        "list.task" => {
            if g.mono {
                "[]"
            } else {
                g.unchecked
            }
        }
        "task.toggle" => {
            if g.mono {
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
        "toggle.wrap" if !g.mono => return format!("↪ {label}"),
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
    if g.mono {
        super::glyphs::ascii_chrome(text)
    } else {
        text.into()
    }
}

impl super::glyphs::ChromeGlyphs {
    pub(super) fn hint_separator(mono: bool) -> &'static str {
        if mono { "|" } else { "·" }
    }
    pub(super) fn ribbon_icon(self, full: &'static str, ascii: &'static str) -> &'static str {
        if self.mono || self.list == "v" {
            ascii
        } else {
            full
        }
    }
}
