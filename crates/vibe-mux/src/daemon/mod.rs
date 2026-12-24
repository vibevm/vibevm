#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A13-daemon-pty#sessions");
pub mod history;

use crate::term::Terminal;
use std::{
    io,
    sync::{Arc, Mutex},
};
pub mod admission;
pub mod service;
pub trait Session: Send {
    fn foreground(&self) -> io::Result<Option<String>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn write(&mut self, data: &[u8]) -> io::Result<usize>;
    fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()>;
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
