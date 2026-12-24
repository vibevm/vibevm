#![deny(unsafe_code)]
use super::*;
#[derive(Clone)]
pub struct Hit {
    pub target: Target,
    pub raw: String,
    pub slot: u32,
    pub x: u16,
    pub y: u16,
    pub label: String,
    pub picked: bool,
}
#[derive(Default)]
pub struct Hints {
    pub hits: Vec<Hit>,
    pub prefix: String,
    pub multi: bool,
    pub active: usize,
}
fn alphabet(ru: bool) -> Vec<char> {
    if ru {
        "абвгдежзиклмнопрстуфхцчшщыэюя"
    } else {
        "abcdefghijklmnopqrstuvwxyz"
    }
    .chars()
    .collect()
}
fn physical(c: char, ru: bool) -> char {
    let (a, b) = (
        "qwertyuiop[]asdfghjkl;\u{27}zxcvbnm,.",
        "йцукенгшщзхъфывапролджэячсмитьбю",
    );
    let (from, to) = if ru { (a, b) } else { (b, a) };
    from.chars()
        .zip(to.chars())
        .find_map(|(x, y)| (x == c).then_some(y))
        .unwrap_or(c)
}
impl Stage {
    pub fn hits(&self, all: bool) -> Vec<Hit> {
        use vibe_agents::term::links::{Target as Link, scanner};
        let mut v = vec![];
        let mut slots = self.layout.geometry();
        slots.sort_by_key(|(slot, r)| (*slot != self.layout.view.focus, r.y, r.x));
        for (slot, rect) in slots {
            if !all && slot != self.layout.view.focus {
                continue;
            }
            let Some(id) = self.layout.view.slots.get(&slot) else {
                continue;
            };
            let Some(s) = self.sessions.get(id) else {
                continue;
            };
            let Some(term) = s.terminal.as_ref() else {
                continue;
            };
            let Ok(t) = term.lock() else { continue };
            let grid = t
                .grid()
                .viewport(s.display.scroll.min(t.grid().history.len()));
            for link in scanner::scan(&grid, &Default::default()) {
                let (y, x) = link.start;
                if y + 1 >= rect.height as usize || x >= rect.width as usize {
                    continue;
                }
                let raw = match link.target {
                    Link::Web(url) | Link::Mail(url) => url,
                    Link::File(f) => {
                        let mut path = f.path;
                        if let Some(line) = f.line {
                            path.push_str(&format!(":{line}"));
                            if let Some(col) = f.column {
                                path.push_str(&format!(":{col}"));
                            }
                        }
                        path
                    }
                };
                v.push(Hit {
                    target: self.target(id),
                    slot,
                    raw,
                    x: rect.x + x as u16,
                    y: rect.y + 1 + y as u16,
                    label: String::new(),
                    picked: false,
                });
            }
        }
        let a = alphabet(self.ru);
        let n = a.len();
        let double = v.len() > n;
        v.truncate(n * n);
        for (i, h) in v.iter_mut().enumerate() {
            if double {
                h.label.push(a[i / n]);
            }
            h.label.push(a[i % n]);
        }
        v
    }
    pub(super) fn hint_key(&mut self, k: KeyEvent) -> bool {
        if self.layout.rail {
            return false;
        }
        if self.hints.is_none() && matches!(k.code, K::Char(';' | 'ж')) && k.modifiers.is_empty() {
            let hits = self.hits(true);
            if !hits.is_empty() {
                self.hints = Some(Hints {
                    hits,
                    ..Default::default()
                });
            }
            return true;
        }
        let Some(mut hints) = self.hints.take() else {
            return false;
        };
        match k.code {
            K::Esc => return true,
            K::Tab => hints.multi = true,
            K::Enter => {
                for hit in hints.hits.into_iter().filter(|h| h.picked) {
                    self.take_hit(hit, false);
                }
                return true;
            }
            K::Right => {
                self.link = Some(hints.hits[hints.active].clone());
                self.menu_link();
                return true;
            }
            K::Char(c) => {
                let lower = c.to_lowercase().next().unwrap_or(c);
                hints.prefix.push(physical(lower, self.ru));
                if let Some(i) = hints.hits.iter().position(|h| h.label == hints.prefix) {
                    hints.active = i;
                    hints.prefix.clear();
                    let h = &mut hints.hits[i];
                    if k.modifiers.contains(M::ALT) {
                        self.adjacent = None;
                        self.open_hit(h.clone(), false);
                        return true;
                    }
                    if hints.multi {
                        h.picked = !h.picked;
                    } else {
                        self.take_hit(
                            h.clone(),
                            c.is_uppercase() || k.modifiers.contains(M::SHIFT),
                        );
                        return true;
                    }
                } else if let Some(i) = hints
                    .hits
                    .iter()
                    .position(|h| h.label.starts_with(&hints.prefix))
                {
                    hints.active = i;
                } else {
                    hints.prefix.clear();
                }
            }
            _ => (),
        }
        self.hints = Some(hints);
        true
    }
    pub(super) fn take_hit(&mut self, h: Hit, quote: bool) {
        if !self.valid(&h.target) {
            return;
        }
        if quote {
            self.compose(Some((self.title(&h.target.0).into(), h.raw)));
        } else {
            let old = self.layout.view.focus;
            self.layout.focus(h.slot);
            self.remember(h.raw, false);
            self.layout.focus(old);
        }
    }
}
