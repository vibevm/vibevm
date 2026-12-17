specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use Overlay::*;
use input::moved;
use ratatui_core::widgets::Widget;
use ratatui_widgets::clear::Clear;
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
    Diff(String, usize),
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
            PushPreview(m) => m.bar(l),
            HistoryDanger(m) if m.blocked()=>l.tr("Enter/Esc: close","Enter/Esc: закрыть"),
            HistoryDanger(m) => match (m.has_checkbox(), m.has_warnings()) {
                (false,false)=>l.tr("Left/Right: choose · Enter: confirm · Esc: cancel","Влево/вправо: выбор · Enter: подтвердить · Esc: отмена"),
                (false,true)=>l.tr("Left/Right: choose · Enter: confirm · PgUp/PgDn: warnings · Esc: cancel","Влево/вправо: выбор · Enter: подтвердить · PgUp/PgDn: предупреждения · Esc: отмена"),
                (true,false)=>l.tr("Space: toggle · Left/Right: choose · Enter: confirm · Esc: cancel","Пробел: флажок · Влево/вправо: выбор · Enter: подтвердить · Esc: отмена"),
                (true,true)=>l.tr("Space: toggle · Left/Right: choose · Enter: confirm · PgUp/PgDn: warnings · Esc: cancel","Пробел: флажок · Влево/вправо: выбор · Enter: подтвердить · PgUp/PgDn: предупреждения · Esc: отмена"),
            },
            RebaseEditor(..) => l.tr(
                "Tab: preview · Ctrl+S: review and start · Esc: cancel",
                "Tab: просмотр · Ctrl+S: проверка и запуск · Esc: отмена",
            ),
            RewordInput(..) => l.tr(
                "Ctrl+U: clear · Enter: review · Esc: cancel",
                "Ctrl+U: очистить · Enter: проверить · Esc: отмена",
            ),
            Filter(..) => l.tr(
                "Enter: apply · Esc: cancel · Ctrl+U: clear · Tab: field · Space: family",
                "Enter: применить · Esc: отмена · Ctrl+U: сброс · Tab: поле · Space: семья",
            ),
            Diff(..) => l.tr(
                "Esc: close · PgUp/PgDn: scroll",
                "Esc: закрыть · PgUp/PgDn: прокрутка",
            ),
            DeleteTag(..) | UndoConfirm(..) => l.tr(
                "Esc: cancel · Left/Right: choose · Enter: confirm",
                "Esc: отмена · Влево/вправо: выбор · Enter: подтвердить",
            ),
            Menu(..)=>l.tr("Up/Down: select · Enter: run · Esc: close","Вверх/вниз: выбор · Enter: выполнить · Esc: закрыть"),
            Jump(..)=>l.tr("Enter: go · Esc: cancel","Enter: перейти · Esc: отмена"),
            CreateTag(..) => l.tr(
                "Enter: create · Tab: field · Esc: cancel",
                "Enter: создать · Tab: поле · Esc: отмена",
            ),
        }
    }
    pub fn draw(&self, area: Rect, b: &mut Buffer, t: &Theme, l: UiLang, state: &LogScreenState) {
        let danger_title;
        let (title, mut lines, selected) = match self {
            HistoryDanger(m) => {
                let (rows, i, label) = m.rows(l, area.height.saturating_sub(2) as usize);
                danger_title = if m.blocked() {
                    label
                } else {
                    format!("{} · {label}", l.tr("DANGER ZONE", "ОПАСНАЯ ЗОНА"))
                };
                (danger_title.as_str(), rows, i)
            }
            PushPreview(m) => return m.draw(area, b, t, l),
            RebaseEditor(m) => return m.draw(area, b, t, l),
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
            CreateTag(oid, subject, v, i) => (
                l.tr("Create tag", "Создать тег"),
                vec![
                    format!("{}: {}", l.tr("Name", "Имя"), v[0]),
                    format!("{}: {}", l.tr("Message", "Сообщение"), v[1]),
                    format!("{}: {} {subject}", l.tr("At", "На"), short(oid)),
                ],
                *i,
            ),
            DeleteTag(name, oid, _) => (
                l.tr("DANGER ZONE · Delete tag", "ОПАСНАЯ ЗОНА · Удалить тег"),
                vec![
                    format!("{} {name} ({oid})?", l.tr("Delete tag", "Удалить тег")),
                    l.tr(
                        "Can be restored with Ctrl+Z / vwt undo",
                        "Можно восстановить через Ctrl+Z / vwt undo",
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
            Menu(i) => {
                let (rows, selected) =
                    modals_menu::rows(state, l, t, area.width.min(68).saturating_sub(2), *i);
                (l.tr("Actions", "Действия"), rows, selected)
            }
            Diff(s, i) => (
                if state.last_remote_error_output.as_ref() == Some(s) {
                    l.tr("Git output", "Вывод Git")
                } else {
                    l.tr("Commit Diff", "Изменения коммита")
                },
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
        let mut inner = frame(r, b, t, &render::caption(title, t));
        if r.is_empty() || inner.is_empty() {
            return;
        }
        if matches!(self, DeleteTag(..) | UndoConfirm(..))
            || matches!(self,HistoryDanger(m) if !m.blocked())
        {
            for y in [r.y, r.y + r.height - 1] {
                b.set_style(Rect::new(r.x, y, r.width, 1), t.danger());
            }
            for x in [r.x, r.x + r.width - 1] {
                b.set_style(Rect::new(x, r.y, 1, r.height), t.danger());
            }
        }
        if let DeleteTag(_, _, yes) | UndoConfirm(_, _, yes) = self {
            let action = if matches!(self, DeleteTag(..)) {
                l.tr("[ Delete tag ]", "[ Удалить тег ]")
            } else {
                l.tr("[ Undo ]", "[ Отменить ]")
            };
            buttons(inner, inner.height - 1, b, t, l, action, *yes, true);
            inner.height -= 1;
        }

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
            let y = (i - skip) as u16;
            if let HistoryDanger(m) = self
                && !m.blocked()
                && i == selected
            {
                buttons(inner, y, b, t, l, &s, m.yes, m.enabled());
                continue;
            }
            let style = if i == selected {
                t.selection()
            } else {
                t.text()
            };
            let text = if matches!(self, HistoryDanger(..)) {
                render::caption(&s, t)
            } else {
                s
            };
            line(inner, y, b, style, &ellipsize(&text, inner.width, t));
        }
    }
}
fn buttons(
    r: Rect,
    y: u16,
    b: &mut Buffer,
    t: &Theme,
    l: UiLang,
    action: &str,
    yes: bool,
    enabled: bool,
) {
    let (left, right) = render::split(r, 14);
    let cancel = l.tr("[ Cancel ]", "[ Отмена ]");
    let cursor = |active| if active { ">" } else { " " };
    line(
        left,
        y,
        b,
        if yes { t.text() } else { t.selection() },
        &format!("{} {cancel}", cursor(!yes)),
    );
    line(
        right,
        y,
        b,
        if !enabled {
            t.dim()
        } else if yes {
            t.selection()
        } else {
            t.danger()
        },
        &format!("{} {action}", cursor(yes)),
    );
}
