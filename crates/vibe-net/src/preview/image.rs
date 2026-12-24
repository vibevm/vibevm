#![deny(unsafe_code)]
use std::{
    collections::VecDeque,
    io::Read,
    sync::{Condvar, Mutex},
    time::Instant,
};
#[derive(Clone, Copy)]
pub enum Kind {
    Card,
    Icon,
    InlineIcon,
    Document(usize),
}
pub fn read(kind: Kind, mime: &str, length: Option<u64>, reader: impl Read) -> Option<Vec<u8>> {
    use Kind::*;
    let cap = match kind {
        Card => 1048576,
        Icon => 65536,
        InlineIcon => 131072,
        Document(n) => n,
    };
    let allowed = match mime.split(';').next()?.trim().to_ascii_lowercase().as_str() {
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/avif" => true,
        "image/svg+xml" => !matches!(kind, Card),
        "image/x-icon" | "image/vnd.microsoft.icon" => matches!(kind, Icon | InlineIcon),
        _ => false,
    };
    if !allowed || length.is_some_and(|n| n > cap as u64) {
        return None;
    }
    let mut b = vec![];
    reader
        .take(cap.saturating_add(1) as u64)
        .read_to_end(&mut b)
        .ok()?;
    (b.len() <= cap).then_some(b)
}
#[derive(Default)]
struct State {
    active: usize,
    next: u64,
    waiting: VecDeque<u64>,
}
#[derive(Default)]
pub struct Pool {
    state: Mutex<State>,
    changed: Condvar,
}
use std::sync::Arc;
pub struct Permit(Arc<Pool>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().active -= 1;
        self.0.changed.notify_all()
    }
}
impl Pool {
    pub fn acquire(self: &Arc<Self>, deadline: Instant) -> Option<Permit> {
        let mut s = self.state.lock().ok()?;
        let id = s.next;
        s.next += 1;
        s.waiting.push_back(id);
        loop {
            let Some(time) = deadline.checked_duration_since(Instant::now()) else {
                s.waiting.retain(|n| *n != id);
                self.changed.notify_all();
                return None;
            };
            if s.active < 6 && s.waiting.front() == Some(&id) {
                s.waiting.pop_front();
                s.active += 1;
                self.changed.notify_all();
                return Some(Permit(self.clone()));
            }
            s = self.changed.wait_timeout(s, time).ok()?.0
        }
    }
}
#[test]
fn caps() {
    use std::time::Duration;
    let p = Arc::new(Pool::default());
    let until = Instant::now() + Duration::from_secs(2);
    let mut permits = (0..6)
        .map(|_| p.acquire(until).unwrap())
        .collect::<Vec<_>>();
    assert!(
        p.acquire(Instant::now() + Duration::from_millis(1))
            .is_none()
    );
    permits.pop();
    assert!(p.acquire(until).is_some());
    assert!(read(Kind::Document(1), "image/png", None, &b"ab"[..]).is_none());
    assert!(read(Kind::Card, "image/svg+xml", None, &b"a"[..]).is_none());
    assert!(read(Kind::Icon, "image/png", Some(65537), &b""[..]).is_none())
}
