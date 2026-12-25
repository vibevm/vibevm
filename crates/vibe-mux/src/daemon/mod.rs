#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A13-daemon-pty#sessions");
pub mod history;

pub use crate::term::TermSize;
use crate::term::Terminal;
use std::{
    io,
    sync::{Arc, Mutex},
};
pub mod admission;
pub mod service;
#[derive(Default, Debug, Clone)]
pub enum SessionOrigin {
    #[default]
    Tui,
    Cli,
    Mcp,
    Remote,
    External,
    Coordinator {
        parent_id: String,
    },
}
#[derive(Default, Debug, Clone)]
pub struct SessionMeta {
    pub origin: SessionOrigin,
    pub unacknowledged: bool,
    pub kind: String,
    pub parent_id: Option<String>,
    pub metadata: std::collections::BTreeMap<String, serde_json::Value>,
}
pub trait Session: Send {
    fn interrupt(&mut self) -> io::Result<()> {
        match self.write(&[3])? {
            1 => Ok(()),
            _ => Err(io::ErrorKind::WriteZero.into()),
        }
    }
    fn output_seq(&self) -> u64 {
        self.screen()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .output_seq
    }
    fn last_output_at(&self) -> Option<std::time::Instant> {
        self.screen()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_output_at
    }
    fn echo_enabled(&self) -> io::Result<Option<bool>> {
        Ok(None)
    }
    fn export_handover(&self) -> io::Result<Option<serde_json::Value>> {
        Ok(None)
    }
    fn foreground(&self) -> io::Result<Option<String>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn write(&mut self, data: &[u8]) -> io::Result<usize>;
    fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()>;
    fn resize_size(&mut self, size: TermSize) -> io::Result<()> {
        self.resize(size.cols, size.rows)
    }
    fn exited(&mut self) -> io::Result<bool>;
    fn screen(&self) -> Arc<Mutex<Terminal>>;
}
#[cfg(unix)]
pub mod endpoint;
pub mod observe;
pub mod pastes;
pub mod record;
#[cfg(unix)]
pub mod runtime;
#[cfg(all(test, unix))]
mod runtime_tests;
pub mod shell;
pub mod spawn;
pub mod transport;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;
