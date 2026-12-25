#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#sets");
use super::*;
use PultAction as A;
pub(super) fn toggle(s: &mut Pult, id: &str) -> A {
    let Some(m) = s.selection.clone() else {
        return A::None;
    };
    let result = if s
        .sets
        .sets()
        .iter()
        .any(|b| b.id == id && b.members.contains(&m))
    {
        s.sets.remove(id, &m)
    } else {
        s.sets.add(id, m)
    };
    if result.is_ok() {
        A::SetsChanged
    } else {
        A::None
    }
}
#[derive(Default)]
pub(super) struct Manager {
    idx: usize,
    row: usize,
    edit: Option<(bool, String)>,
    error: bool,
}
impl Manager {
    pub fn new(s: &Pult) -> Self {
        Self {
            idx: s
                .sets
                .sets()
                .iter()
                .position(|b| s.view == View::OnlySet(b.id.clone()))
                .unwrap_or(0),
            ..Self::default()
        }
    }
    pub fn key(&mut self, s: &mut Pult, k: KeyEvent) -> (bool, A) {
        let b = &s.sets.sets()[self.idx];
        let id = b.id.clone();
        self.error = false;
        if let Some((new, name)) = &mut self.edit {
            match k.code {
                K::Esc => self.edit = None,
                K::Char(c) => name.push(c),
                K::Backspace => {
                    name.pop();
                }
                K::Enter => {
                    let ok = if *new {
                        s.sets.create(name).map(|_| {
                            self.idx = s.sets.sets().len() - 1;
                            self.row = 0
                        })
                    } else {
                        s.sets.rename(&id, name)
                    };
                    if ok.is_ok() {
                        self.edit = None;
                        return (true, A::SetsChanged);
                    }
                    self.error = true
                }
                _ => {}
            }
            return (true, A::None);
        }
        let last = b.members.len().saturating_sub(1);
        self.row = self.row.min(last);
        let result = match k.code {
            K::Esc => return (false, A::None),
            K::Enter => {
                s.view = View::OnlySet(id);
                return (false, A::ViewChanged);
            }
            K::Tab | K::Right | K::Left => {
                let n = s.sets.sets().len();
                self.idx = (self.idx + if k.code == K::Left { n - 1 } else { 1 }) % n;
                self.row = 0;
                return (true, A::None);
            }
            K::Char('n' | 'r') => {
                let new = k.code == K::Char('n');
                self.edit = Some((new, if new { String::new() } else { b.name.clone() }));
                return (true, A::None);
            }
            K::Up | K::Down => {
                let old = self.row;
                self.row = if k.code == K::Up {
                    old.saturating_sub(1)
                } else {
                    (old + 1).min(last)
                };
                if !k.modifiers.contains(M::ALT) || old == self.row {
                    return (true, A::None);
                }
                s.sets.move_member(&id, old, self.row)
            }
            K::Char('*') => return (true, toggle(s, &id)),
            K::Char('c') => s.sets.toggle_collapsed(&id),
            K::Char('p') => s.sets.set_phone_default((!b.phone_default).then_some(&id)),
            K::Delete => {
                let result = s.sets.delete(&id);
                if result.is_ok() {
                    self.idx = 0;
                    self.row = 0;
                    if s.view == View::OnlySet(id) {
                        s.view = View::All
                    }
                }
                result
            }
            _ => return (true, A::None),
        };
        self.error = result.is_err();
        (true, if self.error { A::None } else { A::SetsChanged })
    }
    pub fn draw(&self, s: &Pult, p: &mut Paint, a: Rect) {
        let a = Rect::new(a.x, a.y, a.width.min(60), a.height);
        p.clear(a);
        let iris = p.style(Role::Iris);
        p.line(
            a,
            0,
            p.tr(
                "Sets   Tab next   Esc close",
                "Подборки   Tab дальше   Esc закрыть",
            ),
            iris,
        );
        let b = &s.sets.sets()[self.idx];
        p.line(
            a,
            1,
            format!("★ {} ({})", b.title(p.lang == UiLang::Ru), b.members.len()),
            p.theme.title(),
        );
        p.line(
            a,
            2,
            p.tr(
                "n New  r Rename  Del Delete  * Add/remove",
                "n Новая  r Имя  Del Удалить  * В подборку/убрать",
            ),
            p.theme.text(),
        );
        p.line(
            a,
            3,
            p.tr(
                "Alt+Up/Down Move   c Collapse   p Phone default",
                if p.ascii {
                    "Alt+Вверх/Вниз Двигать   c Свернуть   p На телефоне по умолчанию"
                } else {
                    "Alt+↑↓ Двигать   c Свернуть   p На телефоне по умолчанию"
                },
            ),
            p.theme.dim(),
        );
        if let Some((_, name)) = &self.edit {
            p.line(a, 4, format!("> {name}_"), iris)
        }
        if self.error {
            p.line(
                a,
                5,
                p.tr("Change rejected", "Изменение отклонено"),
                p.theme.danger(),
            )
        }
        let start = (self.row + 7).saturating_sub(a.height as usize);
        for (i, m) in b.members.iter().enumerate().skip(start) {
            p.line(
                a,
                6 + i - start,
                format!("{} @{}", m.key().id, m.key().host.0),
                if i == self.row {
                    p.theme.row_selection()
                } else {
                    p.theme.text()
                },
            )
        }
    }
}

pub(super) fn strip(s: &Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord]) -> Rect {
    let View::OnlySet(id) = &s.view else { return a };
    let sets = s.sets.sets();
    let Some((i, set)) = sets.iter().enumerate().find(|(_, b)| &b.id == id) else {
        return a;
    };
    if a.height < 2 {
        return a;
    }
    let n = s.project(rows).outside_set_summary;
    let title = format!(
        "★ {} · {} {} {}",
        set.title(p.lang == UiLang::Ru),
        i + 1,
        p.tr("of", "из"),
        sets.len()
    );
    let alert = format!(
        "{}: {n} {} · A {}",
        p.tr("Outside set", "Вне подборки"),
        p.tr("waiting", rail::waiting_verb(n)),
        p.tr("show", "показать")
    );
    let w = if n > 0 {
        (alert.chars().count() as u16).min(a.width.saturating_sub(12))
    } else {
        0
    };
    p.line(
        Rect {
            width: a.width - w,
            ..a
        },
        0,
        title,
        p.theme.role_fg_bold(Role::Iris),
    );
    p.line(
        Rect::new(a.right() - w, a.y, w, 1),
        0,
        alert,
        p.theme.role_fg_bold(Role::Love),
    );
    Rect {
        y: a.y + 1,
        height: a.height - 1,
        ..a
    }
}
#[test]
fn active_set_and_outside_alert_share_row() {
    let mut s = Pult::default();
    let rows = tests::rows(3);
    let id = s.sets.create("Team").unwrap();
    s.sets.add(&id, SetMember::agent(&rows[2])).unwrap();
    s.view = View::OnlySet(id);
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 26));
    let t = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        Tier::T3,
    );
    let a = buf.area;
    s.render(&mut buf, a, &t, UiLang::Ru, &rows);
    let line: String = buf.content[..120].iter().map(|c| c.symbol()).collect();
    assert!(
        line.contains("★ Team · 2 из 2") && line.contains("Вне подборки: 2 ждут · A показать"),
        "{line}"
    );
    assert_eq!(buf[(119, 0)].fg, t.color(Role::Love));
}
