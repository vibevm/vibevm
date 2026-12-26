#![deny(unsafe_code)]
//! Transient input belongs to one display, never to the shared pane.
use super::*;
use crate::input::KeyModifiers;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use vibe_tui_kit::UiTokens;

#[derive(Default)]
pub struct Local {
    rename: Option<Rename>,
    scroll: BTreeMap<PaneId, Scroll>,
    notice: Option<Instant>,
    command_error: Option<String>,
}
struct Rename {
    target: WindowId,
    name: Vec<char>,
    cursor: usize,
}
#[derive(Default)]
struct Scroll {
    cursor: (u16, u16),
    offset: usize,
    last_history_len: usize,
}
impl Scroll {
    fn sync(&mut self, len: usize) {
        if self.offset > 0 {
            // Reflow can pull history back into the live grid before output
            // pushes it out again. Preserve the first visible history row.
            let first = self.last_history_len.saturating_sub(self.offset);
            self.offset = len.checked_sub(first).unwrap_or(len);
        }
        self.last_history_len = len;
    }
}
impl Local {
    pub fn command_error(&mut self, error: String) {
        self.notice = Some(Instant::now() + Duration::from_secs(3));
        self.command_error = Some(error.replace(char::is_control, " "));
    }
    pub fn blocked(&mut self) {
        self.command_error = None;
        self.notice = Some(Instant::now() + Duration::from_secs(2));
    }
    pub fn rename(&mut self, target: WindowId, name: &str) {
        self.rename = Some(Rename {
            target,
            name: name.chars().collect(),
            cursor: name.chars().count(),
        });
    }
    pub fn enter(&mut self, pane: PaneId, len: usize) {
        self.scroll.entry(pane).or_default().sync(len);
    }
    pub fn exit(&mut self, pane: PaneId) {
        self.scroll.remove(&pane);
    }
    pub fn offset(&self, pane: PaneId) -> usize {
        self.scroll.get(&pane).map_or(0, |s| s.offset)
    }
    pub fn viewport(&self, pane: PaneId, options: &vibe_mux::model::OptionStore) -> Viewport {
        Viewport {
            offset: self.offset(pane),
            cursor: self.scroll.get(&pane).map(|s| s.cursor),
            border: options.pane_border_status(),
        }
    }
    pub fn update(
        &mut self,
        (m, options, grid): (
            &ModelSnapshot,
            &vibe_mux::model::OptionStore,
            Option<&vibe_mux::term::Grid>,
        ),
        pane: PaneId,
        len: usize,
        page: usize,
        key: &mut Option<KeyEvent>,
        out: &mut Pending,
    ) {
        self.scroll.retain(|p, _| m.panes.contains_key(p));
        if let Some(s) = self.scroll.get_mut(&pane) {
            s.sync(len);
        }
        self.notice = self.notice.filter(|end| *end > Instant::now());
        let Some(k) = *key else { return };
        if self.notice.take().is_some() && k.code == K::Esc {
            *key = None;
            return;
        }
        if let Some(r) = &mut self.rename {
            *key = None;
            match k.code {
                K::Esc => self.rename = None,
                K::Enter => {
                    let name = r.name.iter().collect::<String>().replace('\'', "'\\''");
                    out.script = Some(format!("rename-window -t {} '{name}'", r.target));
                    self.rename = None;
                }
                K::Left => r.cursor = r.cursor.saturating_sub(1),
                K::Right => r.cursor = (r.cursor + 1).min(r.name.len()),
                K::Home => r.cursor = 0,
                K::End => r.cursor = r.name.len(),
                K::Backspace if r.cursor > 0 => {
                    r.cursor -= 1;
                    r.name.remove(r.cursor);
                }
                K::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    r.name.clear();
                    r.cursor = 0;
                }
                K::Char(c) if !c.is_control() && !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    r.name.insert(r.cursor, c);
                    r.cursor += 1;
                }
                _ => (),
            }
            return;
        }
        let wheel = k.modifiers.contains(KeyModifiers::ALT) && matches!(k.code, K::Up | K::Down);
        if wheel && k.code == K::Up {
            self.enter(pane, len);
        }
        if wheel {
            *key = None;
        }
        let Some(s) = self.scroll.get_mut(&pane) else {
            return;
        };
        *key = None;
        if let K::Char(c) = k.code {
            let name = if k.modifiers == KeyModifiers::CONTROL {
                format!("C-{c}")
            } else {
                c.to_string()
            };
            if let Some((dx, dy)) = options.copy_motion(&name) {
                let Some(grid) = grid else { return };
                let cols = grid.rows.first().map_or(0, |row| row.cells.len()) as u16;
                s.cursor.0 = s
                    .cursor
                    .0
                    .saturating_add_signed(dx)
                    .min(cols.saturating_sub(1));
                if dy < 0 && s.cursor.1 == 0 {
                    s.offset = (s.offset + 1).min(len);
                } else if dy > 0 && s.cursor.1 >= (grid.rows.len() as u16).saturating_sub(1) {
                    s.offset = s.offset.saturating_sub(1);
                } else {
                    s.cursor.1 = s.cursor.1.saturating_add_signed(dy);
                }
                return;
            }
        }
        let step = if wheel { 3 } else { 1 };
        match k.code {
            K::Up => s.offset = (s.offset + step).min(len),
            K::Down => s.offset = s.offset.saturating_sub(step),
            K::PageUp => s.offset = (s.offset + page).min(len),
            K::PageDown => s.offset = s.offset.saturating_sub(page),
            K::Home | K::Char('g') => s.offset = len,
            K::End | K::Char('G') => s.offset = 0,
            K::Esc | K::Char('q') => {
                self.scroll.remove(&pane);
            }
            _ => (),
        }
    }
    pub fn paint(&self, d: Display, pane: PaneId, b: &mut Buffer) {
        if b.area.is_empty() {
            return;
        }
        let style = UiTokens::for_tier(d.tier).ribbon;
        let lang = d.lang;
        let text = if self.notice.is_some()
            && let Some(error) = &self.command_error
        {
            format!("{}: {error}", lang.tr("Error", "Ошибка"))
        } else if self.notice.is_some() {
            lang.tr(
                "View only — input is off",
                "Только просмотр — ввод отключён",
            )
            .to_owned()
        } else if let Some(r) = &self.rename {
            let mut name = r.name.clone();
            name.insert(r.cursor, '│');
            format!(
                "{}: {}  {}",
                lang.tr("Rename window", "Переименовать стол"),
                name.iter().collect::<String>(),
                lang.tr("Enter — ok · Esc — cancel", "Enter — ОК · Esc — отмена")
            )
        } else if let Some(s) = self.scroll.get(&pane) {
            format!(
                "[{} +{}/{}]",
                lang.tr("scroll", "прокрутка"),
                s.offset,
                s.last_history_len
            )
        } else {
            return;
        };
        let row = Rect::new(0, d.height - 1, d.width, 1);
        b.set_stringn(
            0,
            row.y,
            " ".repeat(d.width as usize),
            d.width as usize,
            style,
        );
        b.set_stringn(0, row.y, text, d.width as usize, style);
    }
}

#[test]
fn scroll_is_per_display_and_stays_anchored() {
    let pane = PaneId(1);
    let mut viewer = Local::default();
    let live = Local::default();
    viewer.enter(pane, 20);
    let s = viewer.scroll.get_mut(&pane).unwrap();
    s.offset = 4;
    s.sync(19);
    assert_eq!(s.offset, 3);
    s.sync(27);
    assert_eq!(viewer.offset(pane), 11);
    assert_eq!(live.offset(pane), 0);
    assert_eq!(viewer.offset(PaneId(2)), 0);
    viewer.scroll.get_mut(&pane).unwrap().sync(3);
    assert_eq!(viewer.offset(pane), 3);
}

pub(crate) struct Viewport {
    pub offset: usize,
    pub cursor: Option<(u16, u16)>,
    pub border: vibe_mux::model::options::PaneBorderStatus,
}
