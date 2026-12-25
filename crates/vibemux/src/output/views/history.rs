#![deny(unsafe_code)]
use super::*;
use crate::services::{
    clipboard::ClipboardShelf,
    notifications::Notifications,
    sessions::{Exit, Sessions},
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Instant, SystemTime};

#[derive(Default)]
pub(crate) struct History {
    sessions: Sessions,
    alerts: Notifications,
    panes: BTreeMap<(SessionId, PaneId), Seen>,
    attached: BTreeMap<SessionId, wm::Size>,
    started: Option<Instant>,
    known: BTreeSet<SessionId>,
}
#[derive(Default)]
pub(crate) struct DisplayHistory {
    pub welcome: Option<WelcomeBack>,
    pub activity: BTreeMap<SessionId, String>,
    pub since: BTreeMap<SessionId, String>,
    pub host_status: String,
    pub running: BTreeMap<PaneId, u64>,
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
        view.running.clear();
        view.since.clear();
        let uptime = self
            .started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs();
        view.host_status = format!(
            "{} {}",
            d.lang.tr("host · running", "хост · работает"),
            duration(uptime, d.lang)
        );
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
                if p.bell && !prior.as_ref().is_some_and(|x| x.bell) {
                    self.alerts.bell(id, p.window);
                }
                if p.activity && !prior.as_ref().is_some_and(|x| x.activity) {
                    self.alerts.activity(id, p.window);
                }
                let title = if p.title.is_empty() {
                    m.windows
                        .get(&p.window)
                        .map(|w| w.name.clone())
                        .unwrap_or_else(|| pid.to_string())
                } else {
                    p.title.clone()
                };
                if p.exit_code.is_some() && prior.as_ref().is_none_or(|x| x.code != p.exit_code) {
                    self.sessions.exited_named(
                        id,
                        Exit {
                            pane: pid,
                            code: p.exit_code,
                        },
                        title.clone(),
                    );
                }
                let since = prior
                    .as_ref()
                    .filter(|x| x.pid == p.pid && x.code == p.exit_code)
                    .map_or_else(Instant::now, |x| x.since);
                if p.exit_code.is_none() {
                    view.running.insert(pid, since.elapsed().as_secs());
                }
                panes.insert(
                    key,
                    Seen {
                        since,
                        pid: p.pid,
                        bell: p.bell,
                        activity: p.activity,
                        code: p.exit_code,
                        title,
                    },
                );
            }
        }
        for ((id, pane), last) in std::mem::take(&mut self.panes) {
            if m.sessions.contains_key(&id) && !m.panes.contains_key(&pane) && last.code.is_none() {
                self.sessions
                    .exited_named(id, Exit { pane, code: None }, last.title);
            }
        }
        self.panes = panes;
        for (&id, s) in &m.sessions {
            if let Some(at) = self.sessions.detached_at(id) {
                view.since
                    .insert(id, format!(" {} {}", d.lang.tr("since", "с"), clock(at)));
            }
            let mut output = 0;
            let mut bells = 0;
            let mut failures = 0;
            for ((session, _), p) in &self.panes {
                if *session == id {
                    output += usize::from(p.activity);
                    bells += usize::from(p.bell);
                    failures += usize::from(p.code.is_some_and(|c| c != 0));
                }
            }
            view.activity
                .insert(id, summary(output, bells, failures, d.lang));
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
    p.title = "worker".into();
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
    assert!(view.activity[&sid].contains("1 bell"));
    h.leave(sid);
    m.panes.clear();
    d.width = 100;
    h.update(&m.snapshot(), id, &mut view, d);
    let welcome = view.welcome.unwrap();
    assert_eq!(welcome.total_exits, 1);
    assert!(welcome.resize_adapted);
    assert_eq!(welcome.exit_titles, ["worker"]);
    assert!(away(&welcome, d.lang).contains("disconnected at"));
}

struct Seen {
    since: Instant,
    pid: Option<u32>,
    bell: bool,
    activity: bool,
    code: Option<i32>,
    title: String,
}
fn clock(at: SystemTime) -> String {
    let minutes = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 60;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}
fn duration(secs: u64, l: UiLang) -> String {
    let min = secs / 60;
    let mut s = String::new();
    if min >= 60 {
        s = format!("{} {} ", min / 60, l.tr("h", "ч"));
    }
    format!("{s}{} {}", min % 60, l.tr("min", "мин"))
}
pub(super) fn away(w: &WelcomeBack, l: UiLang) -> String {
    w.detached_at
        .map(|t| {
            format!(
                "{} {} · {} {}",
                l.tr("away for", "вас не было"),
                duration(w.away_secs, l),
                l.tr("disconnected at", "связь прервалась в"),
                clock(t)
            )
        })
        .unwrap_or_default()
}
fn summary(n: usize, b: usize, f: usize, l: UiLang) -> String {
    let mut items = vec![];
    if n > 0 {
        let window = if n == 1 {
            l.tr("window", "окне")
        } else {
            l.tr("windows", "окнах")
        };
        items.push(format!("{} {n} {window}", l.tr("output in", "вывод в")));
    }
    if b > 0 {
        let bell = match (b % 100, b % 10) {
            (11..=14, _) => l.tr("bells", "звонков"),
            (_, 1) => l.tr("bell", "звонок"),
            (_, 2..=4) => l.tr("bells", "звонка"),
            _ => l.tr("bells", "звонков"),
        };
        items.push(format!("{b} {bell}"));
    }
    if f > 0 {
        items.push(format!(
            "{f} {}",
            if f == 1 {
                l.tr("failed", "упал")
            } else {
                l.tr("failed", "упали")
            }
        ));
    }
    if items.is_empty() {
        String::new()
    } else {
        format!("{}: {}", l.tr("since then", "с тех пор"), items.join(" · "))
    }
}
pub(super) fn rectangles(w: &Window) -> Vec<Rect> {
    wm::project(
        &w.intention,
        w.sizing().size(),
        Default::default(),
        w.active_pane.0,
        wm::DEFAULT_MIN_TILE,
    )
    .tiles
    .iter()
    .map(|t| {
        let r = t.rect();
        Rect::new(r.x, r.y, r.width, r.height)
    })
    .collect()
}

