#![deny(unsafe_code)]
pub mod dialog;
pub mod idle_wait;
pub mod osc133_arbiter;
use vibe_mux::term::{QueryPolicy, Terminal};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Unix,
    Wsl,
    ConPty,
}
pub struct Mirror {
    pub terminal: Terminal,
    pub host: Host,
    generation: u64,
}
impl Mirror {
    pub fn new(
        size: (usize, usize),
        host: Host,
        daemon_history: bool,
        generation: u64,
        policy: QueryPolicy,
    ) -> Self {
        let mut cfg = crate::osc7501::terminal_config();
        cfg.query_policy = policy;
        if host == Host::ConPty {
            cfg.da1_override = Some("\x1b[?61;1;6;22c")
        }
        Self {
            terminal: Terminal::configured(
                size.0,
                size.1,
                if daemon_history { 0 } else { 5000 },
                cfg,
            ),
            host,
            generation,
        }
    }
    pub fn live(&mut self, generation: u64, bytes: &[u8]) -> Vec<u8> {
        if self.generation == generation {
            self.terminal.feed(bytes)
        } else {
            Vec::new()
        }
    }
    pub fn resize(&mut self, size: (usize, usize)) {
        self.terminal
            .resize(size.0, size.1, self.host == Host::ConPty)
    }
}
#[test]
fn current_replies() {
    let mut m = Mirror::new((10, 2), Host::ConPty, true, 2, QueryPolicy::Reply);
    assert!(m.live(1, b"\x1b[c").is_empty());
    assert_eq!(m.live(2, b"\x1b[c"), b"\x1b[?61;1;6;22c");
    let mut m = Mirror::new((10, 2), Host::Wsl, true, 2, QueryPolicy::Silent);
    assert!(m.live(2, b"\x1b[c\x1b]10;?\x07").is_empty());
}
