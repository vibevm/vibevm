#![deny(unsafe_code)]
use crate::compositor::{Compositor, CompositorLayer, LayerSurface, blit_grid};
use crate::shell::desktop::chrome::program;
use std::collections::BTreeMap;
use vibe_tui_kit::theme::palette::{AMBER, GREEN, RED};

struct Preview {
    cells: Buffer,
    status: String,
    badge: Option<String>,
}
fn snapshot(
    v: desktops::View,
    p: &vibe_mux::model::Pane,
    grid: Option<&vibe_mux::term::Grid>,
    elapsed: Option<u64>,
) -> Preview {
    let mut cells = Buffer::empty(Rect::new(0, 0, v.width, v.height.saturating_sub(1)));
    if let Some(g) = grid {
        blit_grid(g, 0, false, &mut cells);
    }
    let l = v.lang;
    let status = if let Some(code) = p.exit_code {
        let msg = format!("{} {code}", l.tr("code", "код"));
        let footer = l.tr("Restart · Dismiss", "Перезапустить · Убрать");
        let used = cells
            .content
            .chunks(v.width.max(1) as usize)
            .rposition(|r| r.iter().any(|c| !c.symbol().trim().is_empty()))
            .map_or(0, |i| i + 1);
        if cells.area.height >= 2 && v.width > 0 {
            let y = (used as u16).min(cells.area.height - 2);
            for (dy, text) in [(0, msg.as_str()), (1, footer)] {
                cells.set_stringn(
                    0,
                    y + dy,
                    format!("{text:width$}", width = v.width as usize),
                    v.width as usize,
                    if code == 0 { GREEN } else { RED },
                );
            }
        }
        msg
    } else if p.bell {
        l.tr("bell", "звонок").into()
    } else if let Some(secs) = elapsed {
        format!("{} {}:{:02}", l.tr("running", "идёт"), secs / 60, secs % 60)
    } else {
        l.tr("running", "идёт").into()
    };
    Preview {
        cells,
        status,
        badge: p.exit_code.filter(|c| *c != 0).map(|c| format!("× {c}")),
    }
}
fn pane_info<'a>(
    m: &'a ModelSnapshot,
    p: &'a vibe_mux::model::Pane,
    s: &vibe_mux::model::Session,
    preview: &'a Preview,
    l: UiLang,
) -> windows::Info<'a> {
    let status = preview.status.as_str();
    let w = &m.windows[&p.window];
    let title = if p.title.is_empty() {
        &w.name
    } else {
        &p.title
    };
    let mark = if let Some(badge) = preview.badge.as_deref() {
        Some((badge, RED))
    } else if p.bell {
        Some(("!", RED))
    } else if p.activity {
        Some(("●", AMBER))
    } else {
        None
    };
    let layout = match &w.intention.desktop {
        wm::DesktopIntention::Grid(g) => g.name.as_str(),
        wm::DesktopIntention::Tiled(_) => l.tr("Tiled", "Плитки"),
        _ => l.tr("Floating", "Плавающие"),
    };
    windows::Info {
        icon: program(title),
        path: p.cwd.to_str().unwrap_or_default(),
        status,
        desktop: s
            .links
            .iter()
            .position(|a| a.window == p.window)
            .map(|i| (i + 1, w.name.as_str())),
        layout: Some(layout),
        desktop_mark: mark,
        mark,
    }
}
use super::*;
impl Views {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn navigation(
        &mut self,
        m: &ModelSnapshot,
        sid: SessionId,
        v: desktops::View,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        surfaces: &vibe_mux::server::Surfaces,
    ) {
        use windows::NavIntent::*;
        let s = &m.sessions[&sid];
        let all = self.page == "desktops";
        let mut sessions: Vec<_> = m
            .sessions
            .iter()
            .filter(|(id, _)| all || **id == sid)
            .collect();
        sessions.sort_by_key(|(id, _)| **id != sid);
        let previews: BTreeMap<_, _> = m
            .panes
            .iter()
            .filter(|(_, p)| {
                sessions
                    .iter()
                    .any(|(_, s)| s.links.iter().any(|a| a.window == p.window))
            })
            .map(|(&id, p)| {
                (
                    id,
                    snapshot(
                        v,
                        p,
                        surfaces.get(&id).map(|g| &**g),
                        self.history.running.get(&id).copied(),
                    ),
                )
            })
            .collect();
        let details = |id: WindowId| {
            let pid = PaneId(id.0);
            let p = &m.panes[&pid];
            let session = sessions
                .iter()
                .find(|(_, s)| s.links.iter().any(|a| a.window == p.window))
                .unwrap()
                .1;
            pane_info(m, p, session, &previews[&pid], v.lang)
        };
        let groups: BTreeMap<_, Vec<_>> = m
            .windows
            .iter()
            .map(|(&wid, w)| {
                let mut items: Vec<_> = previews
                    .iter()
                    .filter(|(id, _)| m.panes[id].window == wid)
                    .map(|(id, preview)| {
                        let p = &m.panes[id];
                        windows::WindowCard {
                            id: WindowId(id.0),
                            title: if p.title.is_empty() {
                                &w.name
                            } else {
                                &p.title
                            },
                            minimized: p.minimized,
                            snapshot: &preview.cells,
                        }
                    })
                    .collect();
                items.sort_by_key(|c| c.id.0 != w.active_pane.0);
                (wid, items)
            })
            .collect();
        let mut cards: Vec<_> = s
            .links
            .iter()
            .flat_map(|a| groups[&a.window].iter().copied())
            .collect();
        cards.sort_by_key(|c| Some(m.panes[&PaneId(c.id.0)].window) != s.active_window);
        let compositor = Compositor::new(v.tier);
        let (intent, layer) = match self.page {
            "windows" => {
                let intent = key.and_then(|k| self.windows.key(v, &cards, k));
                (intent, self.windows.render_with(v, &cards, &details))
            }
            "desktops" => {
                let d = Display {
                    width: v.width,
                    height: v.height,
                    lang: v.lang,
                    tier: v.tier,
                };
                let snapshots: BTreeMap<_, _> = m
                    .windows
                    .iter()
                    .map(|(&id, w)| {
                        let projection = wm::project(
                            &w.intention,
                            Size {
                                cols: v.width,
                                rows: v.height,
                            },
                            wm::ExclusiveZones {
                                top: 1,
                                ..Default::default()
                            },
                            w.active_pane.0,
                            wm::DEFAULT_MIN_TILE,
                        );
                        (
                            id,
                            desktops::work_snapshot(&panes(
                                d,
                                m,
                                w,
                                surfaces,
                                &projection,
                                &compositor,
                                &[],
                                None,
                                self.local.viewport(
                                    w.active_pane,
                                    &m.sessions
                                        .values()
                                        .find(|session| {
                                            session.links.iter().any(|link| link.window == id)
                                        })
                                        .unwrap_or(s)
                                        .options,
                                ),
                            )),
                        )
                    })
                    .collect();
                let desks: Vec<Vec<_>> = sessions
                    .iter()
                    .map(|(_, s)| {
                        s.links
                            .iter()
                            .map(|a| desktops::Desktop {
                                title: &m.windows[&a.window].name,
                                snapshot: &snapshots[&a.window],
                                windows: &groups[&a.window],
                            })
                            .collect()
                    })
                    .collect();
                let rows: Vec<_> = sessions
                    .iter()
                    .zip(&desks)
                    .map(|((id, s), desks)| desktops::Session {
                        id: **id,
                        name: &s.name,
                        desktops: desks,
                    })
                    .collect();
                (
                    key.and_then(|k| self.desktops.key(v, &rows, k)),
                    self.desktops.render_with(v, &rows, &details),
                )
            }
            _ => {
                match key.map(|k| k.code) {
                    Some(K::Char(c)) if !c.is_control() => self.query.push(c),
                    Some(K::Backspace) => {
                        self.query.pop();
                    }
                    _ => (),
                }
                let mut view =
                    switcher::Switcher::new(&cards, false).matching(&s.options, &self.query);
                for _ in 0..self.cycle {
                    view.key(KeyEvent::from(K::Tab));
                }
                let n = cards.len().max(1);
                if let Some(k) = key {
                    match k.code {
                        K::Tab if k.modifiers.contains(crate::input::KeyModifiers::SHIFT) => {
                            self.cycle = (self.cycle + n - 1) % n
                        }
                        K::Left | K::BackTab => self.cycle = (self.cycle + n - 1) % n,
                        K::Tab | K::Right => self.cycle = (self.cycle + 1) % n,
                        _ => (),
                    }
                }
                (
                    key.and_then(|k| view.key(k)),
                    view.render_with(v, b, &details),
                )
            }
        };
        if let Some(i) = intent {
            if matches!(i, ScopeAll(_)) {
                *b = layer.cells;
                return;
            }
            self.close();
            let activate = |id: SessionId, w: WindowId| {
                if id == sid {
                    format!("select-window -t {w}")
                } else {
                    format!("switch-client -t {id} ; select-window -t {w}")
                }
            };
            out.script = match i {
                Activate { window, restore } => {
                    let pane = PaneId(window.0);
                    let w = m.panes[&pane].window;
                    let id = *sessions
                        .iter()
                        .find(|(_, s)| s.links.iter().any(|a| a.window == w))
                        .unwrap()
                        .0;
                    let mut script = activate(id, w);
                    if restore {
                        script += &format!(" ; restore-window -t {pane}");
                    }
                    Some(format!("{script} ; select-pane -t {pane}"))
                }
                Desktop(id, index) => m.sessions[&id]
                    .links
                    .get(index)
                    .map(|a| activate(id, a.window)),
                Session(id) => Some(format!("switch-client -t {id}")),
                NewDesktop(id) => Some(format!("new-window -t {id}:")),
                Search => {
                    self.page = "search";
                    None
                }
                _ => None,
            };
        } else if layer.opacity_dim {
            let base = LayerSurface {
                id: 0,
                rect: b.area,
                cells: std::mem::replace(b, Buffer::empty(Rect::default())),
                layer: CompositorLayer::Background,
                exclusive_zone: Default::default(),
                opacity_dim: false,
            };
            *b = compositor.compose(v.width, v.height, &[], &[base, layer]);
        } else {
            *b = layer.cells;
        }
    }
    pub(super) fn grids(
        &mut self,
        d: Display,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        name: &str,
        targets: &[PaneId],
    ) {
        if self.preferences.is_none() {
            self.load_path(d, self.config.path.clone());
        }
        let prefs = self.preferences.as_mut().unwrap();
        let gallery = self
            .gallery
            .get_or_insert_with(|| grids::Gallery::load(prefs));
        let mut changed = false;
        if self.page == "editor"
            && let Some(editor) = &mut self.editor
        {
            if let Some(effect) = key.and_then(|k| editor.key(k)) {
                match effect {
                    grid_editor::Effect::Save(layout) => {
                        if layout.save(prefs).is_ok() {
                            *gallery = grids::Gallery::load(prefs);
                            changed = true;
                        }
                        self.page = "grids";
                    }
                    grid_editor::Effect::Cancel => self.page = "grids",
                    grid_editor::Effect::Preview(_) => self.page = "slots",
                }
            }
            editor.render(b, d.tier);
        } else {
            if let Some(action) = key.and_then(|k| gallery.key(k.code)) {
                use grids::Action::*;
                match action {
                    Apply(spec) => {
                        out.script = spec
                            .to_vmx1()
                            .map(|s| format!("select-layout '{}'", s.replace('\'', "'\\''")));
                        launch::grid_commands(prefs, &spec, targets, out);
                        self.close();
                        return;
                    }
                    Edit(layout) => {
                        self.editor = grid_editor::Editor::new(layout);
                        self.page = "editor";
                    }
                    New => {
                        let mut layout = gallery.grids[gallery.selected].clone();
                        layout.spec.name = "New".into();
                        layout.spec.id = "new".into();
                        self.editor = grid_editor::Editor::new(layout);
                        self.page = "editor";
                    }
                    Back => {
                        self.close();
                        return;
                    }
                    Delete(id) => {
                        if prefs.remove_grid(&id).is_ok() {
                            *gallery = grids::Gallery::load(prefs);
                            changed = true;
                        }
                    }
                    Default(_) => (),
                }
            }
            gallery.render(b, d.tier, 1, name);
            if gallery.query.is_none() {
                self.grid_trust(d, b, key);
            }
        }
        if changed && self.persist_preferences().is_err() {
            self.config.error = true;
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::shell::desktop::slim_bar;
    use vibe_mux::{
        model::{MuxState, Pane, WindowLink},
        server::Surfaces,
        term::Terminal,
        wm::{ArrangementIntention, DesktopIntention, split::SplitNode},
    };
    use vibe_tui_kit::UiTier;
    const D: Display = Display {
        width: 120,
        height: 36,
        lang: UiLang::Ru,
        tier: UiTier::T3,
    };
    pub(in crate::output::views) fn sample() -> (MuxState, Surfaces) {
        let mut m = MuxState::default();
        let sid = SessionId(1);
        m.create_session(sid, "app".into(), true);
        m.create_session(SessionId(2), "infra".into(), true);
        for i in 1..=2 {
            m.attach(
                ClientId(i),
                sid,
                ClientCapabilities {
                    size: TermSize {
                        cols: 120,
                        rows: 36,
                        xpixel: 0,
                        ypixel: 0,
                    },
                    tier_t3: true,
                    read_only: false,
                    ignore_size: false,
                    is_ui_client: true,
                    label: format!("tty{i}"),
                },
            );
        }
        let mut surfaces = Surfaces::new();
        let s = m.sessions.get_mut(&sid).unwrap();
        s.active_window = Some(WindowId(1));
        for (i, title) in [
            (1, "nvim"),
            (2, "cargo test"),
            (3, "tail -f"),
            (4, "notes.md"),
        ] {
            let wid = WindowId(i.min(3));
            let mut p = Pane::new(wid);
            p.title = title.into();
            p.cwd = "~/src".into();
            p.activity = i != 2;
            p.bell = i == 3;
            p.exit_code = (i == 2).then_some(101);
            m.panes.insert(PaneId(i), p);
            let mut t = Terminal::new(32, 10, 0);
            t.feed(format!("content{i}").as_bytes());
            surfaces.insert(PaneId(i), std::sync::Arc::new(t.grid().clone()));
            if i < 4 {
                let mut tree = SplitNode::Leaf(i);
                if i == 3 {
                    tree.hsplit(3, 4);
                }
                s.links.push(WindowLink {
                    index: i as _,
                    window: wid,
                });
                m.windows.insert(
                    wid,
                    Window::new(
                        format!("desk{i}"),
                        ArrangementIntention::new(DesktopIntention::Tiled(tree)),
                        PaneId(i),
                        &s.options,
                    ),
                );
            }
        }
        (m, surfaces)
    }
    fn text(b: &Buffer) -> String {
        b.content.iter().map(|c| c.symbol()).collect()
    }
    #[test]
    fn navigation_content_scrim_and_tabs() {
        let (m, surfaces) = sample();
        let m = m.snapshot();
        let v = desktops::View {
            width: 120,
            height: 36,
            lang: D.lang,
            tier: D.tier,
        };
        for page in ["windows", "desktops", "switcher"] {
            let mut views = Views {
                page,
                ..Default::default()
            };
            let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
            b.set_string(0, 0, "Ctrl+B — меню", vibe_tui_kit::theme::palette::TXT);
            let before = b[(0, 0)].clone();
            views.navigation(
                &m,
                SessionId(1),
                v,
                &mut b,
                None,
                &mut Pending::default(),
                &surfaces,
            );
            let t = text(&b);
            match page {
                "windows" => {
                    assert!(!t.contains("Ctrl+B — меню"));
                    assert!(
                        t.contains("content1") && t.contains("content2") && t.contains("код 101")
                    );
                }
                "desktops" => assert!(t.contains("app") && t.contains("infra")),
                _ => {
                    assert_eq!(b[(0, 0)].symbol(), before.symbol());
                    assert_ne!(b[(0, 0)].fg, before.fg);
                    assert_eq!(b[(14, 9)].symbol(), "╭");
                    for s in ["◆", "▸", "≡", "✎", "~/src", "код 101"] {
                        assert!(t.contains(s), "{s}");
                    }
                }
            }
        }
    }
    #[test]
    fn clients_and_attention() {
        let (m, _) = sample();
        let bar = slim_bar::render(
            D,
            &m.snapshot(),
            slim_bar::Context {
                session: SessionId(1),
                client: ClientId(1),
                time: "12:00",
            },
        );
        let t = text(&bar.cells);
        for s in ["2 клиента", "●", "!", "× 1"] {
            assert!(t.contains(s), "{t}");
        }
    }
}
