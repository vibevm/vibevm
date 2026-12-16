specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use Overlay::*;
use input::moved;
use ratatui_core::widgets::Widget;
use ratatui_widgets::clear::Clear;
pub(super) enum Overlay {
    HistoryDanger(history_ops::HistoryDangerModal),
    RewordInput(history_ops::Rewrite, String),
    RebaseEditor(rebase_modal::RebaseEditorModal),
    Filter([String; 5], bool, usize),
    Jump(String),
    CreateTag(String, [String; 2], usize),
    DeleteTag(String, bool),
    UndoConfirm(String, String, bool),
    Menu(usize),
    Diff(String, usize),
}
const ACTIONS: [(&str, &str, K, M); 9] = [
    ("t: Create tag", "t: Создать тег", K::Char('t'), M::NONE),
    (
        "F8: Delete tag (Branches)",
        "F8: Удалить тег (Ветки)",
        K::F(8),
        M::NONE,
    ),
    ("y: Copy hash", "y: Копировать хеш", K::Char('y'), M::NONE),
    (
        "F3: View commit diff",
        "F3: Изменения коммита",
        K::F(3),
        M::NONE,
    ),
    (
        "f: Filter by family",
        "f: Только семья",
        K::Char('f'),
        M::NONE,
    ),
    (
        "Ctrl+U: Clear filters",
        "Ctrl+U: Сбросить фильтры",
        K::Char('u'),
        M::CONTROL,
    ),
    (
        "Ctrl+G: Go to commit",
        "Ctrl+G: Перейти к коммиту",
        K::Char('g'),
        M::CONTROL,
    ),
    (
        "Ctrl+R: Refresh",
        "Ctrl+R: Обновить",
        K::Char('r'),
        M::CONTROL,
    ),
    ("Ctrl+Z: Undo", "Ctrl+Z: Отменить", K::Char('z'), M::CONTROL),
];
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
}
#[rustfmt::skip]
fn history_actions(s:&LogScreenState,l:UiLang)->Vec<(History,&'static str)>{
    use History::*;
    let mut list=vec![
        (Cherry,l.tr("c: Cherry-pick","c: Перенести коммиты")),(Revert,l.tr("Revert","Обратный коммит")),
        (Reset,l.tr("x: Reset branch here...","x: Сбросить ветку сюда...")),(Reword,l.tr("Reword commit","Изменить сообщение коммита")),
        (Squash,l.tr("Squash selected commits","Объединить отмеченные коммиты")),(Drop,l.tr("Drop commit","Удалить коммит")),
        (Interactive,l.tr("Interactive rebase from here...","Интерактивное перебазирование отсюда...")),
        (Working,l.tr("Compare with working tree","Сравнить с рабочим деревом")),(Compare,l.tr("Compare 2 selected commits","Сравнить 2 отмеченных коммита")),
    ];
    if let Some(state)=&s.rebase_state {
        if rebase_modal::halted(state){list.push((Continue,l.tr("Continue rebase","Продолжить перебазирование")));list.push((Abort,l.tr("Abort rebase","Прервать перебазирование")));}
        else{list.push((Recover,l.tr("Recover rebase","Восстановить перебазирование")));}
    }list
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
        (K::BackTab | K::Tab, M::SHIFT) | (K::Up, M::NONE) => *i = (*i + n - 1) % n,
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
            HistoryDanger(m) => {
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
            CreateTag(oid, values, i) => {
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
            DeleteTag(_, yes) | UndoConfirm(_, _, yes) => match (k.code, k.modifiers) {
                (K::Left, M::NONE) => *yes = false,
                (K::Right, M::NONE) => *yes = true,
                (K::Enter, M::NONE) => {
                    if !*yes || self.refuse(selector) {
                        return;
                    }
                    match o {
                        DeleteTag(name, _) => self.enqueue(Request::DeleteTag(name)),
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
                if enter {
                    if *i >= ACTIONS.len() {
                        if let Some((a, _)) = history_actions(self, l).get(*i - ACTIONS.len()) {
                            self.history(*a, selector);
                        }
                        return;
                    }
                    if *i == 1 && self.focus != Pane::Branches {
                        return self.say("Select a tag in Branches", "Выберите тег в панели веток");
                    }
                    let (_, _, code, m) = ACTIONS[*i];
                    if code == K::Char('u') {
                        return self.clear_filters();
                    }
                    self.action(code, m, selector, l);
                    return;
                }
                if k.modifiers == M::NONE {
                    *i = moved(
                        *i,
                        k.code,
                        5,
                        ACTIONS.len() + history_actions(self, l).len(),
                    );
                }
            }
            Diff(text, i) => {
                if k.modifiers == M::NONE {
                    *i = moved(*i, k.code, 10, text.lines().count());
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
            HistoryDanger(..) => l.tr(
                "Left/Right: choose | Enter: confirm | PgUp/PgDn: warnings | Esc: cancel",
                "←/→: выбор | Enter: подтвердить | PgUp/PgDn: предупреждения | Esc: отмена",
            ),
            RebaseEditor(..) => l.tr(
                "Tab: preview | Ctrl+S: review and start | Esc: cancel",
                "Tab: просмотр | Ctrl+S: проверка и запуск | Esc: отмена",
            ),
            RewordInput(..) => l.tr(
                "Ctrl+U: clear | Enter: review | Esc: cancel",
                "Ctrl+U: очистить | Enter: проверить | Esc: отмена",
            ),
            Filter(..) => l.tr(
                "Enter: apply | Esc: cancel | Ctrl+U: clear | Tab: field | Space: family",
                "Enter: применить | Esc: отмена | Ctrl+U: сброс | Tab: поле | Space: семья",
            ),
            Diff(..) => l.tr(
                "Esc: close | PgUp/PgDn: scroll",
                "Esc: закрыть | PgUp/PgDn: прокрутка",
            ),
            DeleteTag(..) | UndoConfirm(..) => l.tr(
                "Esc: cancel | Left/Right: choose | Enter: confirm",
                "Esc: отмена | Влево/вправо: выбор | Enter: подтвердить",
            ),
            _ => l.tr(
                "Enter: select | Esc: cancel | Tab: field",
                "Enter: выбрать | Esc: отмена | Tab: поле",
            ),
        }
    }
    pub fn draw(&self, area: Rect, b: &mut Buffer, t: &Theme, l: UiLang, state: &LogScreenState) {
        let (title, mut lines, selected) = match self {
            HistoryDanger(m) => {
                let (rows, i) = m.rows(l, area.height.saturating_sub(2) as usize);
                (l.tr("DANGER ZONE", "ОПАСНАЯ ЗОНА"), rows, i)
            }
            RebaseEditor(m) => {
                let (rows, i) = m.rows(l, area.height as usize);
                (
                    l.tr("Interactive rebase", "Интерактивное перебазирование"),
                    rows,
                    i,
                )
            }
            RewordInput(_, msg) => (
                l.tr("Commit message", "Сообщение коммита"),
                msg.split('\n').map(str::to_owned).collect(),
                msg.matches('\n').count(),
            ),
            Filter(v, f, i) => {
                let labels = [
                    l.tr("Text", "Текст"),
                    l.tr("Author", "Автор"),
                    l.tr("Path", "Путь"),
                    l.tr("Since", "С"),
                    l.tr("Until", "До"),
                ];
                let mut rows: Vec<_> = labels
                    .iter()
                    .zip(v)
                    .map(|(k, s)| format!("{k}: {s}"))
                    .collect();
                rows.push(format!(
                    "[{}] {}",
                    if *f { "x" } else { " " },
                    l.tr("Family only", "Только семья")
                ));
                (l.tr("Filter", "Фильтр"), rows, *i)
            }
            Jump(s) => (
                l.tr("Go to commit / ref", "Перейти к коммиту / ссылке"),
                vec![s.clone()],
                0,
            ),
            CreateTag(oid, v, i) => (
                l.tr("Create tag", "Создать тег"),
                vec![
                    format!("{}: {}", l.tr("Name", "Имя"), v[0]),
                    format!("{}: {}", l.tr("Message", "Сообщение"), v[1]),
                    short(oid).into(),
                ],
                *i,
            ),
            DeleteTag(name, _) => (
                l.tr("DANGER ZONE · Delete tag", "ОПАСНАЯ ЗОНА · Удаление тега"),
                vec![
                    name.clone(),
                    l.tr(
                        "A backup ref is kept. Ctrl+Z restores the tag.",
                        "Останется резервная ссылка. Ctrl+Z вернёт тег.",
                    )
                    .into(),
                ],
                usize::MAX,
            ),
            UndoConfirm(_, summary, _) => (
                l.tr(
                    "DANGER ZONE · Undo operation",
                    "ОПАСНАЯ ЗОНА · Отмена операции",
                ),
                vec![summary.clone()],
                usize::MAX,
            ),
            Menu(i) => (
                l.tr("Actions", "Действия"),
                ACTIONS
                    .iter()
                    .map(|(en, ru, _, _)| l.tr(en, ru).into())
                    .chain(history_actions(state, l).into_iter().map(|(_, x)| x.into()))
                    .collect(),
                *i,
            ),
            Diff(s, i) => (
                l.tr("Commit Diff", "Изменения коммита"),
                s.lines()
                    .skip(*i)
                    .take(area.height as usize)
                    .map(str::to_owned)
                    .collect(),
                usize::MAX,
            ),
        };
        let diff = matches!(self, Diff(..) | HistoryDanger(..) | RebaseEditor(..));
        let w = if diff { area.width } else { area.width.min(68) };
        let h = if diff {
            area.height
        } else {
            area.height.min(lines.len() as u16 + 4)
        };
        let r = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        Clear.render(r, b);
        let inner = frame(r, b, t, &render::caption(title, t));
        let skip = if selected == usize::MAX {
            0
        } else {
            (selected + 1).saturating_sub(inner.height as usize)
        };
        for (i, s) in lines
            .drain(..)
            .enumerate()
            .skip(skip)
            .take(inner.height as usize)
        {
            line(
                inner,
                (i - skip) as u16,
                b,
                if i == selected {
                    t.selection()
                } else {
                    t.text()
                },
                &ellipsize(&s, inner.width, t),
            );
        }
        if let DeleteTag(_, yes) | UndoConfirm(_, _, yes) = self {
            let action = if matches!(self, DeleteTag(..)) {
                l.tr("[ Delete tag ]", "[ Удалить тег ]")
            } else {
                l.tr("[ Undo ]", "[ Отменить ]")
            };
            let y = inner.height.saturating_sub(1);
            line(
                inner,
                y,
                b,
                if *yes { t.text() } else { t.selection() },
                l.tr("[ Cancel ]", "[ Назад ]"),
            );
            if inner.width > 12 {
                line(
                    Rect {
                        x: inner.x + 12,
                        width: inner.width - 12,
                        ..inner
                    },
                    y,
                    b,
                    if *yes { t.selection() } else { t.danger() },
                    action,
                );
            }
        }
    }
}
