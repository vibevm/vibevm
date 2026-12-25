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
}
pub(super) type Mailbox = Arc<Mutex<Mail>>;
#[derive(Clone, Default)]
pub(super) struct Factory(Arc<Mutex<BTreeMap<u64, Weak<Mutex<Mail>>>>>);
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
    client: ClientId,
    mailbox: Mailbox,
    shell: ShellHost,
    input: InputRouter,
    input_lang: Option<UiLang>,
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
        if self.input_lang != Some(d.lang) {
            self.input = InputRouter::new(LeaderKey::CtrlB).with_tips(ribbon::key_tips(d.lang));
            self.input_lang = Some(d.lang);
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
            self.input = InputRouter::new(LeaderKey::CtrlB).with_tips(ribbon::key_tips(d.lang));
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
        m.name = model.sessions[&client.session].name.clone();
        if !key.is_empty() || pending.detach || pending.script.is_some() {
            m.effects = pending;
        }
        (frame.commands, frame.zones)
    }
}

/// One actor turn. Hold the terminal effects locally until tick succeeds.
#[allow(clippy::too_many_arguments)]
fn dispatch(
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
        input::{InputRoute, KeyCode, KeyModifiers, KeyTable, ShellAction as A},
        shell::desktop::{dock, green_menu, resize_ui, slim_bar},
    };
    use ratatui_core::layout::Rect;
    use vibe_tui_kit::widgets::RibbonMode;
    shell.tick(model, d, |state, m, f| {
        let client = &m.clients[&id];
        let sid = client.session;
        let session = &m.sessions[&sid];
        let wid = session.active_window.unwrap();
        let window = &m.windows[&wid];
        let rect = Rect::new(0, 0, d.width, d.height);
        let mut key = (!bytes.is_empty()).then(|| super::terminal::decode(bytes));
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
            m,
            pane,
            len,
            usize::from(d.height / 2).max(1),
            &mut key,
            out,
        );

        if key.is_some_and(|k| {
            k.code == KeyCode::Char('b') && k.modifiers.contains(KeyModifiers::CONTROL)
        }) {
            views.close();
            state.green_menu = None;
        }
        if let Some(k) = key
            && !views.modal()
            && state.green_menu.is_none()
        {
            key = None;
            match router.key(k, std::time::Instant::now(), id, wid, bytes) {
                InputRoute::Command(_) | InputRoute::PaneBytes(_) if readonly => {
                    views.local.blocked()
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
                InputRoute::PaneBytes(b) => out.bytes = b,
                InputRoute::Shell(A::GreenMenu(w)) => {
                    state.green_menu = Some(w);
                    state.selected = 0;
                }
                InputRoute::Shell(a) => views.action(a, out),
                InputRoute::Consumed => (),
            }
        }
        if state.green_menu.is_some() {
            use KeyCode::*;
            match key.take().map(|k| k.code) {
                Some(Esc) => state.green_menu = None,
                Some(Down | Right) => {
                    if green_menu::action(state.selected + 1).is_some() {
                        state.selected += 1
                    }
                }
                Some(Up | Left) => state.selected = state.selected.saturating_sub(1),
                Some(Enter) => {
                    use green_menu::Action::*;
                    if let Some(action) = green_menu::action(state.selected) {
                        match action {
                            Zoom | Full => views.action(A::ZoomPane, out),
                            Close => views.action(A::KillPane, out),
                            GridSlot => views.action(A::GridPicker, out),
                            Minimize => views.action(A::Minimize(wid), out),
                            ToggleFloating => views.action(A::ToggleFloating(wid), out),
                            FixedSize if readonly => views.local.blocked(),
                            FixedSize => {
                                f.commands
                                    .push(vibe_mux::protocol::BusCommand::ResizeWindow {
                                        window: wid,
                                        size: window.sizing().size(),
                                    })
                            }
                            OwnDesktop => out.script = Some("break-pane".into()),
                            _ => (),
                        }
                    }
                    state.green_menu = None;
                }
                _ => (),
            }
        }
        let bar = slim_bar::render(
            d,
            m,
            slim_bar::Context {
                session: sid,
                client: id,
                time: &{
                    let minutes = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                        / 60;
                    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
                },
            },
        );
        f.zones = bar.exclusive_zone;
        f.layers.push(bar);
        if let Some(r) = ribbon::ribbon(
            rect,
            d.tier,
            d.lang,
            RibbonMode::AutoHide,
            router.table() == KeyTable::Prefix,
            views.tab,
        ) {
            f.layers.push(r.surface);
        }
        let intention = &window.intention;
        if let Some(v) = dock::dock(
            rect,
            d.tier,
            d.lang,
            intention,
            dock::DockVisibility::Always,
            false,
            |p| dock::DockItem {
                icon: "□",
                title: &m.panes[&vibe_mux::protocol::PaneId(p.0)].title,
                activity: false,
            },
        ) {
            f.zones.bottom = v.surface.exclusive_zone.bottom;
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
        if remote {
            zones.top = 1;
        }
        let local_layers = f.layers.len();
        let projection = vibe_mux::wm::project(
            intention,
            size,
            zones,
            window.active_pane.0,
            vibe_mux::wm::DEFAULT_MIN_TILE,
        );
        for tile in &projection.tiles {
            f.layers
                .extend(resize_ui::stack_strip(tile, d.tier, d.lang, |p| {
                    &m.panes[&vibe_mux::protocol::PaneId(p.0)].title
                }));
            f.layers
                .extend(resize_ui::stack_footer(tile, d.tier, d.lang));
        }
        if projection.summary.tiny_hidden_count > 0 {
            f.layers.push(resize_ui::tiny_strip(
                Rect::new(0, 0, canvas.width, canvas.height),
                d.tier,
                d.lang,
                &window.name,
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
                views.local.offset(pane),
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
            f.layers.extend(green_menu::layers(
                d,
                state.selected,
                green_menu::Target {
                    title: crate::shell::host::pane_title(m, wid),
                    desktop: &window.name,
                    number: session
                        .links
                        .iter()
                        .position(|l| l.window == wid)
                        .unwrap_or_default()
                        + 1,
                    ..Default::default()
                },
            ));
        }
        let mut scene = if remote {
            compositor.compose(d.width, d.height, &[], &f.layers)
        } else {
            super::views::panes(
                d,
                m,
                window,
                surfaces,
                &projection,
                compositor,
                &f.layers,
                views.local.offset(pane),
            )
        };
        views.paint(d, m, id, surfaces, &mut scene, key, out, &projection);
        if readonly && out.script.take().is_some() {
            views.local.blocked();
        }
        views.local.paint(d, pane, &mut scene);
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
