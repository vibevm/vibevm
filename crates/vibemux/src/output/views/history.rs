use super::*;
use crate::services::{
    clipboard::ClipboardShelf,
    notifications::Notifications,
    sessions::{Exit, Sessions},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct History {
    sessions: Sessions,
    alerts: Notifications,
    panes: BTreeMap<(SessionId, PaneId), (WindowId, bool, bool)>,
    attached: BTreeMap<SessionId, wm::Size>,
    known: BTreeSet<SessionId>,
}
#[derive(Default)]
pub(crate) struct DisplayHistory {
    pub welcome: Option<WelcomeBack>,
    pub activity: BTreeMap<SessionId, &'static str>,
    pub buffers: Vec<String>,
}
impl History {
    pub fn update(
        &mut self,
        m: &ModelSnapshot,
        client: ClientId,
        view: &mut DisplayHistory,
        d: Display,
    ) {
        let current = m.clients[&client].session;
        self.known.retain(|id| {
            if m.sessions.contains_key(id) {
                true
            } else {
                self.sessions.forget(*id);
                self.attached.remove(id);
                false
            }
        });
        self.alerts.retain(|sid, wid| {
            m.sessions
                .get(&sid)
                .is_some_and(|s| s.links.iter().any(|link| link.window == wid))
        });
        let mut panes = BTreeMap::new();
        view.activity.clear();
        for (&id, s) in &m.sessions {
            self.known.insert(id);
            let connected = m.clients.values().any(|c| c.session == id);
            if !connected && let Some(size) = self.attached.remove(&id) {
                self.sessions.detach(id, size);
            }
            for (&pid, p) in m
                .panes
                .iter()
                .filter(|(_, p)| s.links.iter().any(|l| l.window == p.window))
            {
                let key = (id, pid);
                let prior = self.panes.remove(&key);
                if p.bell && !prior.is_some_and(|(_, b, _)| b) {
                    self.alerts.bell(id, p.window);
                }
                if p.activity && !prior.is_some_and(|(_, _, a)| a) {
                    self.alerts.activity(id, p.window);
                }
                panes.insert(key, (p.window, p.bell, p.activity));
            }
        }
        for ((id, pane), (window, _, _)) in std::mem::take(&mut self.panes) {
            if m.sessions.contains_key(&id) && !m.panes.contains_key(&pane) {
                self.sessions.exited(id, Exit { pane, code: None });
                self.alerts.activity(id, window);
            }
        }
        self.panes = panes;
        for (&id, s) in &m.sessions {
            for link in &s.links {
                let a = self.alerts.pending(id, link.window);
                if a.bells > 0 {
                    view.activity.insert(id, d.lang.tr("bell", "звонок"));
                } else if a.activity {
                    view.activity
                        .entry(id)
                        .or_insert(d.lang.tr("new output", "новый вывод"));
                }
            }
            if id == current {
                let size = wm::Size {
                    cols: d.width,
                    rows: d.height,
                };
                if self.attached.insert(id, size).is_none() {
                    view.welcome = self.sessions.attach(id, size);
                }
                if let Some(w) = s.active_window {
                    self.alerts.acknowledge(id, w);
                }
            }
        }
        view.buffers = ClipboardShelf::snapshot(m).collect();
    }
    pub fn leave(&mut self, id: SessionId) {
        if let Some(size) = self.attached.remove(&id) {
            self.sessions.detach(id, size);
        }
    }
}

#[test]
fn shared_snapshot_edges_and_away_summary() {
    use vibe_mux::model::{MuxState, Pane, WindowLink};
    let mut m = MuxState::default();
    let sid = SessionId(1);
    let id = ClientId(1);
    let win = WindowId(2);
    m.create_session(sid, "test".into(), true);
    m.attach(
        id,
        sid,
        ClientCapabilities {
            size: TermSize {
                cols: 80,
                rows: 24,
                xpixel: 0,
                ypixel: 0,
            },
            tier_t3: true,
            read_only: false,
            ignore_size: false,
            is_ui_client: true,
            label: "tty".into(),
        },
    );
    m.sessions.get_mut(&sid).unwrap().links.push(WindowLink {
        index: 1,
        window: win,
    });
    let mut p = Pane::new(win);
    p.bell = true;
    p.activity = true;
    m.panes.insert(PaneId(5), p);
    ClipboardShelf(&mut m).put("note".into(), b"private".to_vec());
    let mut h = History::default();
    let mut view = DisplayHistory::default();
    let mut d = Display {
        width: 80,
        height: 24,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    for _ in 0..2 {
        h.update(&m.snapshot(), id, &mut view, d);
    }
    assert_eq!(view.buffers, ["note (7 bytes)"]);
    let alerts = h.alerts.pending(sid, win);
    assert_eq!(alerts.bells, 1);
    assert!(alerts.activity);
    assert_eq!(view.activity[&sid], "bell");
    h.leave(sid);
    m.panes.clear();
    d.width = 100;
    h.update(&m.snapshot(), id, &mut view, d);
    let welcome = view.welcome.unwrap();
    assert_eq!(welcome.total_exits, 1);
    assert!(welcome.resize_adapted);
}
