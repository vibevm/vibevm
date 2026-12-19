#![deny(unsafe_code)]
use super::super::quick_actions::undo_hint;
use super::*;
use Overlay::*;
use system::{
    form::FormField,
    modal::{ModalBlock::*, ModalKind::*, *},
};
fn field<'a>(label: &'a str, value: &'a str, placeholder: &'a str, focused: bool) -> FormField<'a> {
    FormField {
        label,
        value,
        placeholder,
        focused,
        caption: None,
        enabled: true,
    }
}
fn button(label: &str) -> ModalButton<'_> {
    ModalButton {
        label,
        enabled: true,
        destructive: false,
    }
}
impl Overlay {
    pub(super) fn draw(
        &self,
        area: Rect,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        state: &LogScreenState,
    ) {
        let live = state.live_bar(self.bar(l));
        let close = l.tr("Close", "Закрыть");
        let mut spec = ModalSpec {
            kind: Confirm,
            title: "",
            blocks: vec![],
            buttons: vec![button(l.tr("Cancel", "Отмена"))],
            focused_button: 0,
            max_width: 88,
            max_height: area.height,
            hint_entries: render::hint_entries(&live),
        };
        for hint in &mut spec.hint_entries {
            if hint.key == "PgUp/PgDn" {
                hint.priority = 250;
            }
        }
        let (question, note, at, check, msg, items, rows, title, action, plan, notes, help, remote);
        let mut scroll = 0;
        let mut enabled = true;
        let mut yes = false;
        match self {
            UndoConfirm(_, summary, y) => {
                spec.buttons[0] = button(l.tr("Keep", "Оставить"));
                // Git journal summaries are `committed <oid> on <branch>`.
                // Do not describe a tag or other journal entry as a commit.
                if let Some(commit) = summary.strip_prefix("committed ") {
                    spec.title = l.tr("Undo commit", "Отменить коммит");
                    if let Some((_, branch)) = commit.split_once(" on ") {
                        question = format!(
                            "{} {branch}?",
                            l.tr("Undo the last commit on", "Отменить последний коммит в")
                        );
                        spec.blocks.push(Heading(&question));
                    }
                } else {
                    spec.title = l.tr("Undo operation", "Отменить операцию");
                }
                spec.blocks.push(Paragraph(summary));
                action = spec.title;
                yes = *y;
            }
            DeleteTag(name, oid, y) => {
                spec.kind = Danger;
                spec.title = l.tr("Delete tag", "Удалить тег");
                question = format!("{} {name} ({})?", spec.title, short(oid));
                note = undo_hint(l).replace("Ctrl+Z", &state.shortcut("undo", "Ctrl+Z"));
                spec.blocks = vec![Heading(&question), Note(&note)];
                action = spec.title;
                yes = *y;
            }
            HistoryDanger(m) => {
                let (mut lines, _, caption) = m.rows(l, usize::MAX);
                title = caption;
                spec.title = &title;
                let button_text = lines.pop().unwrap_or_default();
                rows = lines
                    .into_iter()
                    .map(|s| s.replace("Ctrl+Z", &state.shortcut("undo", "Ctrl+Z")))
                    .collect::<Vec<_>>();
                if m.blocked() {
                    spec.kind = Message;
                    spec.blocks = rows.iter().map(|s| Paragraph(s)).collect();
                    action = close;
                } else {
                    spec.kind = Danger;
                    enabled = m.enabled();
                    yes = m.yes;
                    let (label, reason) = button_text.split_once(" ]").unwrap_or((&title, ""));
                    question = label.trim_start_matches("[ ").to_owned();
                    action = &question;
                    let reset = matches!(m.op, history_ops::Rewrite::Reset(_));
                    let warnings = m
                        .safety
                        .as_ref()
                        .map(|s| history_ops::warnings(s, l))
                        .unwrap_or_default();
                    for (i, row) in rows.iter().enumerate() {
                        if reset && i == 2 {
                            use vibe_wt::git_client::ResetMode::*;
                            spec.blocks.push(RadioRow {
                                options: vec![
                                    ("Soft", m.mode == Soft),
                                    ("Mixed", m.mode == Mixed),
                                    ("Hard", m.mode == Hard),
                                ],
                                caption: rows.get(3).map(String::as_str),
                            });
                            continue;
                        }
                        if reset && i == 3 {
                            continue;
                        }
                        spec.blocks.push(if i == 0 {
                            Heading(row)
                        } else if warnings.contains(row) {
                            Warning(row)
                        } else if row.contains(&state.shortcut("undo", "Ctrl+Z")) {
                            Note(row)
                        } else {
                            Paragraph(row)
                        });
                    }
                    note = reason.trim_start_matches(" — ").to_owned();
                    if !note.is_empty() {
                        spec.blocks.push(Note(&note));
                    }
                }
            }
            PushPreview(m) => {
                let force = m.preview.needs_force_with_lease;
                (title, remote, enabled) = m.content(l);
                spec.title = &title;
                spec.kind = if force { Danger } else { Confirm };
                yes = m.confirm;
                action = if force {
                    l.tr("Force push", "Отправить с заменой")
                } else {
                    l.tr("Push", "Отправить")
                };
                spec.blocks = remote
                    .iter()
                    .map(|(s, w)| if *w { Warning(s) } else { Paragraph(s) })
                    .collect();
            }
            CreateTag(oid, subject, v, i) => {
                spec.kind = Form;
                spec.title = l.tr("Create tag", "Создать тег");
                action = l.tr("Create", "Создать");
                enabled = !v[0].trim().is_empty();
                at = format!("{}: {} {subject}", l.tr("At", "На"), short(oid));
                spec.blocks = vec![
                    Fields(vec![
                        field(l.tr("Name", "Имя"), &v[0], "v1.0.0", *i == 0),
                        field(
                            l.tr("Message", "Сообщение"),
                            &v[1],
                            l.tr("Optional", "Необязательно"),
                            *i == 1,
                        ),
                    ]),
                    Note(&at),
                ];
                if !enabled {
                    spec.blocks
                        .push(Note(l.tr("Enter a tag name to create", "Введите имя тега")));
                }
            }
            Jump(q) => {
                spec.kind = Form;
                spec.title = l.tr("Go to commit / ref", "Перейти к коммиту / ссылке");
                action = l.tr("Go", "Перейти");
                spec.blocks.push(Fields(vec![field(
                    l.tr("Target", "Цель"),
                    q,
                    l.tr("Hash, tag or branch", "Хеш, тег или ветка"),
                    true,
                )]));
            }
            RewordInput(_, text) => {
                spec.kind = Form;
                spec.title = l.tr("Commit message", "Сообщение коммита");
                action = l.tr("Review", "Проверить");
                enabled = !text.trim().is_empty();
                msg = text.replace('\n', " / ");
                spec.blocks.push(Fields(vec![field(
                    l.tr("Message", "Сообщение"),
                    &msg,
                    l.tr("Subject", "Тема"),
                    true,
                )]));
            }
            Filter(v, f, i) => {
                spec.kind = Form;
                spec.title = l.tr("Filter", "Фильтр");
                action = l.tr("Apply", "Применить");
                let labels = [
                    l.tr("Text", "Текст"),
                    l.tr("Author", "Автор"),
                    l.tr("Path", "Путь"),
                    l.tr("Since", "С"),
                    l.tr("Until", "До"),
                ];
                let mut fields = labels
                    .into_iter()
                    .enumerate()
                    .map(|(n, label)| {
                        field(
                            label,
                            &v[n],
                            if n >= 3 {
                                "YYYY-MM-DD"
                            } else {
                                l.tr("Any", "Любой")
                            },
                            n == *i,
                        )
                    })
                    .collect::<Vec<_>>();
                check = if *f { "x" } else { " " };
                fields.push(field(
                    l.tr("Family only", "Только семья"),
                    check,
                    "",
                    *i == 5,
                ));
                spec.blocks.push(Fields(fields));
            }
            Overlay::Menu(cursor) => {
                spec.kind = ModalKind::Menu;
                spec.title = l.tr("Actions", "Действия");
                spec.max_height = 24;
                action = "";
                items = modals_menu::items(state, l);
                spec.blocks.push(MenuItems(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, (section, label, key, danger))| MenuItem {
                            group: (!section.is_empty()).then_some(*section),
                            label,
                            key,
                            danger: *danger,
                            active: i == *cursor,
                        })
                        .collect(),
                ));
            }
            Diff(s, i) => {
                spec.kind = Message;
                spec.title = if state.last_remote_error_output.as_ref() == Some(s) {
                    l.tr("Git output", "Вывод Git")
                } else {
                    l.tr("Commit Diff", "Изменения коммита")
                };
                spec.max_width = 120;
                spec.blocks.push(Paragraph(s));
                scroll = *i;
                action = close;
            }
            RebaseEditor(m) => {
                spec.kind = List;
                spec.max_width = 114;
                (title, plan, notes, help) = m.content(l, area.width, area.height);
                spec.title = &title;
                spec.blocks.push(ListRows(
                    plan.iter()
                        .map(|(label, active)| ListRow {
                            label,
                            active: *active,
                        })
                        .collect(),
                ));
                if !notes.is_empty() {
                    spec.blocks.push(Warning(&notes));
                }
                spec.blocks.push(Note(&help));
                action = "";
            }
        }
        match spec.kind {
            ModalKind::Menu | List => spec.buttons.clear(),
            Message => spec.buttons = vec![button(close)],
            _ => {
                spec.focused_button = if spec.kind == Form {
                    usize::MAX
                } else {
                    usize::from(yes)
                };
                spec.buttons.push(ModalButton {
                    label: action,
                    enabled,
                    destructive: spec.kind == Danger,
                });
            }
        }
        let layout = Modal::paint_scrolled(area, &spec, scroll, t, b);
        if matches!(self, Diff(..)) {
            state.diff_rows.set(layout.total_rows);
        }
    }
}
