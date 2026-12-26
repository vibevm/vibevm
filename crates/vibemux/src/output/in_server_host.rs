#![deny(unsafe_code)]
use super::views::Views;
use crate::{
    compositor::{Compositor, encode_frame},
    input::{InputRouter, LeaderKey},
    shell::{
        desktop::ribbon,
        host::{Display, ShellHost},
    },
};
use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, Mutex, Weak},
};
use vibe_mux::{
    protocol::{ClientId, ModelSnapshot},
    server::{ClientHost, ClientHostFactory, Effects, Surfaces},
};
use vibe_tui_kit::{UiLang, UiTier};
#[derive(Default)]
pub(crate) struct Pending {
    pub bytes: Vec<u8>,
    pub script: Option<String>,
    pub detach: bool,
    pub refresh: bool,
}
#[derive(Default)]
pub(super) struct Mail {
    pub key: Vec<u8>,
    pub blocked: bool,
    pub read_only: bool,
    pub opening: Option<String>,
    pub color: bool,
    pub russian: bool,
    pub frame: String,
    pub effects: Pending,
    pub name: String,
    pub options: Option<String>,
    pub counts: (usize, usize),
}
pub(super) type Mailbox = Arc<Mutex<Mail>>;
#[derive(Clone, Default)]
pub(super) struct Factory(
    Arc<Mutex<BTreeMap<u64, Weak<Mutex<Mail>>>>>,
    Arc<Mutex<super::views::History>>,
);
impl Factory {
    pub fn lookup(&self, id: u64) -> io::Result<Mailbox> {
        self.0
            .lock()
            .unwrap()
            .get(&id)
            .and_then(Weak::upgrade)
            .ok_or_else(|| io::Error::other("display unavailable"))
    }
}
impl ClientHostFactory for Factory {
    fn create(&mut self, client: ClientId) -> Box<dyn ClientHost> {
        let mailbox = Mailbox::default();
        let mut map = self.0.lock().unwrap();
        map.retain(|_, m| m.strong_count() != 0);
        map.insert(client.0, Arc::downgrade(&mailbox));
        Box::new(Host {
            client,
            history: self.1.clone(),
            mailbox,
            shell: ShellHost::default(),
            input: InputRouter::new(LeaderKey::CtrlB),
            input_lang: None,
            compositor: Compositor::new(UiTier::T0),
            views: Views::default(),
            previous: None,
            started: false,
        })
    }
}
struct Host {
    history: Arc<Mutex<super::views::History>>,
    client: ClientId,
    mailbox: Mailbox,
    shell: ShellHost,
    input: InputRouter,
    input_lang: Option<(UiLang, LeaderKey)>,
    compositor: Compositor,
    views: Views,
    previous: Option<ratatui_core::buffer::Buffer>,
    started: bool,
}
impl ClientHost for Host {
    fn render(&mut self, model: Arc<ModelSnapshot>, surfaces: Surfaces) -> Effects {
        let mut m = self.mailbox.lock().unwrap();
        if m.opening.is_some() {
            self.started = true;
            self.previous = None;
        }
        let client = &model.clients[&self.client];
        m.read_only = client.capabilities.read_only;
        if !self.started {
            return Default::default();
        }
        let size = client.capabilities.size;
        let d = Display {
            width: size.cols,
            height: size.rows,
            tier: if m.color { UiTier::T3 } else { UiTier::T0 },
            lang: if m.russian { UiLang::Ru } else { UiLang::En },
        };
        self.views.load_config(d);
        if let Some(text) = m.options.take() {
            self.views.config.options.load(&text);
        }
        self.history
            .lock()
            .unwrap()
            .update(&model, self.client, &mut self.views.history, d);
        let leader = self.views.draft().leader;
        if self.input_lang != Some((d.lang, leader)) {
            self.input = InputRouter::new(leader).with_tips(ribbon::key_tips(d.lang));
            self.input_lang = Some((d.lang, leader));
        }
        self.compositor.tier = d.tier;
        if std::mem::take(&mut m.blocked) {
            self.views.local.blocked();
        }
        let key = std::mem::take(&mut m.key);
        let opening = m.opening.take();
        let mut pending = Pending::default();
        let before = self.shell.restart_count();
        let frame = dispatch(
            &mut self.shell,
            &model,
            d,
            self.client,
            &surfaces,
            &mut self.input,
            &mut self.views,
            &self.compositor,
            &key,
            opening.as_deref(),
            &mut pending,
        );
        if before != self.shell.restart_count() {
            self.views = Views::default();
            self.input = InputRouter::new(leader).with_tips(ribbon::key_tips(d.lang));
            pending = Pending::default();
        }
        let scene = self
            .compositor
            .compose(d.width, d.height, &[], &frame.layers);
        if self.previous.as_ref() != Some(&scene) {
            let bytes = encode_frame(self.previous.as_ref(), &scene, d.tier);
            m.frame.push_str(&String::from_utf8_lossy(&bytes));
            self.previous = Some(scene);
        }
        let s = &model.sessions[&client.session];
        m.counts = (
            s.links.len(),
            model
                .panes
                .values()
                .filter(|p| s.links.iter().any(|l| l.window == p.window))
                .count(),
        );
        if pending.detach
            && model
                .clients
                .values()
                .filter(|c| c.session == client.session)
                .count()
                == 1
        {
            self.history.lock().unwrap().leave(client.session);
        }
        m.name = model.sessions[&client.session].name.clone();
        if !key.is_empty() || pending.detach || pending.script.is_some() {
            m.effects = pending;
        }
        (frame.commands, frame.zones)
    }
}
/// One actor turn. Hold the terminal effects locally until tick succeeds.
#[allow(clippy::too_many_arguments)]
pub(super) fn dispatch(
    shell: &mut ShellHost,
    model: &Arc<ModelSnapshot>,
    d: Display,
    id: ClientId,
    surfaces: &Surfaces,
    router: &mut InputRouter,
    views: &mut Views,
    compositor: &Compositor,
    bytes: &[u8],
    opening: Option<&str>,
    out: &mut Pending,
) -> crate::shell::host::ShellFrame {
    use crate::{
        compositor::{CompositorLayer, LayerSurface},
        input::{InputRoute, KeyCode as K, KeyTable, ShellAction as A},
        shell::desktop::{dock, resize_ui},
    };
    use ratatui_core::layout::Rect;
    use vibe_mux::{
        protocol::{BusCommand, PaneId},
        wm::{
            ProjectedTile,
            floating::{FloatingAnchor, SnapZone as Z},
        },
    };
    shell.tick(model, d, |state, m, f| {
        let client = &m.clients[&id];
        let sid = client.session;
        let session = &m.sessions[&sid];
        router.repeat_time = session.options.repeat_time;
        let wid = session.active_window.unwrap();
        let window = &m.windows[&wid];
        let rect = Rect::new(0, 0, d.width, d.height);
        let mut mouse = super::terminal::pointer(bytes);
        let mut key =
            (!bytes.is_empty() && mouse.is_none()).then(|| super::terminal::decode(bytes));
        if let Some((_, x, y)) = mouse {
            views.pointer.hover = Some((x, y));
        }
        views.open(opening);
        let pane = window.active_pane;
        let len = surfaces.get(&pane).map_or(0, |g| g.history.len());
        let readonly = client.capabilities.read_only;
        if let Some((target, enter)) = client.copy_mode_req {
            if enter {
                views
                    .local
                    .enter(target, surfaces.get(&target).map_or(0, |g| g.history.len()));
            } else {
                views.local.exit(target);
            }
        }
        views.local.update(
            (m, &session.options, surfaces.get(&pane).map(|g| g.as_ref())),
            pane,
            len,
            usize::from(d.height / 2).max(1),
            &mut key,
            out,
        );
        let mut motion = views.pointer.take_motion(&mut key);
        let mut move_arrow = false;
        if views.pointer.moving.is_some() {
            mouse = None;
        }
        if !readonly
            && !views.modal()
            && state.green_menu.is_none()
            && router.table() == KeyTable::Root
            && let Some(k) = key
        {
            let script = views
                .direct(bytes)
                .or_else(|| views.desktop_key(k, m, window, pane));
            if script.is_some() {
                key = None;
                out.script = script;
            }
        }
        if !views.testing_leader()
            && key.is_some_and(|k| {
                k.code == views.draft().leader.key().code
                    && k.modifiers == views.draft().leader.key().modifiers
            })
        {
            views.close();
            state.green_menu = None;
        }
        if let Some(k) = key
            && !views.modal()
            && state.green_menu.is_none()
        {
            key = None;
            // The first arrow in the Move table starts the keyboard gesture.
            let mut k = k;
            if router.table() == KeyTable::Move
                && k.modifiers == crate::input::KeyModifiers::SHIFT
                && matches!(k.code, K::Left | K::Right | K::Up | K::Down)
            {
                motion.1 = true;
                k.modifiers = crate::input::KeyModifiers::NONE;
            }
            match router.key(k, std::time::Instant::now(), id, wid, bytes) {
                InputRoute::Command(_) | InputRoute::PaneBytes(_) if readonly => {
                    views.local.blocked()
                }
                InputRoute::Shell(A::Move(dir)) => {
                    motion.0 = Some(router.move_key(dir));
                    move_arrow = true;
                }
                InputRoute::Shell(A::RenameWindow) => {
                    if readonly {
                        views.local.blocked();
                    } else {
                        views.local.rename(wid, &window.name);
                    }
                }
                InputRoute::Shell(A::EnterScroll | A::RibbonAction("scroll")) => {
                    views.local.enter(pane, len)
                }
                InputRoute::Command(cmd) => f.commands.push(cmd),
                InputRoute::PaneBytes(b) => views.route_bytes(m, pane, b, out),
                InputRoute::Shell(A::GreenMenu(w)) => {
                    state.green_menu = Some(w);
                    state.selected = 0;
                }
                InputRoute::Shell(a) => views.action(a, out),
                InputRoute::Consumed => (),
            }
        }
        if views.modal() && router.table() == KeyTable::Prefix {
            *router = InputRouter::new(views.draft().leader).with_tips(ribbon::key_tips(d.lang));
        }
        let (placement, fix, start_move) =
            views.green(state, m, sid, wid, d, &mut key, &mut mouse, out, readonly);
        views.pointer.layers.clear();
        let hovered_action = views.pointer.hovered_action();
        views.pointer.ribbon.clear();
        views.status(d, m, id, f);
        let ribbon_area = if views.draft().ribbon.reserved_rows() == 0 {
            rect
        } else {
            Rect {
                y: f.zones.top,
                height: rect.height.saturating_sub(f.zones.top),
                ..rect
            }
        };
        if !views.modal()
            && let Some(r) = ribbon::ribbon_with_tooltip(
                ribbon_area,
                d.tier,
                d.lang,
                views.draft().ribbon,
                router.table() == KeyTable::Prefix,
                views.tab,
                views.draft().leader,
                hovered_action,
            )
        {
            f.zones.top += r.surface.exclusive_zone.top.min(ribbon_area.height);
            views.pointer.ribbon = r.hits;
            f.layers.push(r.surface);
        }
        let intention = &window.intention;
        let dock_mode = views.dock_mode();
        if intention.minimized.is_empty() || dock_mode != dock::DockVisibility::AutoHide {
            views.pointer.dock_revealed = false;
        } else if let Some((_, _, y)) = mouse {
            views.pointer.dock_revealed = y.saturating_add(1) >= d.height;
        }
        let previous_focus = views.pointer.dock_focus.take();
        if let Some(mut v) = dock::dock_with_badges(
            Rect {
                height: d.height.saturating_sub(f.zones.bottom),
                ..rect
            },
            d.tier,
            d.lang,
            intention,
            dock_mode,
            views.pointer.dock_revealed,
            |p| dock::describe(&m.panes[&PaneId(p.0)]),
        ) {
            if !readonly
                && !views.modal()
                && state.green_menu.is_none()
                && views.pointer.moving.is_none()
            {
                views.pointer.dock_focus = v.focus(mouse, previous_focus, d.tier);
            }
            views.pointer.layers.extend(v.hits);
            f.zones.bottom += v.surface.exclusive_zone.bottom;
            f.layers.push(v.surface);
        }
        let sizing = window.sizing();
        let remote = sizing.owner().is_some_and(|owner| owner != id);
        let size = if remote {
            sizing.size()
        } else {
            vibe_mux::wm::Size {
                cols: d.width,
                rows: d.height,
            }
        };
        let canvas = Display {
            width: size.cols,
            height: size.rows,
            ..d
        };
        let mut zones = f.zones;
        if !remote
            && !m.panes[&pane].floating
            && !matches!(motion.0, Some(K::Enter | K::Esc))
            && (views.pointer.moving.is_some() || start_move || move_arrow)
        {
            zones.bottom = zones.bottom.max(1);
        }
        if remote {
            zones.top = 1;
        }
        if Views::needs_strip(size, intention) {
            zones.bottom = zones.bottom.max(1);
            f.zones.bottom = zones.bottom;
        }
        let local_layers = f.layers.len();
        let mut projection = vibe_mux::wm::project(
            intention,
            size,
            zones,
            window.active_pane.0,
            vibe_mux::wm::DEFAULT_MIN_TILE,
        );
        let area = vibe_mux::wm::Rect::new(
            0,
            zones.top,
            d.width,
            d.height.saturating_sub(zones.top + zones.bottom),
        );
        if !remote {
            views.pointer.project(&mut projection, area);
        }
        if !remote && !readonly {
            views.pointer.keyboard_move(
                &mut projection,
                pane,
                start_move || move_arrow,
                motion,
                (m.panes[&pane].floating, &intention.desktop),
                out,
            );
        } else {
            views.pointer.moving = None;
        }
        if let Some(event) = mouse
            && !readonly
            && (!remote || event.2 == 0)
        {
            if event.0 == 35
                && session.options.value("focus-follows-mouse") == "on"
                && state.green_menu.is_none()
            {
                views.hover_focus(event, &projection, pane, out);
            } else {
                views.pointer_event(event, &projection, state, out, d);
            }
        }
        if fix
            && let Some(t) = projection.tiles.iter().find(|t| match t {
                ProjectedTile::Window { id, .. } => *id == pane.0,
                ProjectedTile::Stack { active, .. } => *active == pane.0,
            })
        {
            let r = t.rect();
            f.commands.push(BusCommand::ToggleFixedSize {
                window: wid,
                pane,
                size: vibe_mux::wm::Size {
                    cols: r.width,
                    rows: r.height,
                },
            });
        }
        let work = projection.work_area;
        if let Some(zone) = placement.filter(|z| *z != Z::Full) {
            f.commands.push(BusCommand::TilePlacement {
                window: wid,
                pane,
                zone,
            });
        } else if let Some((pane, r)) = placement
            .map(|z| (pane, z.preview(work)))
            .or_else(|| views.pointer.released.take())
        {
            f.commands.push(BusCommand::PlaceFloating {
                window: wid,
                pane,
                anchor: FloatingAnchor::nearest(r, work),
            });
        }
        if projection.summary.tiny_hidden_count > 0 {
            f.layers.push(resize_ui::tiny_strip(
                Rect::new(0, 0, canvas.width, canvas.height),
                d.tier,
                d.lang,
                &m.panes[&pane].title,
                projection.summary.tiny_hidden_count,
            ));
        }
        if remote {
            let desktop = f.layers.split_off(local_layers);
            let src = super::views::panes(
                canvas,
                m,
                window,
                surfaces,
                &projection,
                compositor,
                &desktop,
                None,
                views.local.viewport(pane, &session.options),
            );
            let work = Rect::new(
                0,
                f.zones.top,
                d.width,
                d.height.saturating_sub(f.zones.top + f.zones.bottom),
            );
            let cells = crate::compositor::fit_canvas(compositor, work, &src, zones);
            f.layers.insert(
                0,
                LayerSurface {
                    id: 42,
                    rect: work,
                    cells,
                    layer: CompositorLayer::Background,
                    exclusive_zone: Default::default(),
                    opacity_dim: false,
                },
            );
        }
        if state.green_menu.is_some() {
            f.layers
                .extend(views.green_layers(d, m, sid, wid, pane, state.selected));
        }
        let mut scene = if remote {
            compositor.compose(d.width, d.height, &[], &f.layers)
        } else {
            views.live_panes(
                d,
                m,
                window,
                surfaces,
                &projection,
                compositor,
                &f.layers,
                views.pointer.snap_rect(),
                views.local.viewport(pane, &session.options),
            )
        };
        views.pointer.decorate(
            d,
            &projection,
            &mut scene,
            compositor,
            views.draft().reduce_motion,
        );
        views.gesture(&mut scene, d, m, &projection);
        views.paint(d, m, id, surfaces, &mut scene, key, out, &projection);
        if std::mem::take(&mut views.open_green_menu) {
            state.green_menu = Some(wid);
            state.selected = 0;
            let mut layers = vec![LayerSurface {
                id: 0,
                rect,
                cells: scene,
                layer: CompositorLayer::Background,
                exclusive_zone: Default::default(),
                opacity_dim: false,
            }];
            layers.extend(views.green_layers(d, m, sid, wid, pane, 0));
            scene = compositor.compose(d.width, d.height, &[], &layers);
        }
        if std::mem::take(&mut views.enter_move_table) {
            router.enter_move();
        }
        if !readonly {
            views.child_path(out);
        }
        if readonly && out.script.take().is_some() {
            views.local.blocked();
        }
        views.local.paint(d, pane, &mut scene);
        views.appearance(&mut scene, d);
        out.refresh = out.script.is_some();
        f.layers = vec![LayerSurface {
            id: 0,
            rect,
            cells: scene,
            layer: CompositorLayer::Overlay,
            exclusive_zone: f.zones,
            opacity_dim: false,
        }];
    })
}
#[cfg(test)]
#[path = "c4_frames_b.rs"]
mod c4_frames_b;
#[cfg(test)]
#[path = "c5_frames_b.rs"]
mod c5_frames_b;
