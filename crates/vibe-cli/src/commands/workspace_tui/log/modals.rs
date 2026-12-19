#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::quick_actions::undo_hint;
use super::*;
use Overlay::*;
use input::moved;
pub(super) enum Overlay {
    PushPreview(remote_modal::PushModalState),
    HistoryDanger(history_ops::HistoryDangerModal),
    RewordInput(history_ops::Rewrite, String),
    RebaseEditor(rebase_modal::RebaseEditorModal),
    Filter([String; 5], bool, usize),
    Jump(String),
    CreateTag(String, String, [String; 2], usize),
    DeleteTag(String, String, bool),
    UndoConfirm(String, String, bool),
    Menu(usize),
    GitOutput(String, usize),
}
#[derive(Clone, Copy)]
pub(super) enum History {
    Cherry,
    Revert,
    Reset,
    Reword,
    Squash,
    Drop,
    Interactive,
    Working,
    Compare,
    Continue,
    Abort,
    Recover,
    Fetch,
    PullMerge,
    PullRebase,
    Push,
}
pub(super) fn edit(value: &mut String, k: KeyEvent) {
    match (k.code, k.modifiers) {
        (K::Char(c), M::NONE | M::SHIFT) if !c.is_control() => value.push(c),
        (K::Char('u'), M::CONTROL) => value.clear(),
        (K::Backspace, M::NONE) => {
            value.pop();
        }
        _ => {}
    }
}
fn field(i: &mut usize, k: KeyEvent, n: usize) -> bool {
    match (k.code, k.modifiers) {
        (K::Tab | K::Down, M::NONE) => *i = (*i + 1) % n,
        (K::BackTab, M::NONE | M::SHIFT) | (K::Tab, M::SHIFT) | (K::Up, M::NONE) => {
            *i = (*i + n - 1) % n
        }
        _ => return false,
    }
    true
}
fn optional(s: &str) -> Option<String> {
    (!s.trim().is_empty()).then(|| s.trim().to_owned())
}
impl LogScreenState {
    fn clear_filters(&mut self) {
        self.filter = Default::default();
        self.reload();
    }
    pub(super) fn modal_key(&mut self, mut o: Overlay, k: KeyEvent, selector: bool, l: UiLang) {
        let enter = k.code == K::Enter && k.modifiers == M::NONE;
        if k.code == K::Esc && k.modifiers == M::NONE {
            return;
        }
        match &mut o {
            PushPreview(m) => {
                if enter {
                    if self.refuse(selector) || !m.confirm {
                        return;
                    }
                    if let Some(options) = m.build_push_options() {
                        return self.enqueue(Request::Push(options));
                    }
                }
                m.key(k);
            }
            HistoryDanger(m) => {
                if m.blocked() && enter {
                    return;
                }
                if enter {
                    if !self.refuse(selector)
                        && let Some(req) = m.request()
                    {
                        self.enqueue(req);
                    }
                    return;
                }
                if k.modifiers == M::NONE {
                    m.key(k.code);
                }
            }
            RewordInput(op, msg) => {
                if enter {
                    if self.refuse(selector) {
                        return;
                    }
                    if !msg.trim().is_empty() {
                        return self.enqueue(Request::WithMessage(op.clone(), msg.clone()));
                    }
                }
                edit(msg, k);
            }
            RebaseEditor(m) => {
                if let Some(req) = m.key(k) {
                    if self.refuse(selector) {
                        return;
                    }
                    self.enqueue(req);
                }
            }
            Filter(values, family, i) => {
                if k.code == K::Char('u') && k.modifiers == M::CONTROL {
                    return self.clear_filters();
                }
                if enter {
                    let [grep, author, path, since, until] = values.each_ref().map(|s| optional(s));
                    self.filter.grep = grep;
                    self.filter.author = author;
                    self.filter.paths = path.into_iter().collect();
                    self.filter.since = since;
                    self.filter.until = until;
                    self.filter.only_my_family = *family;
                    return self.reload();
                }
                if !field(i, k, 6) {
                    if *i == 5 {
                        if k.code == K::Char(' ') && k.modifiers == M::NONE {
                            *family = !*family;
                        }
                    } else {
                        edit(&mut values[*i], k);
                    }
                }
            }
            Jump(q) => {
                if enter {
                    return self.enqueue(Request::JumpRef(q.trim().into()));
                }
                edit(q, k);
            }
            CreateTag(oid, _, values, i) => {
                if enter {
                    if self.refuse(selector) {
                        return;
                    }
                    if let Some(name) = optional(&values[0]) {
                        return self.enqueue(Request::CreateTag {
                            name,
                            target_oid: oid.clone(),
                            message: optional(&values[1]),
                        });
                    }
                    self.say("Tag name required", "Укажите имя тега");
                }
                if !field(i, k, 2) {
                    edit(&mut values[*i], k);
                }
            }
            DeleteTag(_, _, yes) | UndoConfirm(_, _, yes) => match (k.code, k.modifiers) {
                (K::Tab | K::BackTab, M::NONE | M::SHIFT) => *yes = !*yes,
                (K::Left, M::NONE) => *yes = false,
                (K::Right, M::NONE) => *yes = true,
                (K::Enter, M::NONE) => {
                    if !*yes || self.refuse(selector) {
                        return;
                    }
                    match o {
                        DeleteTag(name, _, _) => self.enqueue(Request::DeleteTag(name)),
                        UndoConfirm(id, _, _) if !id.trim().is_empty() => {
                            self.enqueue(Request::RunUndo(id))
                        }
                        _ => {}
                    }
                    return;
                }
                _ => {}
            },
            Menu(i) => {
                if modals_menu::key(self, i, k, selector, l) {
                    return;
                }
            }
            GitOutput(text, i) => {
                if enter {
                    return;
                }
                if k.modifiers == M::NONE {
                    *i = moved(
                        *i,
                        k.code,
                        10,
                        self.diff_rows.get().max(text.lines().count()),
                    );
                }
            }
        }
        self.overlay = Some(o);
    }
}
impl Overlay {
    pub fn filter(f: &LogFilter) -> Self {
        Self::Filter(
            [
                f.grep.clone(),
                f.author.clone(),
                f.paths.first().cloned(),
                f.since.clone(),
                f.until.clone(),
            ]
            .map(Option::unwrap_or_default),
            f.only_my_family,
            0,
        )
    }
    pub fn bar(&self, l: UiLang) -> &'static str {
        match self {
            PushPreview(m) => m.bar(l),
            HistoryDanger(m) if m.blocked()=>l.tr("Enter: close · Esc: close","Enter: закрыть · Esc: закрыть"),
            HistoryDanger(m) if matches!(m.op,history_ops::Rewrite::Reset(_))&&!m.has_checkbox()=>l.tr("Left/Right: choose · Tab: mode · Enter: confirm · Esc: cancel · PgUp/PgDn: warnings","Влево/вправо: выбор · Tab: режим · Enter: да · Esc: отмена · PgUp/PgDn: предупреждения"),
            HistoryDanger(m) => match (m.has_checkbox(), m.has_warnings()) {
                (false,false)=>l.tr("Left/Right: choose · Enter: confirm · Esc: cancel","Влево/вправо: выбор · Enter: подтвердить · Esc: отмена"),
                (false,true)=>l.tr("Left/Right: choose · Enter: confirm · PgUp/PgDn: warnings · Esc: cancel","Влево/вправо: выбор · Enter: подтвердить · PgUp/PgDn: предупреждения · Esc: отмена"),
                (true,false)=>l.tr("Space: toggle · Left/Right: choose · Enter: confirm · Esc: cancel","Пробел: флажок · Влево/вправо: выбор · Enter: подтвердить · Esc: отмена"),
                (true,true)=>l.tr("Space: toggle · Left/Right: choose · Enter: confirm · PgUp/PgDn: warnings · Esc: cancel","Пробел: флажок · Влево/вправо: выбор · Enter: подтвердить · PgUp/PgDn: предупреждения · Esc: отмена"),
            },
            RebaseEditor(..) => l.tr(
                "Space: action · Tab: preview · Ctrl+S: review and start · Esc: cancel",
                "Пробел: действие · Tab: просмотр · Ctrl+S: проверка и запуск · Esc: отмена",
            ),
            RewordInput(..) => l.tr(
                "Ctrl+U: clear · Enter: review · Esc: cancel",
                "Ctrl+U: очистить · Enter: проверить · Esc: отмена",
            ),
            Filter(..) => l.tr(
                "Enter: apply · Esc: cancel · Ctrl+U: clear · Tab: field · Space: family",
                "Enter: применить · Esc: отмена · Ctrl+U: сброс · Tab: поле · Space: семья",
            ),
            GitOutput(..) => l.tr(
                "Esc: close · PgUp/PgDn: scroll",
                "Esc: закрыть · PgUp/PgDn: прокрутка",
            ),
            DeleteTag(..) | UndoConfirm(..) => l.tr(
                "Left/Right: choose · Enter: confirm · Esc: cancel",
                "Влево/вправо: выбор · Enter: подтвердить · Esc: отмена",
            ),
            Menu(..)=>l.tr("Up/Down: select · Enter: run · Esc: close","Вверх/вниз: выбор · Enter: выполнить · Esc: закрыть"),
            Jump(..)=>l.tr("Enter: go · Esc: cancel","Enter: перейти · Esc: отмена"),
            CreateTag(..) => l.tr(
                "Enter: create · Tab: field · Esc: cancel",
                "Enter: создать · Tab: поле · Esc: отмена",
            ),
        }
    }
}
#[cfg(test)]
#[path = "tests_w2c_modals.rs"]
mod tests_w2c_modals;

#[test]
fn backtab_wraps_modal_fields_with_or_without_shift() {
    for mods in [M::NONE, M::SHIFT] {
        let mut i = 0;
        assert!(field(&mut i, KeyEvent::new(K::BackTab, mods), 6));
        assert_eq!(i, 5);
    }
}

#[test]
fn clean_log_labels() {
    for l in [UiLang::En, UiLang::Ru] {
        for text in [Overlay::Menu(0).bar(l), undo_hint(l)] {
            super::super::quick_actions::assert_clean_label(text);
        }
    }
}
