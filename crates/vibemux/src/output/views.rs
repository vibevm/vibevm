#![deny(unsafe_code)]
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
#[cfg(test)]
mod c4_frames_a;
#[cfg(test)]
mod c5_frames_a;
#[cfg(test)]
mod s1_acceptance_frames;
mod surface;
pub(crate) use surface::panes;
mod config;
mod filters;
mod history;
mod launch;
mod local;
pub(super) mod options;
mod pointer;
pub(super) use history::History;
mod overlays;
#[derive(Default)]
pub(crate) struct Views {
    page: &'static str,
    pub tab: char,
    pub open_green_menu: bool,
    pub enter_move_table: bool,
    filtering: bool,
    picker: sessions::SessionPicker,
    search: search::Search,
    query: String,
    search_navigated: bool,
    replace_query: bool,
    catalog: Option<crate::services::launcher::LauncherService>,
    launching: bool,
    filter_key: bool,
    pub history: history::DisplayHistory,
    pub config: config::Config,
    windows: windows::AllWindows,
    desktops: desktops::AllDesktops,
    gallery: Option<grids::Gallery>,
    editor: Option<grid_editor::Editor>,
    preferences: Option<VibemuxSettings>,
    settings: Option<settings::Settings>,
    pub local: local::Local,
    pub pointer: pointer::Pointer,
    filter_click: bool,
    cycle: usize,
}
impl Views {
    pub fn modal(&self) -> bool {
        !self.page.is_empty()
    }
    pub fn close(&mut self) {
        self.config.requested_origins = false;
        if let Some(page) = &mut self.settings {
            page.leave_sidebar();
        }
        if self.page == "search" {
            self.search.reset();
            self.search_navigated = false;
            self.replace_query = false;
            self.launching = false;
        }
        self.clear_filter();
        self.page = "";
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
                if matches!(t, 'T' | 'Н') {
                    self.page = "quick";
                }
                return;
            }
            GreenMenu(_) => {
                self.open_green_menu = true;
                return;
            }
            RibbonAction("move-window") => {
                self.enter_move_table = true;
                return;
            }
            RibbonAction("select-desktop") => {
                self.cycle = 0;
                self.page = "desktop-picker";
                return;
            }
            RibbonAction("pin-ribbon") => {
                let target = vibe_tui_kit::widgets::RibbonTarget::Command(0);
                if self.draft().ribbon == RibbonMode::AutoHide {
                    self.setting_click(target);
                }
                self.setting_click(target);
                return;
            }
            RibbonAction("break-pane") => "break-pane",
            RibbonAction("minimize") | Minimize(_) => "minimize-window",
            RestoreLastMinimized => "restore-window",
            RibbonAction("toggle-floating") | ToggleFloating(_) => "toggle-floating",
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
                    RibbonAction("buffers") => "buffers",
                    CommandPrompt => {
                        self.query.clear();
                        "command"
                    }
                    DisplayPanes => "slots",
                    RibbonAction("launch") => {
                        self.launching = true;
                        "search"
                    }
                    SearchEverywhere | Help | RibbonAction("help") => "search",
                    _ => "",
                };
                return;
            }
        };
        out.script = Some(cmd.into());
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        d: Display,
        m: &ModelSnapshot,
        client: ClientId,
        surfaces: &vibe_mux::server::Surfaces,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        projection: &FrameProjection,
    ) {
        if !self.modal() {
            return;
        }
        let key = self.filter_input(key, d.lang);
        self.filter_key =
            key.is_some_and(|k| k.modifiers.contains(crate::input::KeyModifiers::CONTROL));
        let code = key.map(|k| k.code);
        let code = if std::mem::take(&mut self.filter_click) {
            self.filter_key = true;
            Some(K::Char('t'))
        } else {
            code
        };
        if self.settings_surface(d, key, code, b, out) {
            self.filter_footer(d, b);
            return;
        }
        if code == Some(K::Esc) && self.page == "search" && self.search.actions_open() {
            self.search.tab();
            return;
        }
        if code == Some(K::Esc) {
            self.close();
            return;
        }
        let sid = m.clients[&client].session;
        let s = &m.sessions[&sid];
        let cwd = |id: WindowId| {
            let pane = &m.panes[&m.windows[&id].active_pane];
            if pane.cwd.as_os_str().is_empty() {
                std::env::current_dir().unwrap_or_default()
            } else {
                pane.cwd.clone()
            }
        };
        let w = &m.windows[&s.active_window.unwrap()];
        let v = desktops::View {
            width: d.width,
            height: d.height,
            lang: d.lang,
            tier: d.tier,
        };
        let area = b.area;
        match self.page {
            "desktop-picker" => {
                let links = &s.links[..s.links.len().min(9)];
                if let Some(index) = self.desktop_choice(code, links.len()) {
                    out.script = Some(format!("select-window -t {}", links[index].window));
                    self.close();
                    return;
                }
                let t = vibe_tui_kit::UiTokens::for_tier(d.tier);
                let width = area.width.min(48);
                let x = area.x + (area.width - width) / 2;
                let y = area.y + area.height.saturating_sub(links.len() as u16 + 1) / 2;
                let title = d.lang.tr("Select desktop", "Выбрать стол");
                let rows = std::iter::once(format!("  {title} · Esc")).chain(
                    links
                        .iter()
                        .enumerate()
                        .map(|(i, link)| format!("  {}. {}", i + 1, m.windows[&link.window].name)),
                );
                for (i, row) in rows.take(area.height as usize).enumerate() {
                    let style = if i == self.cycle + 1 {
                        t.key_tip
                    } else {
                        t.ribbon
                    };
                    b.set_stringn(
                        x,
                        y + i as u16,
                        format!("{row:width$}", width = width as usize),
                        width as usize,
                        style,
                    );
                }
            }
            "welcome" => {
                if key.is_some() {
                    self.close();
                    return;
                }
                let mut events = Vec::new();
                for (_, p) in m
                    .panes
                    .iter()
                    .filter(|(_, p)| s.links.iter().any(|l| l.window == p.window))
                {
                    let name = if p.title.is_empty() {
                        &m.windows[&p.window].name
                    } else {
                        &p.title
                    };
                    if p.exit_code.is_some() {
                        continue;
                    }
                    if p.bell {
                        events.push((
                            name.as_str(),
                            sessions::Event::Bell(d.lang.tr("bell", "звонок")),
                        ))
                    } else if p.activity {
                        events.push((
                            name.as_str(),
                            sessions::Event::Output(d.lang.tr("new output", "новый вывод")),
                        ))
                    }
                }
                let empty = WelcomeBack {
                    total_exits: 0,
                    recent_exits: vec![],
                    resize_adapted: false,
                    detached_at: None,
                    exit_titles: vec![],
                    away_secs: 0,
                };
                let history = self.history.welcome.as_ref().unwrap_or(&empty);
                for (i, title) in history.exit_titles.iter().enumerate() {
                    events.push((title.as_str(), sessions::Event::Exit(i)));
                }
                sessions::ReturnCard {
                    history,
                    size: w.sizing().size(),
                    session: &s.name,
                    away: &history::away(history, d.lang),
                    events: &events,
                    lang: d.lang,
                    tier: d.tier,
                }
                .render(area, b);
            }
            "sessions" => {
                let folder = cwd(s.active_window.unwrap());
                let repo = folder
                    .ancestors()
                    .find(|p| p.join(".git").exists())
                    .and_then(|p| p.file_name()?.to_str());
                self.picker.prefill(&folder.to_string_lossy(), repo, d.lang);
                let paths: Vec<_> = m
                    .sessions
                    .values()
                    .map(|x| {
                        x.active_window
                            .map(cwd)
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect();
                let clients: Vec<Vec<_>> = m
                    .sessions
                    .keys()
                    .map(|sid| {
                        m.clients
                            .iter()
                            .filter(|(_, c)| c.session == *sid)
                            .map(|(&id, c)| {
                                if id == client {
                                    sessions::SELF_CLIENT
                                } else {
                                    c.capabilities.label.as_str()
                                }
                            })
                            .collect()
                    })
                    .collect();
                self.picker
                    .host_status
                    .clone_from(&self.history.host_status);
                let rects: std::collections::BTreeMap<_, _> = m
                    .windows
                    .iter()
                    .map(|(&id, w)| (id, history::rectangles(w)))
                    .collect();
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
                                    windows: &rects[&l.window],
                                }
                            })
                            .collect()
                    })
                    .collect();
                let rows: Vec<_> = m
                    .sessions
                    .iter()
                    .zip(&details)
                    .enumerate()
                    .map(|(i, ((&id, x), desktops))| sessions::Running {
                        id,
                        name: &x.name,
                        path: &paths[i],
                        desktops,
                        clients: &clients[i],
                        detached_since: self.history.since.get(&id).map_or("", String::as_str),
                        activity: self.history.activity.get(&id).map_or("", String::as_str),
                    })
                    .filter(|row| !self.filtering || filters::matches(row, &self.query, d.lang))
                    .collect();
                if let Some(intent) = code
                    .filter(|_| !self.filtering || !rows.is_empty())
                    .and_then(|k| self.picker.key(k, &rows))
                {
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
                if self.filtering && rows.is_empty() && area.height > 5 && area.width > 2 {
                    b.reset();
                    b.set_stringn(
                        2,
                        1,
                        d.lang.tr(
                            "⌕ Find session · No matches",
                            "⌕ Найти сессию · Нет совпадений",
                        ),
                        (area.width - 2) as usize,
                        vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon,
                    );
                }
            }
            "search" => {
                self.search.launcher.desktop = s
                    .links
                    .iter()
                    .position(|l| Some(l.window) == s.active_window)
                    .unwrap_or_default()
                    + 1;
                let mut items: Vec<_> = s
                    .links
                    .iter()
                    .map(|l| {
                        search::Item::window(
                            l.window,
                            crate::shell::host::pane_title(m, l.window),
                            &cwd(l.window).to_string_lossy(),
                            surfaces
                                .get(&m.windows[&l.window].active_pane)
                                .map(|g| &**g),
                        )
                    })
                    .collect();
                let code =
                    self.inline_setting(code, d.lang, m.clients[&client].capabilities.read_only);
                self.search_items(&mut items, m, sid, d.lang);
                if code == Some(K::Enter)
                    && let Some(search::Intent::Command(action)) = self.search.activate()
                {
                    let pane = w.active_pane;
                    match action {
                        A::RenameWindow if !m.clients[&client].capabilities.read_only => {
                            self.local.rename(s.active_window.unwrap(), &w.name)
                        }
                        A::EnterScroll => self
                            .local
                            .enter(pane, surfaces.get(&pane).map_or(0, |g| g.history.len())),
                        _ => (),
                    }
                }
                if self.search_input(code, &items, d.lang, out) {
                    if self.modal() && self.page != "search" {
                        self.paint(d, m, client, surfaces, b, None, out, projection);
                    }
                    return;
                }
                self.search.launcher.folder =
                    cwd(s.active_window.unwrap()).to_string_lossy().into_owned();
                *b = self.search.compose(b.clone(), d.tier, d.lang);
            }
            "windows" | "desktops" | "switcher" => {
                self.navigation(m, sid, v, b, key, out, surfaces)
            }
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
            "buffers" => {
                let style = vibe_tui_kit::UiTokens::for_tier(d.tier).ribbon;
                for (y, text) in std::iter::once(d.lang.tr("Clipboard · Esc", "Буфер обмена · Esc"))
                    .chain(self.history.buffers.iter().map(String::as_str))
                    .take(d.height as usize)
                    .enumerate()
                {
                    b.set_stringn(
                        0,
                        y as u16,
                        format!("{text:width$}", width = d.width as usize),
                        d.width as usize,
                        style,
                    );
                }
            }
            _ => {
                let targets: Vec<_> = m
                    .panes
                    .iter()
                    .filter_map(|(id, p)| (Some(p.window) == s.active_window).then_some(*id))
                    .collect();
                self.grids(d, b, key, out, &w.name, &targets)
            }
        }
        self.filter_footer(d, b);
    }
}

