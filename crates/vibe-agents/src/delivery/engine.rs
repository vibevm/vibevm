#![deny(unsafe_code)]
use super::*;
use std::{collections::VecDeque, path::PathBuf};
use vibe_mux::term::{Terminal, input::sanitize};
#[derive(Default)]
pub struct DeliveryQueue(VecDeque<Request>);
impl DeliveryQueue {
    pub fn list(&self) -> &VecDeque<Request> {
        &self.0
    }
    pub fn edit(&mut self, i: usize, text: String) -> Option<()> {
        self.0.get_mut(i)?.text = text;
        Some(())
    }
    pub fn cancel(&mut self, i: usize) -> Option<Request> {
        self.0.remove(i)
    }
    pub fn shift(&mut self, i: usize, up: bool) -> Option<()> {
        let j = if up {
            i.checked_sub(1)?
        } else {
            i.checked_add(1)?
        };
        self.0.get(i)?;
        self.0.get(j)?;
        self.0.swap(i, j);
        Some(())
    }
    pub fn exit(&mut self, ru: bool) -> Option<(Vec<Request>, &'static str)> {
        if self.0.is_empty() {
            return None;
        }
        Some((
            self.0.drain(..).collect(),
            if ru {
                "Агент завершился. Очередь перенесена в Карман"
            } else {
                "Agent exited. Queue moved to Pocket"
            },
        ))
    }
}
/// One engine per bound process. Retire the queue before replacing the process.
pub struct DeliveryEngine {
    pub queue: DeliveryQueue,
    pub threshold: usize,
    pub settle_ms: u64,
    cursor: bool,
    root: PathBuf,
    pty: String,
    binding: Option<(u64, u64)>,
    staged: Vec<(String, offload::Staged)>,
}
impl DeliveryEngine {
    pub fn new(pty: &str, root: PathBuf, provider: &str) -> Self {
        let cursor = matches!(provider, "cursor" | "cursor-agent");
        Self {
            pty: pty.into(),
            root,
            threshold: 32768,
            settle_ms: if cursor { 2000 } else { 1500 },
            cursor,
            queue: DeliveryQueue::default(),
            binding: None,
            staged: Vec::new(),
        }
    }
    pub fn turn_end(&mut self, id: &str) -> std::io::Result<()> {
        while let Some(i) = self.staged.iter().position(|(key, _)| key == id) {
            self.staged.swap_remove(i).1.turn_end()?
        }
        Ok(())
    }
    pub fn deliver(
        &mut self,
        p: &mut impl Port,
        stops: &holds::TurnStopRegister,
        req: Request,
    ) -> Result<Receipt, Refusal> {
        self.attempt(p, stops, req, false)
    }
    /// Drive one item on each idle notification; never paste a second item on an
    /// unsubmitted composer. An early refusal keeps the head editable.
    pub fn on_idle(
        &mut self,
        p: &mut impl Port,
        stops: &holds::TurnStopRegister,
    ) -> Result<Option<Receipt>, Refusal> {
        let Some(req) = self.queue.0.front().cloned() else {
            return Ok(None);
        };
        if p.frame()?.state != AttentionState::Idle {
            return Ok(None);
        }
        self.attempt(p, stops, req, true).map(Some)
    }
    fn attempt(
        &mut self,
        p: &mut impl Port,
        stops: &holds::TurnStopRegister,
        req: Request,
        queued: bool,
    ) -> Result<Receipt, Refusal> {
        use AttentionState::*;
        let f = p.frame()?;
        if f.state == Exited {
            return Err(Refusal::NoProcess);
        }
        if f.unseen_approval {
            return Err(Refusal::UnseenApproval);
        }
        let key = (f.incarnation, f.generation);
        if *self.binding.get_or_insert(key) != key {
            return Err(Refusal::BindingChanged);
        }
        let mut r = Receipt {
            request_id: req.id.clone(),
            incarnation: f.incarnation,
            generation: f.generation,
            baseline_working_sequence: f.working_sequence,
            ..Default::default()
        };
        r.held = if stops.holding(&self.pty, p.now()) {
            Some(Hold::Interrupted)
        } else if crate::readiness::dialog::dialog(&f.screen).is_some() {
            Some(Hold::Asking)
        } else {
            match f.state {
                Idle if queued || self.queue.0.is_empty() => None,
                Working | Idle => Some(Hold::Working),
                Asking => Some(Hold::Asking),
                _ => Some(Hold::Unknown),
            }
        };
        if let Some(reason) = r.held {
            r.prompt_human = req.human && reason == Hold::Unknown;
            if !queued {
                self.queue.0.push_back(req)
            }
            p.save(&r)?;
            return Ok(r);
        }
        let text = sanitize(&req.text);
        if text.is_empty() {
            return Err(Refusal::Empty);
        }
        p.input();
        if p.structured(&req)? {
            if queued {
                self.queue.0.pop_front();
            }
            r.input_accepted = true;
            if req.mode == DeliveryMode::SubmitNow {
                r.submitted_at = Some(p.now())
            }
            p.save(&r)?;
            return Ok(r);
        }
        let staged = if text.len() > self.threshold {
            Some(offload::stage(&self.root, p.now(), &text).map_err(|_| Refusal::Storage)?)
        } else {
            None
        };
        let text = staged.as_ref().map_or(text, |s| s.link.clone());
        let bytes = Terminal::new(2, 1, 0).paste_forced(&text, true).concat();
        let initial = match gate::check(p, &mut r).and_then(|frame| {
            if queued && frame.draft.as_deref().is_some_and(|s| !s.is_empty()) {
                return Err(Refusal::Busy);
            }
            p.write(&bytes)?;
            Ok(frame)
        }) {
            Ok(f) => f,
            Err(e) => {
                if let Some(s) = staged {
                    let _ = s.turn_end();
                }
                return Err(e);
            }
        };
        if queued {
            self.queue.0.pop_front();
        }
        if let Some(s) = staged {
            self.staged.push((req.id, s))
        }
        r.input_accepted = true;
        r.paste_at = Some(p.now());
        p.save(&r)?;
        let submit = req.mode == DeliveryMode::SubmitNow;
        let paste = gate::Paste {
            text: &text,
            bytes: &bytes,
            cursor: self.cursor,
            settle: self.settle_ms,
            initial,
            submit,
        };
        if let Err(e) = paste.run(p, &mut r)
            && submit
            && r.submitted_at.is_none()
        {
            r.withheld_for = Some(e)
        }
        p.save(&r)?;
        Ok(r)
    }
}
