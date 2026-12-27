#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{Role, Theme};
use ratatui_core::{buffer::Buffer, style::Style};
use unicode_width::UnicodeWidthStr;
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
impl Hints {
    pub fn status_line(&self, ru: bool) -> String {
        let switch_budget = 18usize;
        let hit_budget = self.hits.get(self.active).map_or(0, |h| {
            h.label.width() + h.raw.lines().next().unwrap_or_default().width() + 6
        });
        let max_cols = 120usize.saturating_sub(switch_budget + hit_budget);
        let n = self.hits.len();
        let marked = self
            .hits
            .iter()
            .filter(|h| h.picked)
            .map(|h| h.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let candidates: Vec<String> = if self.multi {
            if ru {
                vec![
                    format!(
                        "Метки {n} · отмечено: {marked} · Tab отметить · Enter применить · Esc"
                    ),
                    "Tab отметить · Enter применить · Esc".into(),
                    "Enter · Esc".into(),
                    "Esc".into(),
                ]
            } else {
                vec![
                    format!("Hints {n} · marked: {marked} · Tab mark · Enter apply · Esc"),
                    "Tab mark · Enter apply · Esc".into(),
                    "Enter · Esc".into(),
                    "Esc".into(),
                ]
            }
        } else if ru {
            vec![
                format!(
                    "Метки {n} · Карман · Shift цитата · Tab выбор · Alt открыть · Enter · Esc"
                ),
                "Карман · Shift цитата · Tab выбор · Alt открыть · Enter · Esc".into(),
                "Карман · Shift цитата · Alt открыть · Enter · Esc".into(),
                "Alt открыть · Enter · Esc".into(),
                "Enter · Esc".into(),
                "Esc".into(),
            ]
        } else {
            vec![
                format!("Hints {n} · Pocket · Shift quote · Tab mark · Alt open · Enter · Esc"),
                "Pocket · Shift quote · Tab mark · Alt open · Enter · Esc".into(),
                "Pocket · Shift quote · Alt open · Enter · Esc".into(),
                "Alt open · Enter · Esc".into(),
                "Enter · Esc".into(),
                "Esc".into(),
            ]
        };
        candidates
            .iter()
            .find(|s| s.width() <= max_cols)
            .cloned()
            .unwrap_or_else(|| candidates.last().cloned().unwrap_or_default())
    }
    pub fn footer_line(&self, switch: &str, max_cols: usize, ru: bool) -> String {
        let tail = self.status_line(ru);
        let body = if let Some(hit) = self.hits.get(self.active) {
            format!(
                "[{}] {} · {tail}",
                hit.label,
                hit.raw.lines().next().unwrap_or_default()
            )
        } else {
            tail
        };
        let full = if switch.is_empty() {
            body
        } else {
            format!("{switch} · {body}")
        };
        if full.width() <= max_cols {
            return full;
        }
        let mut out = String::new();
        let mut left = max_cols.saturating_sub(1);
        for ch in full.chars() {
            let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if w > left {
                break;
            }
            left -= w;
            out.push(ch);
        }
        out.push('…');
        out
    }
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
            // Non-link selections are available only in hint mode, never Tab navigation.
            if all {
                let lines: Vec<String> = grid
                    .rows
                    .iter()
                    .take(rect.height.saturating_sub(1) as usize)
                    .map(|row| {
                        let mut line = String::new();
                        for c in row
                            .cells
                            .iter()
                            .take(rect.width.into())
                            .filter(|c| !c.continuation)
                        {
                            line.push_str(if c.text.is_empty() { " " } else { &c.text });
                        }
                        line.truncate(line.trim_end().len());
                        line
                    })
                    .collect();
                for (y, line) in lines.iter().enumerate() {
                    let mut add = |prefix: &str, raw: String| {
                        let x = rect.x + prefix.width() as u16;
                        let y = rect.y + 1 + y as u16;
                        if !raw.is_empty() && !v.iter().any(|h| h.x == x && h.y == y) {
                            v.push(Hit {
                                target: self.target(id),
                                slot,
                                raw,
                                x,
                                y,
                                label: String::new(),
                                picked: false,
                            });
                        }
                    };
                    if let Some((before, rest)) = line.split_once("Bash(")
                        && let Some((cmd, _)) = rest.rsplit_once(')')
                    {
                        add(&format!("{before}Bash("), cmd.into());
                    }
                    if let Some((before, rest)) = line.split_once("Commit ")
                        && let Some(hash) = rest.split_whitespace().next()
                        && (7..=40).contains(&hash.len())
                        && hash.bytes().all(|c| c.is_ascii_hexdigit())
                    {
                        add(&format!("{before}Commit "), hash.into());
                    }
                    let start = line.trim_start();
                    let answer = start.starts_with(['●', '*'])
                        && start.chars().nth(1) == Some(' ')
                        && !start.contains("Bash(")
                        && !start.contains(" Update ");
                    if answer || start.starts_with("---- ") && start.ends_with(" ----") {
                        let text = if answer {
                            start.split_once(' ').unwrap().1
                        } else {
                            start
                        };
                        let prefix = &line[..line.len() - text.len()];
                        let indent = " ".repeat(prefix.width());
                        let mut raw = text.to_owned();
                        for next in lines[y + 1..]
                            .iter()
                            .map_while(|r| r.strip_prefix(&indent))
                            .take_while(|r| !r.is_empty() && !r.starts_with('●'))
                        {
                            raw.push('\n');
                            raw.push_str(next);
                        }
                        if raw.contains('\n') {
                            add(prefix, raw);
                        }
                    }
                }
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
    pub fn paint_hints(&self, buf: &mut Buffer, area: Rect, style: Style) {
        self.paint_badges(buf, area, style, None);
    }
    pub fn draw_hint_overlay(&self, buf: &mut Buffer, area: Rect, t: &Theme) {
        self.paint_badges(buf, area, t.section_badge(Role::Iris), Some(t));
    }
    pub fn draw_hint_status(&self, buf: &mut Buffer, area: Rect, t: &Theme) {
        let Some(h) = &self.hints else { return };
        if area.is_empty() {
            return;
        }
        let title = if self.ru { " Метки " } else { " Hints " };
        let range = format!(
            " {}–{}",
            h.hits.first().map_or("", |x| &x.label),
            h.hits.last().map_or("", |x| &x.label)
        );
        let full = if self.ru {
            format!(
                "{range} — взять в Карман · Shift+буква — в сообщение · Tab — отметить ещё · Enter — готово · Esc"
            )
        } else {
            format!(
                "{range} to Pocket · Shift+letter to message · Tab mark more · Enter done · Esc"
            )
        };
        let body = match (self.ru, area.width >= 96, h.multi) {
            (_, true, true) => full.as_str(),
            (true, true, false) => {
                " Буква — в Карман · Shift+буква — в сообщение · Tab — отметить · Enter — готово · Esc"
            }
            (false, true, false) => {
                " Letter to Pocket · Shift+letter to Message · Tab mark · Enter done · Esc"
            }
            (true, _, true) => " Tab отметить · Enter применить · Esc",
            (false, _, true) => " Tab mark · Enter apply · Esc",
            (true, _, _) => " Карман · Shift цитата · Tab выбор · Enter · Esc",
            _ => " Pocket · Shift quote · Tab mark · Enter · Esc",
        };
        buf.set_string(
            area.x,
            area.y,
            " ".repeat(area.width.into()),
            Style::reset().patch(t.section_tint(Role::Iris)),
        );
        let x = buf
            .set_stringn(
                area.x,
                area.y,
                title,
                area.width.into(),
                t.section_badge(Role::Iris),
            )
            .0;
        let body = crate::commands::tree::tui::ui::system::wrap::truncate_tail(
            body,
            (area.right() - x).into(),
            t.tier(),
        );
        buf.set_string(x, area.y, body, t.role_fg(Role::Text));
    }
    fn paint_badges(&self, buf: &mut Buffer, area: Rect, style: Style, theme: Option<&Theme>) {
        let Some(hints) = &self.hints else { return };
        let clip = area.intersection(buf.area);
        if clip.is_empty() {
            return;
        }
        use ratatui_core::style::Modifier;
        let cells = self.layout.geometry();
        // Paint blocks first so a nested path keeps its own badge and colour.
        for multiline in [true, false] {
            for hit in hints
                .hits
                .iter()
                .filter(|h| h.raw.contains('\n') == multiline)
            {
                let Some((_, cell)) = cells.iter().find(|(slot, _)| *slot == hit.slot) else {
                    continue;
                };
                let pane = cell.intersection(clip);
                if hit.x < pane.x || hit.x >= pane.right() {
                    continue;
                }
                let role = if hit.picked {
                    Role::Success
                } else {
                    Role::Iris
                };
                let tint = theme.map_or(Style::default(), |t| t.hint_bg(hit.picked));
                let block_w = hit
                    .raw
                    .lines()
                    .map(|l| l.width())
                    .max()
                    .unwrap_or(0)
                    .min((pane.right() - hit.x) as usize);
                for (y, _) in (hit.y..pane.bottom()).zip(hit.raw.lines()) {
                    if y >= pane.y {
                        let tint = if !hit.picked || y == hit.y {
                            tint.add_modifier(Modifier::UNDERLINED)
                        } else {
                            tint.remove_modifier(Modifier::UNDERLINED)
                        };
                        buf.set_style(Rect::new(hit.x, y, block_w as u16, 1), tint);
                    }
                }
                if pane.contains((hit.x, hit.y).into()) {
                    let badge = theme.map_or(style, |t| t.section_badge(role));
                    buf.set_stringn(
                        hit.x,
                        hit.y,
                        &hit.label,
                        (pane.right() - hit.x).into(),
                        badge,
                    );
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::style::Modifier;
    use vibe_agents::sets::HostQualifiedId;

    fn row_text(buf: &Buffer, x0: u16, width: u16, y: u16) -> String {
        (x0..x0 + width)
            .map(|x| buf[(x, y)].symbol())
            .collect::<String>()
    }

    fn render(term: Terminal) -> (Stage, Buffer, Rect) {
        let mut st = Stage {
            ru: true,
            ..Default::default()
        };
        let area = Rect::new(35, 1, 60, 22);
        st.layout.area = area;
        let id = Id::Agent(HostQualifiedId {
            host: "local".into(),
            id: "one".into(),
        });
        st.sessions.insert(
            id.clone(),
            Session {
                hosted: true,
                terminal: Some(Arc::new(Mutex::new(term))),
                ..Default::default()
            },
        );
        st.order.push(id.clone());
        st.place(id.clone(), 1, false);
        st.layout.rail = false;

        let all = Rect::new(0, 0, 120, 26);
        let mut buf = Buffer::empty(all);
        let body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
        {
            let s = &st.sessions[&id];
            let t = s.terminal.as_ref().unwrap().lock().unwrap();
            s.display.draw(
                &t,
                &mut buf,
                body,
                &pane::Appearance::default(),
                true,
                false,
                true,
            );
        }
        st.hints = Some(Hints {
            hits: st.hits(true),
            ..Default::default()
        });
        st.paint_hints(
            &mut buf,
            all,
            Style::default().add_modifier(Modifier::REVERSED),
        );

        (st, buf, area)
    }
    #[test]
    fn badges_replace_first_cell_without_moving_targets() {
        let mut term = Terminal::new(60, 10, 4);
        term.feed(b"src/main.rs:88:5\r\n    https://example.org/guide");
        let (_, buf, area) = render(term);
        let r0 = row_text(&buf, area.x, area.width, area.y + 1);
        let r1 = row_text(&buf, area.x, area.width, area.y + 2);
        assert!(r0.starts_with("аrc/main.rs:88:5"), "row 0: {r0}");
        assert!(
            r1.starts_with("    бttps://example.org/guide"),
            "row 1: {r1}"
        );
    }

    #[test]
    fn overflow_two_letter_badges_and_status_line_fit_within_120_cols() {
        let mut term = Terminal::new(60, 20, 4);
        for i in 0..18 {
            term.feed(format!("https://a.org/search/{i} https://b.org/{i}\r\n").as_bytes());
        }
        let (mut st, buf, area) = render(term);
        assert!(st.hints.as_ref().unwrap().hits.len() > 29);
        let r0 = row_text(&buf, area.x, area.width, area.y + 1);
        assert!(
            r0.starts_with("ааtps://a.org/search/0 абtps://b.org/0"),
            "overflow row 0: {r0}"
        );

        for (ru, switch) in [(true, "[Пульт] | Агент"), (false, "[Desk] | Agent")] {
            st.ru = ru;
            let hits = st.hits(true);
            st.hints = Some(Hints {
                hits,
                ..Default::default()
            });
            let active = &st.hints.as_ref().unwrap().hits[0];
            let bar = format!(
                "{switch} · [{}] {} · {}",
                active.label,
                active.raw,
                st.status_line()
            );
            assert!(
                bar.width() <= 120,
                "ru={ru} width={} bar={bar}",
                bar.width()
            );
            assert!(bar.contains(if ru { "Alt открыть" } else { "Alt open" }));
            assert!(bar.contains("Esc"));
        }
    }
}
