#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    keymap_bridge,
    ui::editor::{
        command::EditorCommand,
        keymap::{KeyStroke, Keymap as EditorMap},
    },
};
use ratatui_crossterm::crossterm::event::{Event, KeyEvent};
use vibe_actions::{Key, KeyCode, KeyModifiers};

pub(super) fn key(stroke: KeyStroke) -> Key {
    let mut k =
        keymap_bridge::event_to_key(&Event::Key(KeyEvent::new(stroke.code, stroke.modifiers)))
            .expect("supported editor key");
    if let KeyCode::Char(ch) = k.code
        && k.mods.contains(KeyModifiers::SHIFT)
    {
        k.code = KeyCode::Char(ch.to_ascii_uppercase());
    }
    k
}
pub(super) fn command(cmd: EditorCommand) -> Option<(&'static str, &'static str, &'static str)> {
    use EditorCommand::*;
    Some(match cmd {
        Save => ("save", "Save", "Сохранить"),
        Undo => ("undo", "Undo", "Отменить"),
        Redo => ("redo", "Redo", "Вернуть"),
        Copy => ("copy", "Copy", "Копировать"),
        Cut => ("cut", "Cut", "Вырезать"),
        Paste => ("paste", "Paste", "Вставить"),
        SelectAll => ("select.all", "Select all", "Выделить всё"),
        Find => ("find", "Find", "Найти"),
        Replace => ("replace", "Replace", "Заменить"),
        GotoLine => ("goto.line", "Go to line", "Перейти к строке"),
        LastEditLocation => (
            "last.edit.location",
            "Last edit location",
            "Последняя правка",
        ),
        DuplicateLine => ("duplicate.line", "Duplicate line", "Дублировать строку"),
        DeleteLine => ("delete.line", "Delete line", "Удалить строку"),
        MoveLineUp => ("move.line.up", "Move line up", "Переместить строку вверх"),
        MoveLineDown => (
            "move.line.down",
            "Move line down",
            "Переместить строку вниз",
        ),
        ToggleSpecialChars => ("toggle.marks", "Toggle marks", "Непечатаемые знаки"),
        ToggleWrap => (
            "toggle.wrap",
            "Toggle word wrap",
            "Переключить перенос строк",
        ),
        ToggleMinimap => ("toggle.minimap", "Toggle minimap", "Мини-карта"),
        MoveLeft => ("move.left", "Move left", "Влево"),
        MoveRight => ("move.right", "Move right", "Вправо"),
        MoveUp => ("move.up", "Move up", "Вверх"),
        MoveDown => ("move.down", "Move down", "Вниз"),
        MoveWordLeft => ("move.word.left", "Previous word", "Предыдущее слово"),
        MoveWordRight => ("move.word.right", "Next word", "Следующее слово"),
        MoveLineStart => ("move.line.start", "Line start", "Начало строки"),
        MoveLineEnd => ("move.line.end", "Line end", "Конец строки"),
        MoveDocStart => ("move.doc.start", "Document start", "Начало документа"),
        MoveDocEnd => ("move.doc.end", "Document end", "Конец документа"),
        PageUp => ("page.up", "Page up", "Страница вверх"),
        PageDown => ("page.down", "Page down", "Страница вниз"),
        SelectLeft => ("select.left", "Select left", "Выделить влево"),
        SelectRight => ("select.right", "Select right", "Выделить вправо"),
        SelectUp => ("select.up", "Select up", "Выделить вверх"),
        SelectDown => ("select.down", "Select down", "Выделить вниз"),
        SelectLineStart => (
            "select.line.start",
            "Select to line start",
            "Выделить до начала строки",
        ),
        SelectLineEnd => (
            "select.line.end",
            "Select to line end",
            "Выделить до конца строки",
        ),
        InsertNewline => (
            "insert.newline",
            "Insert newline",
            "Вставить перенос строки",
        ),
        InsertTab => ("insert.tab", "Insert tab", "Вставить табуляцию"),
        Backspace => (
            "backspace",
            "Erase previous character",
            "Удалить предыдущий символ",
        ),
        Delete => ("delete", "Delete character", "Удалить символ"),
        Close => ("close", "Close editor", "Закрыть редактор"),
        InsertChar(_) | CycleRevealPolicy => return None,
    })
}
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    let start = b.order.len();
    for (stroke, cmd) in EditorMap::default_editor().bindings() {
        if matches!(
            cmd,
            EditorCommand::ToggleWrap | EditorCommand::ToggleSpecialChars
        ) {
            continue;
        }
        let (id, en, ru) = command(cmd).expect("named editor command");
        let addr = ActionAddr::new("vibe.editor", id).unwrap();
        if !b.registry.check_ref(&addr) {
            let cap = match cmd {
                EditorCommand::Save
                | EditorCommand::Cut
                | EditorCommand::Paste
                | EditorCommand::Replace => Capability::Mutating,
                _ => Capability::Safe,
            };
            b.add(&SCOPE_SOURCE_EDITOR, "vibe.editor", id, en, ru, "", cap);
        }
        b.keymap.bind(
            [key(stroke)],
            addr,
            Default::default(),
            BUILTIN_DEFAULT_WEIGHT,
        );
    }
    for k in ["F10", "Ctrl+W"] {
        b.keymap.bind(
            [Key::parse(k).unwrap()],
            ActionAddr::new("vibe.editor", "close").unwrap(),
            Default::default(),
            BUILTIN_DEFAULT_WEIGHT,
        );
    }
    rows! {b,SCOPE_SOURCE_EDITOR,"vibe.editor";
        "copy.with.context","Copy with context","Копировать с контекстом","",Safe;
        "paste.plain","Paste as plain text","Вставить без форматирования","",Safe;
        "gutter.copy.abs","Copy absolute path and line","Копировать полный путь со строкой","",Safe;
        "gutter.copy.rel","Copy relative path and line","Копировать относительный путь со строкой","",Safe;
        "gutter.copy.remote_url","Copy link (Git)","Копировать ссылку (Git)","",Safe;
        "toggle.zen","Toggle Editor Zen","Переключить дзен-режим редактора","F12",Safe;
        "tab.code", "Code tab", "Вкладка «Код»", "Alt+K", Safe;
        "toggle.line.numbers", "Line numbers", "Номера строк", "", Safe;
        "syntax.language", "Syntax language", "Язык подсветки синтаксиса", "", Safe;
    "back","Navigate back","Назад","Alt+Left",Safe;
    "forward","Navigate forward","Вперёд","Alt+Right",Safe;
    }
    b.order[start..].sort_by_key(|a| match a.name() {
        "move.up" | "move.down" | "move.left" | "move.right" => 0,
        "move.word.left" | "move.word.right" | "move.line.start" | "move.line.end"
        | "move.doc.start" | "move.doc.end" | "page.up" | "page.down" => 1,
        "back" | "forward" | "find" | "goto.line" | "last.edit.location" => 2,
        "close" => 4,
        _ => 3,
    });
}
