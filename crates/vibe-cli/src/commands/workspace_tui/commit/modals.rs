#![deny(unsafe_code)]
//! In-memory modal presentation and event dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::quick_actions::undo_hint;
use super::*;
mod view;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
pub(super) use view::button;
fn short_ref(s: &str) -> String {
    clean_text(
        s.strip_prefix("refs/heads/")
            .or_else(|| s.strip_prefix("refs/remotes/"))
            .unwrap_or(s),
    )
}
fn menu_labels(l: UiLang) -> [&'static str; 22] {
    [
        l.tr("New changelist", "Новый список"),
        l.tr("Rename changelist", "Переименовать список"),
        l.tr("Delete changelist", "Удалить список"),
        l.tr("Set active changelist", "Сделать активным"),
        l.tr("Move file to changelist", "Перенести файл в список"),
        l.tr("Continue conflict operation", "Продолжить операцию"),
        l.tr("Abort conflict operation", "Прервать операцию"),
        l.tr("Refresh", "Обновить"),
        l.tr("Add to .gitignore", "Добавить в .gitignore"),
        l.tr("Add to .git/info/exclude", "Добавить в .git/info/exclude"),
        l.tr("Shelve selected changes", "Отложить выбранное"),
        l.tr("Unshelve", "Вернуть с полки"),
        l.tr(
            "Unshelve and keep on shelf",
            "Вернуть с полки (сохранить копию)",
        ),
        l.tr("Delete shelf", "Удалить полку"),
        l.tr("Apply stash", "Применить stash"),
        l.tr("Pop stash", "Извлечь stash"),
        l.tr("Drop stash", "Удалить stash"),
        l.tr("Rename", "Переименовать"),
        l.tr("Fetch", "Получить"),
        l.tr("Pull (merge)", "Забрать (слияние)"),
        l.tr("Pull (rebase)", "Забрать (перебазирование)"),
        l.tr("Push...", "Отправить…"),
    ]
}
pub(super) fn hook_name(error: &str) -> &str {
    ["prepare-commit-msg", "commit-msg", "pre-commit"]
        .into_iter()
        .find(|name| error.contains(name))
        .unwrap_or(if error.contains("commit hook failed") {
            "pre-commit"
        } else {
            "commit"
        })
}
pub(super) fn hook_output(error: &str) -> String {
    let body = error.strip_prefix("invalid `commit`: ").unwrap_or(error);
    let body = body.split("; supply a valid value").next().unwrap_or(body);
    let body = body
        .trim_start()
        .strip_prefix("commit hook failed:")
        .or_else(|| {
            body.trim_start()
                .strip_prefix(&format!("{} hook failed:", hook_name(body)))
        })
        .unwrap_or(body);
    body.trim()
        .lines()
        .map(clean_text)
        .collect::<Vec<_>>()
        .join("\n")
}
pub(crate) fn commit_hook_no_push_status(hook: &str, lang: UiLang) -> String {
    lang.tr(
        "Commit was not created: the @ hook failed. Nothing was pushed. Your selection and message are kept.",
        "Коммит не создан: не прошёл хук @. Отправка не выполнялась. Выбор и сообщение сохранены.",
    ).replace("@", hook)
}
pub(super) fn hook_failure_status(name: &str, lang: UiLang) -> String {
    lang.tr(
        "Commit was not created: the @ hook failed. Your selection and message are kept.",
        "Коммит не создан: не прошёл хук @. Выбор и сообщение сохранены.",
    )
    .replace('@', name)
}
pub(super) struct Confirmation {
    pub root: PathBuf,
    pub generation: u64,
    pub confirm_focused: bool,
    pub action: ConfirmAction,
}
pub(super) type ConfirmAction = DangerAction;
pub(super) enum DangerAction {
    Stage(staging::StageRequest),
    Switch(staging::Counts),
    Unbacked(diff_data::Unbacked),
    Abort,
    DeleteShelf {
        shelf_id: String,
    },
    DropStash {
        index: usize,
    },
    Rollback {
        selection: SelectionSet,
        known_paths: Vec<String>,
    },
    Amend {
        req_id: u64,
        selection: SelectionSet,
        known_paths: Vec<String>,
        message: String,
        expected_amend: AmendPreview,
    },
    Undo {
        op_id: String,
        summary: String,
    },
}
impl CommitScreenState {
    pub(super) fn fitted_notice(&self, fallback: &str, lang: UiLang, width: u16) -> String {
        let full = self.status_notice(fallback, lang);
        if fallback.starts_with("Commit was not created: the ")
            && fallback.contains("Nothing was pushed.")
            && Line::raw(&full).width() > usize::from(width)
        {
            let summary = lang.tr(
                "No commit. Nothing was pushed.",
                "Коммит не создан. Отправка не выполнялась.",
            );
            if width >= 43 {
                summary.to_owned()
            } else {
                lang.tr("No commit or push", "Нет коммита и отправки")
                    .to_owned()
            }
        } else {
            full
        }
    }
    pub(super) fn status_notice(&self, fallback: &str, lang: UiLang) -> String {
        if fallback.starts_with("Commit was not created: the ") {
            if fallback.contains("Nothing was pushed.") {
                commit_hook_no_push_status(hook_name(fallback), lang)
            } else {
                hook_failure_status(hook_name(fallback), lang)
            }
        } else if lang == UiLang::Ru {
            remote_modal::localized_notice(fallback)
        } else {
            fallback.into()
        }
    }
    #[rustfmt::skip]
    fn abort_lines(&self, l: UiLang) -> Vec<String> {
        use vibe_wt::git_client::ConflictOpKind::*;
        if let Some(s)=self.interactive(){
            if !self.can_abort(){return vec![self.progress_label(l).into()];}
            return vec![format!("{} → {}",clean_text(&s.branch),s.before_oid.chars().take(7).collect::<String>()),
                l.tr("Discard rebase progress and return to the original branch tip?","Отбросить ход перебазирования и вернуться к исходной вершине ветки?").into(),
                l.tr("Not reversible with Ctrl+Z.","Нельзя отменить через Ctrl+Z.").into()];
        }
        let Some(repo) = self.snapshot.as_ref().map(|s| &s.repo) else { return vec![] };
        let ru = matches!(l, UiLang::Ru);
        let op = repo.conflicts.in_progress;
        let mut lines = vec![];
        if let (Some(Merge), false, Some(branch), Some(oid)) = (op, repo.is_detached, &repo.branch, &repo.head_oid) {
            let branch = clean_text(branch);
            let oid: String = oid.chars().take(7).collect();
            let incoming = clean_text(repo.conflicts.incoming_label.as_deref().unwrap_or(l.tr("incoming changes", "входящие изменения")));
            lines.push(if ru { format!("Прервать слияние {incoming} в {branch}?") } else { format!("Abort the merge of {incoming} into {branch}?") });
            lines.push(if ru { format!("{branch} вернётся к {oid}") } else { format!("{branch} returns to {oid}") });
            let conflicts = conflict_paths(repo);
            let n = repo.changes.entries.iter().filter(|e| !e.is_dir && !conflicts.contains(e.rel_path.as_str())
                && (e.kind == ChangeKind::Staged || e.staged_outside_vwt)).count();
            let count = super::super::changes::plural_files_for(n, l);
            lines.push(if n == 0 { l.tr("In-progress merge state will be discarded", "Состояние незавершённого слияния будет отброшено").into() }
                else if ru { format!("Обнаруженные изменения в индексе ({count}) будут отброшены") }
                else { format!("Observed staged changes in {count} will be discarded") });
        } else {
            let name = match op { Some(Merge)=>"merge", Some(Rebase)=>"rebase", Some(CherryPick)=>"cherry-pick", Some(Revert)=>"revert", None=>return lines };
            lines.push(if ru { format!("{}?",self.abort_label(l)) } else { format!("Abort the in-progress {name}?") });
            lines.push(l.tr("The worktree returns to its pre-operation state.", "Рабочее дерево вернётся в состояние до операции.").into());
        }
        lines.push(l.tr("Kept: untracked files and shelves", "Сохранятся: неотслеживаемые файлы и полки").into());
        lines.push(l.tr("Cannot be undone with Ctrl+Z.", "Нельзя отменить через Ctrl+Z.").into());
        lines
    }
    #[rustfmt::skip] // Keep bilingual presentation expressions together.
    fn danger_text(&self, c: &Confirmation, l: UiLang) -> (&'static str, &'static str, String) {
        let (action, button, text) = match &c.action {
            DangerAction::Stage(r)=>r.text(l),
            DangerAction::Switch(c)=>c.text(l),
            DangerAction::Unbacked(change)=>{
                let action=if change.lines {l.tr("Revert lines","Откатить строки")}else{l.tr("Revert hunk","Откатить кусок")};
                (action,action,vec![format!("{action}: {}?",clean_text(&change.path)),l.tr("This revert cannot be undone: Local History is disabled","Отменить откат будет нельзя: локальная история выключена").into(),l.tr("Enable it in Settings → Local History","Включить: Настройки → Локальная история").into()])
            }
            DangerAction::Abort => (self.abort_label(l), self.abort_label(l), self.abort_lines(l)),
            DangerAction::DeleteShelf { shelf_id } => {
                let action = l.tr("Delete shelf", "Удалить полку");
                let mut question = format!("{action} {}?", clean_text(shelf_id));
                if let Some((i, shelf)) = self.snapshot.as_ref().and_then(|s| s.shelves.iter().enumerate().find(|(_, m)| &m.shelf_id == shelf_id)) {
                    let name = shelf.title.as_deref().filter(|t| !t.trim().is_empty())
                        .map_or_else(|| format!("#{}", i+1), |t| format!("“{}”", clean_text(t)));
                    let n = shelf.staged_entries.iter().chain(&shelf.working_entries).chain(&shelf.untracked_entries)
                        .map(|e| &e.path).collect::<BTreeSet<_>>().len();
                    question = format!("{action} {name} ({})?", super::super::changes::plural_files_for(n,l));
                }
                (action, action, vec![question, l.tr("Permanent — cannot be undone with Ctrl+Z.", "Необратимо — нельзя вернуть через Ctrl+Z.").into()])
            }
            DangerAction::DropStash { index } => {
                let action = l.tr("Drop stash", "Удалить stash");
                let name = self.snapshot.as_ref().and_then(|s| s.stashes.iter().find(|m| m.index == *index))
                    .filter(|m| !m.message.trim().is_empty()).map_or_else(|| format!("stash@{{{index}}}"), |m| format!("“{}”", clean_text(&m.message)));
                (action, action, vec![format!("{action} {name}?"), undo_hint(l).into()])
            }
            ConfirmAction::Rollback { selection, known_paths } => {
                let paths = selection.resolve_selected_paths(known_paths);
                let count = super::super::changes::plural_files_for(paths.len(), l);
                let mut lines = vec![format!("{} {count}?", l.tr("Roll back", "Откатить"))];
                for p in paths {
                    let mut line = clean_text(p);
                    if let (Some(sel),Some(raw)) = (selection.hunk_selections().get(p).filter(|s| !s.is_empty()), self.raw_hunks.get(p)) {
                        line.push_str(&format!(" ({} {} {} {})", sel.len(), l.tr("of", "из"), raw.len(), l.tr("hunks", "фрагментов")));
                    }
                    lines.push(line);
                }
                lines.push(undo_hint(l).into());
                (l.tr("Rollback changes", "Откат изменений"), l.tr("Roll back", "Откатить"), lines)
            }
            ConfirmAction::Undo { op_id, summary } => (
                l.tr("Undo operation", "Отмена операции"),
                l.tr("Undo", "Отменить"),
                vec![clean_text(op_id), clean_text(summary)],
            ),
            ConfirmAction::Amend { expected_amend: p, .. } => {
                let branch = self.snapshot.as_ref().and_then(|s| s.repo.branch.as_deref());
                let question = match branch {
                    Some(b) => l
                        .tr("Amend the last commit of @?", "Дополнить последний коммит ветки @?")
                        .replace('@', &short_ref(b)),
                    None => l.tr("Amend the last commit?", "Дополнить последний коммит?").into(),
                };
                let mut lines = vec![question];
                let pushed = l.tr(
                    "• This commit is already on @. After amending you will need a force push.",
                    "• Этот коммит уже на @. После правки потребуется принудительная отправка.",
                );
                lines.extend(p.pushed_to_refs.iter().map(|r| pushed.replace('@', &short_ref(r))));
                let child = l.tr(
                    "• Branch @ is based on it and will need alignment.",
                    "• Ветка @ основана на нём и потребует выравнивания.",
                );
                lines.extend(p.affected_children.iter().map(|r| child.replace('@', &short_ref(r))));
                lines.push(
                    l.tr(
                        "A backup ref is kept. Ctrl+Z restores the commit.",
                        "Резервная ссылка сохранена. Ctrl+Z вернёт коммит.",
                    )
                    .into(),
                );
                let action = l.tr("Amend commit", "Дополнить коммит");
                (action, action, lines)
            }
        };
        (action, button, text.join("\n"))
    }
    pub(super) fn overlay_key(&mut self, key: KeyEvent, selector: bool, lang: UiLang) {
        self.modal_layout.get_mut().take();
        if key.code == K::Enter && self.overlay.as_ref().is_some_and(Overlay::missing_name) {
            return;
        }
        if self.conflict_resolver_open() {
            self.resolver_key(key, selector, lang);
            return;
        }
        if key.modifiers != M::NONE
            && !(key.modifiers == M::SHIFT && matches!(key.code, K::Char(_) | K::BackTab))
        {
            return;
        }
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        if let Overlay::PushPreview(modal) = overlay {
            self.push_key(modal, key.code, selector, lang);
            return;
        }
        if key.code == K::Esc && key.modifiers == M::NONE {
            self.push_after_commit = false;
            if matches!(overlay, Overlay::Filter) {
                self.filter.clear();
            }
            return;
        }
        if let Overlay::DangerConfirm(ref mut c) = overlay {
            match key.code {
                K::Enter => {
                    if !c.confirm_focused {
                        self.push_after_commit = false;
                    }
                    if c.confirm_focused {
                        if let Overlay::DangerConfirm(c) = overlay {
                            self.confirm(c, selector, lang);
                        }
                    }
                    return;
                }
                K::Right | K::Tab | K::Char('l') => c.confirm_focused = true,
                K::Left | K::BackTab | K::Char('h') => c.confirm_focused = false,
                _ => {}
            }
            self.overlay = Some(overlay);
            return;
        }
        match &mut overlay {
            Overlay::PushPreview(_) | Overlay::DangerConfirm(_) | Overlay::ConflictResolver(_) => {
                unreachable!()
            }
            Overlay::IndexRefusal(_, offset) => match key.code {
                K::Enter => return,
                K::Up => *offset = offset.saturating_sub(1),
                K::Down => *offset = offset.saturating_add(1),
                _ => {}
            },
            Overlay::RevertError(_) => {
                if key.code == K::Enter {
                    return;
                }
            }
            Overlay::HookOutput { scroll, output, .. } => match key.code {
                K::Enter => return,
                K::Up => *scroll = scroll.saturating_sub(1),
                K::Down => {
                    let end = output
                        .lines()
                        .count()
                        .saturating_sub(1)
                        .min(u16::MAX as usize);
                    *scroll = scroll.saturating_add(1).min(end as u16);
                }
                _ => {}
            },
            Overlay::History(index) => {
                let messages = self.history();
                match key.code {
                    K::Up => *index = index.saturating_sub(1),
                    K::Down => *index = (*index + 1).min(messages.len().saturating_sub(1)),
                    K::Enter => {
                        if let Some(message) = messages.get(*index) {
                            self.message.insert(message);
                            self.focus = CommitFocus::Message;
                        }
                        return;
                    }
                    _ => {}
                }
            }
            Overlay::Filter
            | Overlay::New(_)
            | Overlay::Rename(_, _)
            | Overlay::ShelveTitle(_)
            | Overlay::RenameShelf { .. }
                if key.code != K::Enter =>
            {
                let text = match &mut overlay {
                    Overlay::Filter => &mut self.filter,
                    Overlay::New(s)
                    | Overlay::Rename(_, s)
                    | Overlay::ShelveTitle(s)
                    | Overlay::RenameShelf { input: s, .. } => s,
                    _ => unreachable!(),
                };
                match key.code {
                    K::Char(c) => text.push(c),
                    K::Backspace => {
                        text.pop();
                    }
                    _ => {}
                }
            }
            Overlay::RenameShelf { shelf_id, input } => {
                self.run_shelf_command(
                    Command::RunRenameShelf {
                        shelf_id: shelf_id.clone(),
                        title: input.clone(),
                    },
                    selector,
                    lang,
                );
                return;
            }
            Overlay::ShelveTitle(text) => {
                self.shelve_title(text.clone(), selector, lang);
                return;
            }
            Overlay::Filter => return,
            Overlay::New(text) => {
                self.mutate(Mutation::Create(text.clone()), selector, lang);
                return;
            }
            Overlay::Rename(id, text) => {
                self.mutate(Mutation::Rename(id.clone(), text.clone()), selector, lang);
                return;
            }
            Overlay::Move(index, path) => {
                let lists = self.snapshot.as_ref().map(|s| &s.lists.lists);
                let count = lists.map_or(0, Vec::len);
                if key.code == K::Down {
                    *index = (*index + 1).min(count.saturating_sub(1));
                }
                if key.code == K::Up {
                    *index = index.saturating_sub(1);
                }
                if key.code == K::Enter {
                    if let Some(list) = lists.and_then(|l| l.get(*index)) {
                        self.mutate(
                            Mutation::Move(list.id.clone(), path.clone()),
                            selector,
                            lang,
                        );
                    }
                    return;
                }
            }
            Overlay::Menu(index) => {
                let indices = self.menu_indices();
                let at = indices.iter().position(|i| i == index).unwrap_or(0);
                if key.code == K::Down {
                    *index = indices[(at + 1).min(indices.len() - 1)];
                }
                if key.code == K::Up {
                    *index = indices[at.saturating_sub(1)];
                }
                if key.code == K::Enter {
                    if *index != 7 && self.refuse_mutation(selector, lang) {
                        return;
                    }
                    self.activate_menu(*index, &indices, selector, lang);
                    return;
                }
            }
            Overlay::Properties(_) => {
                if key.code == K::Enter {
                    return;
                }
            }
        }
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
        self.overlay = Some(overlay);
        self.request_diff(false);
    }
}

