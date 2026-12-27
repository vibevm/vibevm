#![deny(unsafe_code)]
use super::Error;
use std::collections::VecDeque;
#[derive(Default)]
pub struct Queue {
    pending: VecDeque<(u64, String)>,
    active: Option<(u64, String, u64)>,
    next: u64,
    idle: Option<u64>,
    generation: u64,
}
impl Queue {
    pub fn enqueue(&mut self, agent: &str) -> u64 {
        self.next += 1;
        self.pending.push_back((self.next, agent.into()));
        self.next
    }
    pub fn start(&mut self, now: u64) -> Option<u64> {
        if self.active.is_some() {
            return None;
        }
        let (id, a) = self.pending.pop_front()?;
        self.idle = None;
        self.active = Some((id, a, now));
        Some(id)
    }
    pub fn complete(&mut self, id: u64, now: u64) -> Result<(), Error> {
        self.tick(now)?;
        if self.active.as_ref().is_none_or(|a| a.0 != id) {
            return Err(Error::Cancelled);
        }
        self.active = None;
        self.idle = Some(now);
        Ok(())
    }
    pub fn tick(&mut self, now: u64) -> Result<(), Error> {
        if self
            .active
            .as_ref()
            .is_some_and(|a| now.saturating_sub(a.2) >= 60000)
        {
            self.reset();
            return Err(Error::Timeout);
        }
        if self.pending.is_empty() && self.idle.is_some_and(|t| now.saturating_sub(t) >= 120000) {
            self.reset()
        }
        Ok(())
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn reset(&mut self) {
        self.active = None;
        self.pending.clear();
        self.idle = None;
        self.generation += 1
    }
    pub fn crash(&mut self) -> Error {
        self.reset();
        Error::Crashed
    }
    pub fn abort(&mut self) {
        self.active = None
    }
    pub fn interrupt(&mut self, agent: &str) {
        self.pending.retain(|(_, a)| a != agent);
        if self.active.as_ref().is_some_and(|a| a.1 == agent) {
            self.abort()
        }
    }
    pub fn key(&mut self, agent: &str, key: &str) {
        if key == "F8" {
            self.interrupt(agent)
        }
    }
}
