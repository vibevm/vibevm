#![deny(unsafe_code)]
use super::*;
use crate::readiness::dialog::dialog;
use vibe_mux::term::input::sanitize;

pub fn collapses(text: &str) -> bool {
    sanitize(text).replace('\t', "  ").chars().count() > 800
}
pub fn chip(screen: &str, text: &str) -> bool {
    let Some(row) = screen
        .lines()
        .rev()
        .find_map(|s| s.trim_start().strip_prefix("→ "))
    else {
        return false;
    };
    let Some((id, count)) = row
        .trim()
        .strip_prefix("[Pasted text #")
        .and_then(|s| s.strip_suffix(" lines]"))
        .and_then(|s| s.split_once(" +"))
    else {
        return false;
    };
    id.parse::<usize>().is_ok_and(|n| n > 0) && count.parse::<usize>() == Ok(text.lines().count())
}
fn hover(bytes: &[u8]) -> bool {
    let Some((x, y)) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_prefix("\x1b[<35;"))
        .and_then(|s| s.strip_suffix('M'))
        .and_then(|s| s.split_once(';'))
    else {
        return false;
    };
    [x, y]
        .into_iter()
        .all(|n| n.parse::<u16>().is_ok_and(|v| v > 0))
}
pub(super) fn check(p: &mut impl Port, r: &mut Receipt) -> Result<Frame, Refusal> {
    let f = p.frame()?;
    if (f.incarnation, f.generation) != (r.incarnation, r.generation) {
        return Err(Refusal::BindingChanged);
    }
    if f.working_sequence > r.baseline_working_sequence {
        r.turn_started = true;
        return Err(Refusal::Busy);
    }
    if f.unseen_approval {
        return Err(Refusal::UnseenApproval);
    }
    if dialog(&f.screen).is_some() || f.state == AttentionState::Asking {
        return Err(Refusal::Permission);
    }
    if f.state != AttentionState::Idle {
        return Err(Refusal::Busy);
    }
    if p.input().iter().any(|b| !hover(b)) {
        return Err(Refusal::CompetingInput);
    }
    Ok(f)
}
pub(super) struct Paste<'a> {
    pub text: &'a str,
    pub bytes: &'a [u8],
    pub cursor: bool,
    pub settle: u64,
    pub initial: Frame,
    pub submit: bool,
}
impl Paste<'_> {
    pub fn run(&self, p: &mut impl Port, r: &mut Receipt) -> Result<(), Refusal> {
        let large = self.cursor && collapses(self.text);
        let mut start = p.now();
        let mut baseline = self.initial.grid_sequence;
        let preexisting = large && chip(&self.initial.screen, self.text);
        loop {
            let f = check(p, r)?;
            let elapsed = p.now().saturating_sub(start);
            let painted = large && !preexisting && chip(&f.screen, self.text);
            let draft = f.draft.as_deref() == Some(self.text) && self.initial.draft != f.draft;
            let ack = f.quiet_ack && f.draft.as_deref().is_none_or(|s| s.is_empty());
            if elapsed <= self.settle && f.grid_sequence > baseline && (draft || painted || ack) {
                r.render = Some(if draft || painted {
                    Render::Draft
                } else {
                    Render::Quiet
                });
                if !self.submit {
                    return Ok(());
                }
                p.write(b"\r")?;
                r.submitted_at = Some(p.now());
                p.save(r)?;
                if !self.cursor || (large && !painted && !preexisting) {
                    self.retry(p, r, large)
                }
                return Ok(());
            }
            if elapsed >= self.settle {
                if !r.repasted
                    && elapsed >= 1500
                    && elapsed == self.settle
                    && f.draft.as_deref() == Some("")
                    && !preexisting
                    && !painted
                {
                    p.write(self.bytes)?;
                    r.repasted = true;
                    start = p.now();
                    baseline = f.grid_sequence;
                    continue;
                }
                r.render = Some(Render::Cap);
                return Err(Refusal::Unconfirmed);
            }
            p.wait(25.min(self.settle - elapsed));
        }
    }
    fn retry(&self, p: &mut impl Port, r: &mut Receipt, large: bool) {
        let start = p.now();
        let mut gone = 0;
        let interval = if large { 1000 } else { 250 };
        for poll in 1..=3000 / interval {
            let due = start.saturating_add(poll * interval);
            while p.now() < due {
                p.wait(due - p.now())
            }
            if p.now().saturating_sub(start) > 3000 {
                return;
            }
            let Ok(f) = check(p, r) else { return };
            let ours = if large {
                chip(&f.screen, self.text)
            } else {
                f.draft.as_deref() == Some(self.text)
            };
            if ours {
                gone = 0;
                if r.retries == 0 {
                    if p.write(b"\r").is_err() {
                        return;
                    }
                    r.retries += 1;
                }
            } else if f.draft.as_deref().is_none_or(str::is_empty) {
                gone += 1;
                if gone == 2 {
                    return;
                }
            } else {
                return;
            }
        }
    }
}
