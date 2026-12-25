#![deny(unsafe_code)]
use std::collections::HashMap;
use vibe_mux::term::ShellMark;
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Lane {
    Authority,
    Paint,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Foreground {
    Shell,
    Unknown,
    Program,
    Multiplexer,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    key: (String, Lane),
    incarnation: u64,
    serial: u64,
    exit: Option<i32>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Ignore,
    Check(Probe),
    Commit(Option<i32>),
}
#[derive(Default)]
pub struct Osc133Arbiter {
    serial: u64,
    pending: HashMap<(String, Lane), Probe>,
}
#[derive(Clone, Copy)]
pub struct Pane<'a> {
    pub pty: &'a str,
    pub incarnation: u64,
    pub alt_screen: bool,
    pub needs_probe: bool,
}
impl Osc133Arbiter {
    /// The input stream must belong to the current process. A prior incarnation's
    /// buffered tail may arrive after a new command has already reached either lane.
    pub fn observe(&mut self, p: Pane<'_>, stream: u64, lane: Lane, mark: ShellMark) -> Decision {
        use Decision::*;
        if p.incarnation != stream {
            return Ignore;
        }
        let key = (p.pty.into(), lane);
        match mark {
            ShellMark::Start => match self.pending.remove(&key) {
                Some(old) if old.incarnation == stream && !p.alt_screen => Commit(old.exit),
                _ => Ignore,
            },
            ShellMark::Finish(exit) => {
                self.pending.remove(&key);
                if p.alt_screen {
                    return Ignore;
                }
                if !p.needs_probe {
                    return Commit(exit);
                }
                self.serial += 1;
                let token = Probe {
                    key: key.clone(),
                    incarnation: stream,
                    serial: self.serial,
                    exit,
                };
                self.pending.insert(key, token.clone());
                Check(token)
            }
            _ => Ignore,
        }
    }
    pub fn resolve(&mut self, p: Pane<'_>, probe: Probe, foreground: Foreground) -> Decision {
        if probe.key.0 != p.pty || self.pending.get(&probe.key) != Some(&probe) {
            return Decision::Ignore;
        }
        self.pending.remove(&probe.key);
        if p.incarnation != probe.incarnation
            || p.alt_screen
            || matches!(foreground, Foreground::Program | Foreground::Multiplexer)
        {
            Decision::Ignore
        } else {
            Decision::Commit(probe.exit)
        }
    }
    pub fn retire(&mut self, pty: &str) {
        self.pending.retain(|(id, _), _| id != pty)
    }
}
#[test]
fn isolation() {
    use Decision::*;
    use Foreground::*;
    use Lane::*;
    use ShellMark::*;
    let mut a = Osc133Arbiter::default();
    let p = Pane {
        pty: "p",
        incarnation: 1,
        alt_screen: false,
        needs_probe: true,
    };
    let d = Finish(Some(0));
    let Check(x) = a.observe(p, 1, Authority, d) else {
        panic!()
    };
    let Check(y) = a.observe(p, 1, Paint, d) else {
        panic!()
    };
    assert_eq!(a.observe(p, 1, Paint, Start), Commit(Some(0)));
    assert_eq!(a.resolve(p, y, Shell), Ignore);
    assert_eq!(a.resolve(p, x, Program), Ignore);
    for fg in [Shell, Unknown, Multiplexer] {
        let Check(z) = a.observe(p, 1, Authority, d) else {
            panic!()
        };
        assert_eq!(
            a.resolve(p, z, fg),
            if fg == Multiplexer {
                Ignore
            } else {
                Commit(Some(0))
            }
        );
    }
    let Check(z) = a.observe(p, 1, Paint, d) else {
        panic!()
    };
    assert_eq!(
        a.resolve(
            Pane {
                incarnation: 2,
                ..p
            },
            z,
            Unknown
        ),
        Ignore
    );
    assert_eq!(
        a.observe(
            Pane {
                alt_screen: true,
                ..p
            },
            1,
            Paint,
            d
        ),
        Ignore
    );
    assert_eq!(
        a.observe(
            Pane {
                needs_probe: false,
                ..p
            },
            1,
            Authority,
            d
        ),
        Commit(Some(0))
    );
}
