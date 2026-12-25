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
            input: InputRouter::new(LeaderKey::CtrlB).with_tips(ribbon::key_tips()),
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
        if !self.started {
            return Default::default();
        }
        let client = &model.clients[&self.client];
        let size = client.capabilities.size;
        let d = Display {
            width: size.cols,
            height: size.rows,
            tier: if m.color { UiTier::T3 } else { UiTier::T0 },
            lang: if m.russian { UiLang::Ru } else { UiLang::En },
        };
        self.compositor.tier = d.tier;
        let key = std::mem::take(&mut m.key);
        let opening = m.opening.take();
        let mut pending = Pending::default();
        let before = self.shell.restart_count();
        let frame = self.shell.dispatch(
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
            self.input = InputRouter::new(LeaderKey::CtrlB).with_tips(ribbon::key_tips());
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
        m.effects = pending;
        (frame.commands, frame.zones)
    }
}
