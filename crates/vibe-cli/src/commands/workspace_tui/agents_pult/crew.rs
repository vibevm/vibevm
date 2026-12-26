#![deny(unsafe_code)]
use super::super::agents_stage::{Stage, layout::Preset};
use super::*;
use crate::commands::tree::tui::ui::system::panel::{ChromePanelSpec, Panel};
use ratatui_core::text::Line;
use serde_json::{Value, json};
use vibe_agents::orchestration::{Actor, Engine};
#[derive(Default)]
pub struct Crew {
    pub open: bool,
    pub snapshot: Value,
    pub grid: bool,
    viewer: Option<SetMember>,
    cursor: usize,
    zoom: bool,
    team: bool,
}
impl Crew {
    pub fn reset(&mut self) {
        self.snapshot = Value::Null;
        self.viewer = None;
    }
    pub fn refresh(&mut self, e: &Engine, st: &Stage, selected: Option<SetMember>) {
        let Some(id) = selected.or_else(|| st.layout.current().cloned()) else {
            self.reset();
            return;
        };
        let session = st
            .sessions
            .get(&id)
            .map(|s| s.session_id.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&id.key().id);
        let actor = Actor {
            session,
            person: false,
        };
        self.snapshot = e.call(actor, "crew", &json!({})).unwrap_or_default();
        self.viewer = Some(id);
    }
    fn members(&self) -> Vec<&str> {
        self.snapshot["managing"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["active"] != false)
            .filter_map(|v| v["party"].as_str())
            .take(9)
            .collect()
    }
    pub(super) fn draw(&self, p: &mut Paint, a: Rect) {
        if !self.open || a.width < 36 || a.height < 12 {
            return;
        }
        let l = p.lang;
        let t = p.theme;
        let width = if self.team { a.width } else { a.width.min(54) };
        let area = Rect::new(a.right() - width, a.y, width, a.height);
        p.clear(area);
        let panel = |b: &mut Buffer, r: Rect, title: &str, focused: bool| {
            Panel::paint_chrome(
                r,
                ChromePanelSpec {
                    left_title: Line::styled(format!(" {title} "), t.role_fg_bold(Role::Iris)),
                    right_title: None,
                    bottom_right: None,
                    border_style: t.role_fg(if focused { Role::Iris } else { Role::Muted }),
                    bg: t.base(),
                    rounded: true,
                    focused,
                    inset_x: 1,
                },
                t,
                b,
            )
            .inner
        };
        let side = if self.team { width.min(36) } else { width };
        let a = panel(
            p.buf,
            Rect {
                width: side,
                ..area
            },
            l.tr("Inspector ▸ Connections", "Инспектор ▸ Связи"),
            true,
        );
        if self.snapshot["known"] != true {
            p.line(
                a,
                1,
                l.tr(
                    "Connections are currently unknown",
                    "Связи сейчас неизвестны",
                ),
                t.dim(),
            )
        } else {
            for (i, (key, label)) in [
                ("managed_by", l.tr("Managed by", "Управляется")),
                ("managing", l.tr("Managing", "Управляет")),
                ("talking_with", l.tr("Talking with", "Общается с")),
            ]
            .iter()
            .enumerate()
            {
                let y = 1 + i * 6;
                p.line(a, y, label, t.role_fg_bold(Role::Gold));
                for (j, v) in self.snapshot[*key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(4)
                    .enumerate()
                {
                    p.line(a, y + 1 + j, v["party"].as_str().unwrap_or("—"), t.text())
                }
            }
        }
        p.line(
            a,
            a.height.saturating_sub(3) as usize,
            l.tr("T Show team", "Т Показать команду"),
            t.role_fg(Role::Iris),
        );
        p.line(
            a,
            a.height.saturating_sub(2) as usize,
            l.tr("Ctrl+Z zoom · Esc", "Ctrl+Z масштаб · Esc"),
            t.dim(),
        );
        if !self.team || width <= side + 12 {
            return;
        }
        let body = Rect::new(area.x + side, area.y, width - side, area.height);
        let grid = panel(
            p.buf,
            body,
            if self.grid {
                l.tr("Grid 3×3", "Сетка 3×3")
            } else {
                l.tr("Main", "Главный")
            },
            true,
        );
        for (i, name) in self.members().iter().enumerate() {
            if self.zoom && self.cursor != i {
                continue;
            }
            let cell = if self.zoom {
                grid
            } else if self.grid {
                Rect::new(
                    grid.x + i as u16 % 3 * (grid.width / 3),
                    grid.y + i as u16 / 3 * (grid.height / 3),
                    grid.width / 3,
                    grid.height / 3,
                )
            } else if i == 0 {
                Rect {
                    width: grid.width * 2 / 3,
                    ..grid
                }
            } else if i <= 3 {
                Rect::new(
                    grid.x + grid.width * 2 / 3,
                    grid.y + (i as u16 - 1) * (grid.height / 3),
                    grid.width / 3,
                    grid.height / 3,
                )
            } else {
                break;
            };
            let cell = panel(p.buf, cell, &(i + 1).to_string(), i == self.cursor);
            p.line(cell, 0, name, t.text());
            if let Some(title) = self.snapshot["managing"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["party"] == *name)
                .and_then(|v| v["task"]["title"].as_str())
            {
                p.line(cell, 2, title, t.dim())
            }
        }
    }
}
impl Pult {
    pub fn crew_key(&mut self, k: KeyEvent) -> bool {
        if self.stage.agent || self.captures() {
            return false;
        }
        let c = &mut self.crew;
        if matches!(k.code, K::Char('i' | 'и' | 'И' | 'I'))
            && !k.modifiers.intersects(M::CONTROL | M::ALT)
        {
            c.open = !c.open;
            return true;
        }
        if !c.open {
            if k.code == K::Char('z')
                && k.modifiers == M::CONTROL
                && self
                    .stage
                    .layout
                    .current()
                    .and_then(|id| self.stage.sessions.get(id))
                    .is_some_and(|s| c.members().contains(&s.session_id.as_str()))
            {
                self.stage.layout.zoom(false);
                return true;
            }
            return false;
        }
        let count = c.members().len().min(if c.grid { 9 } else { 4 });
        match k.code {
            K::Esc => {
                c.open = false;
                c.team = false;
                c.zoom = false
            }
            K::Char('t' | 'T' | 'т' | 'Т') => {
                c.grid = c.team && !c.grid;
                c.team = true;
                c.cursor = 0;
                c.zoom = false
            }
            K::Char('z') if c.team && k.modifiers == M::CONTROL => c.zoom = !c.zoom,
            K::Up | K::Left => c.cursor = c.cursor.saturating_sub(1),
            K::Down | K::Right => c.cursor = (c.cursor + 1).min(count.saturating_sub(1)),
            K::Enter if c.team => {
                c.cursor = c.cursor.min(count.saturating_sub(1));
                let members = c.members();
                let ids = members
                    .iter()
                    .take(count)
                    .filter_map(|name| {
                        self.stage
                            .sessions
                            .iter()
                            .find(|(id, s)| {
                                !s.ended
                                    && (s.session_id == **name || id.key().id == **name)
                                    && c.viewer
                                        .as_ref()
                                        .is_some_and(|viewer| viewer.key().host == id.key().host)
                            })
                            .map(|(id, _)| id.clone())
                    })
                    .collect::<Vec<_>>();
                if ids.len() != count || count == 0 {
                    return true;
                }
                let layout = &mut self.stage.layout;
                let preset = if c.grid {
                    Preset::Grid(3)
                } else {
                    Preset::Main(3)
                };
                if !layout.preset(preset) && !layout.preset(Preset::Focus) {
                    return true;
                }
                if layout.view.preset == Preset::Focus {
                    layout.place(1, ids[c.cursor].clone());
                    layout.focus(1)
                } else {
                    for (i, id) in ids.into_iter().enumerate() {
                        layout.place(i as u32 + 1, id)
                    }
                    layout.focus(c.cursor as u32 + 1)
                }
                self.stage.activated = true;
                c.open = false;
            }
            _ => {}
        }
        true
    }
}