impl Views {
    fn desktop_choice(&mut self, code: Option<K>, count: usize) -> Option<usize> {
        let last = count.saturating_sub(1);
        self.cycle = self.cycle.min(last);
        match code? {
            K::Up => self.cycle = self.cycle.saturating_sub(1),
            K::Down => self.cycle = (self.cycle + 1).min(last),
            K::Enter if count > 0 => return Some(self.cycle),
            K::Char(c @ '1'..='9') => {
                let i = (c as u8 - b'1') as usize;
                return (i < count).then_some(i);
            }
            _ => (),
        }
        None
    }

    fn search_items(
        &self,
        items: &mut Vec<search::Item>,
        m: &ModelSnapshot,
        sid: SessionId,
        l: UiLang,
    ) {
        use search::{Intent, Item};
        use wm::DesktopIntention::*;
        let s = &m.sessions[&sid];
        for (i, link) in s.links.iter().enumerate() {
            let w = &m.windows[&link.window];
            let layout = match &w.intention.desktop {
                Tiled(_) => l.tr("Tiled", "Плитки"),
                Floating(_) => l.tr("Floating", "Плавающие"),
                Grid(g) => &g.name,
            };
            let n = m.panes.values().filter(|p| p.window == link.window).count();
            items.push(Item {
                name: format!("{} {}", i + 1, w.name),
                preview: format!(
                    "{}: {n}\n{}: {layout}",
                    l.tr("Windows", "Окна"),
                    l.tr("Layout", "Раскладка")
                ),
                intent: Intent::Desktop(link.window),
            });
        }
        for (&id, session) in &m.sessions {
            let clients = m.clients.values().filter(|c| c.session == id).count();
            items.push(Item {
                name: session.name.clone(),
                preview: format!(
                    "{}: {}\n{}: {clients}",
                    l.tr("Desktops", "Столы"),
                    session.links.len(),
                    l.tr("Clients", "Клиенты")
                ),
                intent: Intent::Session(id),
            });
        }
        if let Some(prefs) = &self.preferences {
            for g in grids::Gallery::load_in(prefs, l).grids {
                if let Some(layout) = g.spec.to_vmx1() {
                    items.push(Item {
                        name: g.spec.name,
                        preview: layout.clone(),
                        intent: Intent::Grid(layout),
                    });
                }
            }
        }
        if let Some(page) = &self.settings {
            search::options(items, l, page.draft);
        }
    }
}
