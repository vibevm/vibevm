#![deny(unsafe_code)]
mod engine;
pub mod gate;
pub mod holds;
pub mod offload;
pub mod policy;
#[cfg(test)]
mod tests;
use crate::AttentionState;
pub use engine::*;
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMode {
    #[default]
    Insert,
    SubmitNow,
}
#[derive(Clone, Debug)]
pub struct Request {
    pub id: String,
    pub text: String,
    pub mode: DeliveryMode,
    pub human: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    NoProcess,
    NotWritable,
    Cancelled,
    BindingChanged,
    UnseenApproval,
    Empty,
    Storage,
    Permission,
    CompetingInput,
    Unconfirmed,
    Busy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    Unknown,
    Working,
    Asking,
    Interrupted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Render {
    Draft,
    Quiet,
    Cap,
}
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub request_id: String,
    pub incarnation: u64,
    pub generation: u64,
    pub baseline_working_sequence: u64,
    pub input_accepted: bool,
    pub turn_started: bool,
    pub paste_at: Option<u64>,
    pub render: Option<Render>,
    pub submitted_at: Option<u64>,
    pub withheld_for: Option<Refusal>,
    pub held: Option<Hold>,
    pub prompt_human: bool,
    pub repasted: bool,
    pub retries: u8,
}
impl Receipt {
    pub fn notice(&self, ru: bool) -> Option<&'static str> {
        if self.withheld_for.is_some() {
            Some(if ru {
                "вставлено, не отправлено"
            } else {
                "inserted, not sent"
            })
        } else if self.prompt_human {
            Some(if ru {
                "Состояние неизвестно. Вставить?"
            } else {
                "Unknown state. Insert?"
            })
        } else {
            None
        }
    }
    pub fn persist(&self, path: &std::path::Path) -> std::io::Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}
/// A sample from the current pane, taken under the same input fence as writes.
/// `draft` is the complete composer text, Some("") only for a known empty composer.
#[derive(Clone)]
pub struct Frame {
    pub state: AttentionState,
    pub incarnation: u64,
    pub generation: u64,
    pub working_sequence: u64,
    pub grid_sequence: u64,
    pub screen: String,
    pub draft: Option<String>,
    pub quiet_ack: bool,
    pub unseen_approval: bool,
}
pub trait Port {
    fn now(&self) -> u64;
    fn frame(&mut self) -> Result<Frame, Refusal>;
    /// Wait for output or the specified deadline, advancing the monotonic clock.
    fn wait(&mut self, ms: u64);
    /// Drain human input reports observed since the previous read.
    fn input(&mut self) -> Vec<Vec<u8>>;
    fn structured(&mut self, request: &Request) -> Result<bool, Refusal>;
    fn write(&mut self, bytes: &[u8]) -> Result<(), Refusal>;
    fn save(&mut self, receipt: &Receipt) -> Result<(), Refusal>;
}