#[test]
fn picker_and_return_card_render_live_data() {
    let (mut state, surfaces) = super::overlays::tests::sample();
    let d = Display {
        width: 120,
        height: 36,
        lang: UiLang::Ru,
        tier: vibe_tui_kit::UiTier::T3,
    };
    let id = ClientId(1);
    let mut h = History::default();
    let mut v = Views::default();
    let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
    state.panes.get_mut(&PaneId(2)).unwrap().exit_code = None;
    h.update(&state.snapshot(), id, &mut v.history, d);
    h.leave(SessionId(1));
    state.panes.get_mut(&PaneId(2)).unwrap().exit_code = Some(101);
    let m = state.snapshot();
    h.update(&m, id, &mut v.history, d);
    let project = |w: &Window| {
        wm::project(
            &w.intention,
            Size {
                cols: 120,
                rows: 36,
            },
            Default::default(),
            w.active_pane.0,
            wm::DEFAULT_MIN_TILE,
        )
    };
    let p = project(&m.windows[&WindowId(1)]);
    assert_eq!(rectangles(&m.windows[&WindowId(3)]).len(), 2);
    assert_eq!(rectangles(&m.windows[&WindowId(1)]).len(), 1);
    let welcome = v.history.welcome.as_mut().unwrap();
    welcome.detached_at =
        Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs((12 * 60 + 18) * 60));
    welcome.away_secs = 134 * 60;
    for (page, labels) in [
        (
            "sessions",
            vec![
                "app",
                "infra",
                "хост · работает",
                "с тех пор: вывод в 3 окнах · 1 звонок · 1 упал",
            ],
        ),
        (
            "welcome",
            vec![
                "вас не было 2 ч 14 мин · связь прервалась в 12:18",
                "nvim",
                "notes.md",
                "tail -f",
                "cargo test",
                "код 101",
            ],
        ),
    ] {
        b.reset();
        v.page = page;
        v.paint(
            d,
            &m,
            id,
            &surfaces,
            &mut b,
            None,
            &mut Pending::default(),
            &p,
        );
        let text: String = b.content.iter().map(|c| c.symbol()).collect();
        for label in labels {
            assert!(text.contains(label), "{label}: {text}");
        }
    }
}
#[test]
fn tiled_equalize_is_undoable_and_hud_tracks_projection() {
    use wm::{
        ArrangementIntention, DesktopIntention,
        split::{Axis, SplitNode},
    };
    let (state, _) = super::overlays::tests::sample();
    let m = state.snapshot();
    let layout = |ratio| {
        ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Split {
            axis: Axis::Horizontal,
            first: Box::new(SplitNode::Leaf(1)),
            second: Box::new(SplitNode::Leaf(2)),
            ratio,
        }))
    };
    let project = |layout: &ArrangementIntention| {
        wm::project(
            layout,
            Size {
                cols: 120,
                rows: 36,
            },
            wm::ExclusiveZones {
                top: 1,
                bottom: 1,
                ..Default::default()
            },
            2,
            wm::DEFAULT_MIN_TILE,
        )
    };
    let initial = layout(0.6);
    let mut projection = project(&initial);
    let mut views = Views::default();
    let mut out = Pending::default();
    views
        .pointer
        .project(&mut projection, wm::Rect::new(0, 1, 120, 34));
    views.pointer.keyboard_move(
        &mut projection,
        PaneId(2),
        true,
        (Some(K::Char('=')), false),
        (false, &initial.desktop),
        &mut out,
    );
    let equal = out.script.take().unwrap();
    assert!(equal.starts_with("select-layout"));
    let mut next = project(&layout(0.5));
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            width: 120,
            height: 36,
            lang,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        views.gesture(&mut b, d, &m, &next);
        let text: String = b.content.iter().map(|c| c.symbol()).collect();
        for label in [
            "┆",
            "◂",
            "×34 → ",
            lang.tr("nvim shrinks to", "nvim сузится до"),
            lang.tr(" resize ", " размер "),
            lang.tr("equalize", "поровну"),
            lang.tr("undo all", "отменить всё"),
        ] {
            assert!(text.contains(label), "{label}");
        }
    }
    views.pointer.keyboard_move(
        &mut next,
        PaneId(2),
        false,
        (Some(K::Esc), false),
        (false, &layout(0.5).desktop),
        &mut out,
    );
    let undo = out.script.unwrap();
    assert!(undo.starts_with("select-layout"));
    assert!(!undo.starts_with(&equal));
    assert!(views.pointer.moving.is_none());
}
