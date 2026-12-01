//! A bounded challenge bridge; lost UI, lost reply and poisoned state all deny.
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::Duration,
};
use vibe_registry::spot::{
    daemon::{TtyConfirmHandler, WriteOpSummary},
    transport::TelegramError,
};

static NEXT_PROMPT: AtomicU64 = AtomicU64::new(1);

type Reply = Option<Option<String>>;
// Deliberately no Debug implementation on any type that can contain a PIN.
pub(super) struct GateBridge {
    prompts: SyncSender<GatePrompt>,
    alive: Arc<AtomicBool>,
}
impl GateBridge {
    pub fn new(prompts: SyncSender<GatePrompt>, alive: Arc<AtomicBool>) -> Self {
        Self { prompts, alive }
    }
}
impl TtyConfirmHandler for GateBridge {
    fn confirm_challenge(
        &self,
        summary: &WriteOpSummary,
        pin_required: bool,
    ) -> Result<Reply, TelegramError> {
        if !self.alive.load(Ordering::Acquire) {
            return Ok(None);
        }
        let (reply, receive) = mpsc::sync_channel(1);
        let prompt = GatePrompt {
            id: NEXT_PROMPT.fetch_add(1, Ordering::Relaxed),
            summary: summary.clone(),
            pin_required,
            approve: false,
            pin: String::new(),
            reply: Some(reply),
        };
        // Never block a producer while waiting for the UI to accept another prompt.
        if self.prompts.try_send(prompt).is_err() {
            return Ok(None);
        }
        Ok(wait_reply(receive, &self.alive, pin_required))
    }
}
fn wait_reply(receive: Receiver<Reply>, alive: &AtomicBool, pin_required: bool) -> Reply {
    loop {
        if !alive.load(Ordering::Acquire) {
            return None;
        }
        match receive.recv_timeout(Duration::from_millis(100)) {
            Ok(value) => {
                if !alive.load(Ordering::Acquire) {
                    return None;
                }
                return value
                    .filter(|pin| !pin_required || pin.as_ref().is_some_and(|p| !p.is_empty()));
            }
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

pub(in crate::commands::workspace_tui) struct GatePrompt {
    pub id: u64,
    pub summary: WriteOpSummary,
    pub pin_required: bool,
    pub approve: bool,
    pin: String,
    reply: Option<SyncSender<Reply>>,
}
impl GatePrompt {
    /// A fresh rendered action belongs to exactly one challenge, not its successor.
    pub fn mouse_action(&mut self, prompt: u64, approve: bool) -> bool {
        if self.id != prompt || self.reply.is_none() {
            return false;
        }
        if approve && self.pin_required && self.pin.is_empty() {
            return false;
        }
        self.finish(approve)
    }

    pub fn masked_pin(&self) -> String {
        "•".repeat(self.pin.chars().count())
    }
    pub fn key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => return self.finish(false),
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                self.approve = !self.approve
            }
            KeyCode::Enter => {
                if self.approve && self.pin_required && self.pin.is_empty() {
                    return false;
                }
                return self.finish(self.approve);
            }
            KeyCode::Backspace if self.pin_required => {
                self.pin.pop();
            }
            KeyCode::Char(c)
                if self.pin_required
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !c.is_control()
                    && self.pin.chars().count() < 128 =>
            {
                self.pin.push(c)
            }
            _ => {}
        }
        false
    }
    fn finish(&mut self, approve: bool) -> bool {
        let pin = std::mem::take(&mut self.pin);
        let value = if approve {
            Some(self.pin_required.then_some(pin))
        } else {
            None
        };
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(value);
        }
        true
    }
}
impl Drop for GatePrompt {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(None);
        }
    }
}