#[test]
fn clean_commit_labels() {
    for l in [UiLang::En, UiLang::Ru] {
        for text in menu_labels(l).into_iter().chain([undo_hint(l)]) {
            super::super::quick_actions::assert_clean_label(text);
        }
    }
}

#[test]
fn compact_hook_refusal_reports_both_outcomes() {
    let state = CommitScreenState::default();
    let notice = commit_hook_no_push_status("pre-commit", UiLang::En);
    for (l, outcome) in [
        (UiLang::En, "No commit or push"),
        (UiLang::Ru, "Нет коммита и отправки"),
    ] {
        let text = state.fitted_notice(&notice, l, 32);
        assert!(text.contains(outcome));
        assert!(Line::raw(text).width() <= 32);
    }
}
#[test]
fn form_hints_replace_commit_actions_and_gate_submit() {
    let mut state = CommitScreenState::default();
    state.overlay = Some(Overlay::ShelveTitle(String::new()));
    let frame = super::tests::render(&state, UiLang::Ru, 80, 24, "Ctrl+S");
    assert!(frame.contains("[ Введите название ]"), "{frame}");
    assert!(
        frame
            .lines()
            .last()
            .unwrap()
            .contains("Enter: подтвердить · Esc: отмена")
    );
    assert!(!frame.contains("F8:"));
    state.overlay = Some(Overlay::New(String::new()));
    let frame = super::tests::render(&state, UiLang::En, 80, 24, "Ctrl+S");
    assert!(
        frame.contains("Name is required") && !frame.lines().last().unwrap().contains("Enter:")
    );
    let buttons = state
        .modal_layout
        .borrow()
        .as_ref()
        .unwrap()
        .buttons
        .clone();
    assert!(buttons[1].is_empty());
    state.overlay_key(KeyEvent::new(K::Enter, M::NONE), false, UiLang::En);
    assert!(matches!(state.overlay, Some(Overlay::New(_))));
}

#[test]
fn mono_frames_and_modal_hit_boxes() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let theme = Theme::new(PaletteName::RosePine, Tier::T0);
    let mut state = CommitScreenState::default();
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    state.overlay = Some(Overlay::New("Demo".into()));
    state.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+S");
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert!(text.is_ascii(), "{text}");
    let cancel = state.modal_layout.borrow().as_ref().unwrap().buttons[0];
    state.modal_click((cancel.right(), cancel.y).into(), false, UiLang::En);
    assert!(state.overlay.is_some());
    state.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+S");
    state.modal_click((cancel.x, cancel.y).into(), false, UiLang::En);
    assert!(state.overlay.is_none());
    let resolver = super::tests_w3a::resolver(vec![super::tests_w3a::chunk(
        0,
        conflict_resolver::ResolverChunkKind::Conflict,
    )]);
    resolver.draw(area, &mut buf, &theme, UiLang::En);
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert!(text.is_ascii(), "{text}");
    assert!(text.contains("Ctrl+S: save | e: edit | s: show theirs | a: ours | b: theirs"));
}
