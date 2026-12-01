//! Local Telegram daemon protocol and authorization.
pub mod guard;
pub mod protocol;
pub use guard::{DenyAllWriteGate, GateDecision, TtyChallengeGate, WriteConfirmGate};
pub use protocol::*;
mod batch_scope;
mod client;
mod frame;
mod rpc;
mod server;
pub use client::{DaemonTelegramTransport, TtyConfirmHandler};
pub use server::DaemonServer;
