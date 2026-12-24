#![deny(unsafe_code)]
use super::Refusal;
use std::collections::{HashMap, VecDeque};
/// Register hook, exit and cancellation listeners before reading the initial state.
pub trait PermissionWatch {
    fn subscribe(&mut self);
    fn blocked(&mut self) -> Result<bool, Refusal>;
    fn wait_for_change(&mut self, timeout_ms: u64);
}
pub fn wait_permission(w: &mut impl PermissionWatch) -> Result<(), Refusal> {
    w.subscribe();
    while w.blocked()? {
        w.wait_for_change(1000)
    }
    Ok(())
}
struct Stop {
    turn: String,
    deadline: u64,
    mailbox: String,
}
#[derive(Default)]
pub struct TurnStopRegister {
    live: HashMap<String, Stop>,
    spent: VecDeque<(String, String)>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum StopStep {
    Free,
    Poll(u64),
    Redeliver(String),
    Repoint(String),
}
impl TurnStopRegister {
    pub fn arm(&mut self, pty: &str, turn: &str, mailbox: &str, now: u64) -> bool {
        let key = (pty.to_owned(), turn.to_owned());
        if let Some(i) = self.spent.iter().position(|k| k == &key) {
            self.spent.remove(i);
            self.spent.push_back(key);
            return false;
        }
        if self.live.contains_key(pty) {
            return false;
        }
        if self.spent.len() == 256 {
            self.spent.pop_front();
        }
        self.spent.push_back(key);
        self.live.insert(
            pty.into(),
            Stop {
                turn: turn.into(),
                deadline: now.saturating_add(10000),
                mailbox: mailbox.into(),
            },
        );
        true
    }
    pub fn interrupt(
        &mut self,
        pty: &str,
        turn: &str,
        mailbox: &str,
        now: u64,
        write: impl FnOnce(&[u8]) -> Result<(), Refusal>,
    ) -> Result<bool, Refusal> {
        if !self.arm(pty, turn, mailbox, now) {
            return Ok(false);
        }
        if let Err(e) = write(b"\x03") {
            self.release(pty, false);
            return Err(e);
        }
        Ok(true)
    }
    pub fn release(&mut self, pty: &str, written: bool) -> Option<String> {
        let s = self.live.remove(pty)?;
        if !written {
            self.spent.retain(|(id, t)| id != pty || t != &s.turn)
        }
        Some(s.mailbox)
    }
    pub fn retire(&mut self, pty: &str) -> StopStep {
        self.release(pty, true)
            .map_or(StopStep::Free, StopStep::Repoint)
    }
    pub fn poll(&mut self, pty: &str, active: Option<&str>, now: u64) -> StopStep {
        let Some(s) = self.live.get(pty) else {
            return StopStep::Free;
        };
        if active == Some(&s.turn) && now < s.deadline {
            return StopStep::Poll(500.min(s.deadline - now));
        }
        StopStep::Redeliver(self.release(pty, true).unwrap())
    }
    pub fn holding(&self, pty: &str, now: u64) -> bool {
        self.live.get(pty).is_some_and(|s| now < s.deadline)
    }
}
#[test]
fn stops() {
    use StopStep::*;
    let mut r = TurnStopRegister::default();
    assert!(r.arm("p", "t", "m", 0));
    assert!(!r.arm("p", "t", "m", 1));
    assert_eq!(r.poll("p", Some("t"), 0), Poll(500));
    assert_eq!(r.poll("p", Some("t"), 10000), Redeliver("m".into()));
    assert!(!r.arm("p", "t", "m", 11000));
    assert!(r.arm("p", "u", "n", 11000));
    r.release("p", false);
    assert!(r.arm("p", "u", "n", 11000));
    assert_eq!(r.retire("p"), Repoint("n".into()));
}
#[test]
fn exit_during_permission() {
    struct Watch(u8);
    impl PermissionWatch for Watch {
        fn subscribe(&mut self) {
            self.0 = 1
        }
        fn blocked(&mut self) -> Result<bool, Refusal> {
            match self.0 {
                1 => Ok(true),
                2 => Err(Refusal::NotWritable),
                _ => panic!(),
            }
        }
        fn wait_for_change(&mut self, t: u64) {
            assert_eq!(t, 1000);
            self.0 = 2
        }
    }
    assert_eq!(wait_permission(&mut Watch(0)), Err(Refusal::NotWritable));
}
