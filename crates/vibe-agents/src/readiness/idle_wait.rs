#![deny(unsafe_code)]
use super::dialog::dialog;
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Repaint,
    Poll(u64),
    Satisfied,
    Timeout,
}
pub struct IdleWait {
    pub timeout: u64,
    pub poll: u64,
    pub quiet: u64,
    repainted: bool,
}
impl Default for IdleWait {
    fn default() -> Self {
        Self {
            timeout: 300000,
            poll: 2000,
            quiet: 3000,
            repainted: false,
        }
    }
}
pub struct Sample<'a> {
    pub now: u64,
    pub elapsed: u64,
    pub quiet_for: u64,
    pub idle: bool,
    pub screen: Option<&'a str>,
    pub hook_wait_since: Option<u64>,
    pub reattached: bool,
}
impl IdleWait {
    pub fn step(&mut self, s: Sample<'_>) -> Step {
        if s.screen.and_then(dialog).is_some()
            || (s.screen.is_none()
                && s.hook_wait_since
                    .is_some_and(|t| s.now.saturating_sub(t) < 600000))
        {
            return Step::Poll(self.poll);
        }
        if s.idle && s.screen.is_some_and(|t| !t.trim().is_empty()) && s.quiet_for >= self.quiet {
            return Step::Satisfied;
        }
        if s.reattached && s.idle && s.screen.is_none_or(|t| t.trim().is_empty()) && !self.repainted
        {
            self.repainted = true;
            return Step::Repaint;
        }
        if s.elapsed >= self.timeout {
            Step::Timeout
        } else {
            Step::Poll(self.poll.min(self.timeout - s.elapsed))
        }
    }
}
#[test]
fn holds_and_repaint() {
    let mut w = IdleWait::default();
    let mut s = Sample {
        now: 86400000,
        elapsed: 86400000,
        quiet_for: 5000,
        idle: true,
        screen: Some("question\nesc to cancel\n"),
        hook_wait_since: Some(0),
        reattached: false,
    };
    assert_eq!(w.step(Sample { ..s }), Step::Poll(2000));
    s.screen = None;
    s.now = 60000;
    assert_eq!(w.step(Sample { ..s }), Step::Poll(2000));
    s.now = 660000;
    assert_eq!(w.step(Sample { ..s }), Step::Timeout);
    w.timeout = 100;
    s.elapsed = 100;
    s.reattached = true;
    assert_eq!(w.step(Sample { ..s }), Step::Repaint);
    assert_eq!(w.step(Sample { ..s }), Step::Timeout);
    s.screen = Some("→ ");
    s.elapsed = 0;
    assert_eq!(w.step(s), Step::Satisfied);
}
