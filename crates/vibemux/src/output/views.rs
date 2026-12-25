use super::in_server_host::Pending;
use crate::{
    input::{KeyCode as K, KeyEvent, ShellAction as A},
    services::{sessions::WelcomeBack, settings::VibemuxSettings},
    shell::{
        host::Display,
        nav::{desktops, search, switcher, windows},
        workflows::{grid_editor, grids_gallery as grids, sessions, settings, slot_picker},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use vibe_mux::{
    model::Window,
    protocol::*,
    wm::{self, FrameProjection},
};
use vibe_tui_kit::{UiLang, widgets::RibbonMode};
mod surface;
pub(crate) use surface::panes;
mod overlays;
#[derive(Default)]
pub(crate) struct Views {
    page: &'static str,
    pub tab: char,
    picker: sessions::SessionPicker,
    search: search::Search,
    query: String,
    windows: windows::AllWindows,
    desktops: desktops::AllDesktops,
    gallery: Option<grids::Gallery>,
    editor: Option<grid_editor::Editor>,
    preferences: Option<VibemuxSettings>,
    settings: Option<settings::Settings>,
    minimized: Vec<u64>,
    float: Option<u64>,
    change: Option<A>,
    cycle: usize,
}
impl Views {
    pub fn modal(&self) -> bool {
        !self.page.is_empty()
    }
    pub fn close(&mut self) {
        self.page = "";
        self.query.clear();
        self.cycle = 0;
    }
    pub fn open(&mut self, opening: Option<&str>) {
        if let Some(mode) = opening {
            self.page = match mode {
                "sessions" => "sessions",
                "welcome" => "welcome",
                _ => "",
            }
        }
    }
    pub fn action(&mut self, a: A, out: &mut Pending) {
        use A::*;
        let cmd = match a {
            Detach => {
                out.detach = true;
                return;
            }
            RibbonTab(t) => {
                self.tab = t;
                return;
            }
            Minimize(_) | RestoreLastMinimized | ToggleFloating(_) => {
                self.change = Some(a);
                return;
            }
            PreviousDesktop | RibbonAction("previous-desktop") => "previous-window",
            NextDesktop | RibbonAction("next-desktop") => "next-window",
            SelectDesktop(i) => {
                out.script = Some(format!("select-window -t :{i}"));
                return;
            }
            NewWindow | RibbonAction("new-window" | "new-desktop") => "new-window",
            CloseWindow(_) | RibbonAction("close-desktop" | "close-window") => "kill-window",
            SplitHorizontal => "split-window -h",
            SplitVertical => "split-window -v",
            KillPane => "kill-pane",
            ZoomPane => "resize-pane -Z",
            LastPane => "last-pane",
            NextPane => "select-pane -t :.+",
            SwapNextPane => "swap-pane -D",
            SwapPreviousPane => "swap-pane -U",
            other => {
                self.page = match other {
                    Sessions | RibbonAction("sessions") => "sessions",
                    MissionControl | RibbonAction("mission-control") => "desktops",
                    Expose | RibbonAction("expose") => "windows",
                    Switcher | RibbonAction("switcher") => "switcher",
                    GridPicker | RibbonAction("grid-picker") => "grids",
                    RibbonAction("settings") => "settings",
                    DisplayPanes => "slots",
                    SearchEverywhere | Help | RibbonAction("help") => "search",
                    _ => "",
                };
                return;
            }
        };
        out.script = Some(cmd.into());
    }
    pub fn intention(&mut self, w: &Window) -> wm::ArrangementIntention {
        let mut layout = w.intention.clone();
        let id = w.active_pane.0;
        match self.change.take() {
            Some(A::Minimize(_)) => self.minimized.push(id),
            Some(A::RestoreLastMinimized) => {
                self.minimized.pop();
            }
            Some(A::ToggleFloating(_)) => self.float = (self.float != Some(id)).then_some(id),
            _ => (),
        }
        for &p in &self.minimized {
            layout.minimize(p);
        }
        if self.float == Some(id) {
            let s = w.sizing().size();
            let r = wm::Rect::new(0, 0, s.cols, s.rows);
            layout.floating_overlay = Some(wm::FloatingEntry {
                id,
                anchor: wm::floating::FloatingAnchor::nearest(
                    wm::Rect::new(s.cols / 8, s.rows / 8, s.cols / 2, s.rows / 2),
                    r,
                ),
            });
        }
        layout
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        d: Display,
        m: &ModelSnapshot,
        sid: SessionId,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        projection: &FrameProjection,
    ) {
        if !self.modal() {
            return;
        }
        let code = key.map(|k| k.code);
        if code == Some(K::Esc) {
            self.close();
            return;
        }
        let s = &m.sessions[&sid];
        let w = &m.windows[&s.active_window.unwrap()];
        let v = desktops::View {
            width: d.width,
            height: d.height,
            lang: d.lang,
            tier: d.tier,
        };
        let area = b.area;
        match self.page {
            "welcome" => {
                if key.is_some() {
                    self.close();
                    return;
                }
                sessions::ReturnCard {
                    history: &WelcomeBack {
                        total_exits: 0,
                        recent_exits: vec![],
                        resize_adapted: false,
                    },
                    size: w.sizing().size(),
                    session: &s.name,
                    away: "",
                    events: &[],
                    lang: d.lang,
                    tier: d.tier,
                }
                .render(area, b);
            }
            "sessions" => {
                let details: Vec<Vec<_>> = m
                    .sessions
                    .values()
                    .map(|session| {
                        session
                            .links
                            .iter()
                            .map(|l| {
                                let w = &m.windows[&l.window];
                                sessions::Desktop {
                                    name: &w.name,
                                    size: w.sizing().size(),
                                    windows: &[],
                                }
                            })
                            .collect()
                    })
                    .collect();
                let rows: Vec<_> = m
                    .sessions
                    .iter()
                    .zip(&details)
                    .map(|((&id, x), desktops)| sessions::Running {
                        id,
                        name: &x.name,
                        path: "",
                        desktops,
                        clients: &[],
                        detached_since: "",
                        activity: "",
                    })
                    .collect();
                if let Some(intent) = code.and_then(|k| self.picker.key(k, &rows)) {
                    out.script = Some(match intent {
                        sessions::SessionIntent::Attach { id, view_only } => format!(
                            "switch-client {} -t {id}",
                            if view_only { "-r" } else { "" }
                        ),
                        sessions::SessionIntent::New => "new-session".into(),
                    });
                    self.close();
                    return;
                }
                self.picker.render(&rows, d.lang, d.tier, area, b);
            }
            "search" => {
                let mut items: Vec<_> = s
                    .links
                    .iter()
                    .map(|l| search::Item {
                        name: m.windows[&l.window].name.clone(),
                        preview: l.window.to_string(),
                        intent: search::Intent::Window(l.window),
                    })
                    .collect();
                for (title, a) in [
                    ("Sessions", A::Sessions),
                    ("Grids", A::GridPicker),
                    ("Settings", A::RibbonAction("settings")),
                    ("New window", A::NewWindow),
                ] {
                    items.push(search::Item {
                        name: title.into(),
                        preview: String::new(),
                        intent: search::Intent::Command(a),
                    })
                }
                match code {
                    Some(K::Up) => self.search.step(-1),
                    Some(K::Down) => self.search.step(1),
                    Some(K::Tab) => {
                        self.search.tab();
                        self.search.refresh(&items, d.lang)
                    }
                    Some(K::Enter) => {
                        let intent = self.search.activate();
                        self.close();
                        match intent {
                            Some(search::Intent::Window(id)) => {
                                out.script = Some(format!("select-window -t {id}"))
                            }
                            Some(search::Intent::Command(a)) => self.action(a, out),
                            _ => (),
                        }
                        return;
                    }
                    Some(c) => {
                        match c {
                            K::Char(c) => self.query.push(c),
                            K::Backspace => {
                                self.query.pop();
                            }
                            _ => (),
                        }
                        self.search
                            .set(search::Scope::All, &self.query, &items, d.lang);
                    }
                    None => self.search.refresh(&items, d.lang),
                }
                *b = self.search.compose(b.clone(), d.tier, d.lang);
            }
            "windows" | "desktops" | "switcher" => self.navigation(m, sid, v, b, key, out),
            "slots" => {
                let slots: Vec<_> = projection
                    .tiles
                    .iter()
                    .map(|t| {
                        let r = t.rect();
                        Rect::new(r.x, r.y, r.width, r.height)
                    })
                    .collect();
                slot_picker::SlotPicker {
                    slots: &slots,
                    russian: d.lang == UiLang::Ru,
                }
                .overlay(b, d.tier);
                if let Some(K::Char(c)) = code
                    && let Some(n) = c.to_digit(10)
                    && let Some(tile) = projection.tiles.get(n.wrapping_sub(1) as usize)
                {
                    out.script = Some(format!("select-pane -t %{}", tile.ids()[0]));
                    self.close();
                }
            }
            "settings" => {
                let page = self.settings.get_or_insert_with(|| {
                    settings::Settings::new(
                        settings::Preview {
                            ribbon: RibbonMode::AutoHide,
                            dock: settings::DockMode::Always,
                            leader: crate::input::LeaderKey::CtrlB,
                            reduce_motion: false,
                            tier: d.tier,
                            mouse: true,
                            slim: true,
                            broadcast: false,
                            theme: settings::Appearance::System,
                        },
                        vibe_tui_kit::collision::Terminal {
                            macos: cfg!(target_os = "macos"),
                            konsole: false,
                        },
                    )
                });
                if let Some(k) = key {
                    page.receipt(k);
                }
                page.page(d.lang, "", &[], area, b);
            }
            _ => self.grids(d, b, key, out, &w.name),
        }
    }
}
