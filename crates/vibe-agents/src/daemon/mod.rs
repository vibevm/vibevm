#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A13-daemon-pty#sessions");
pub mod history;

use crate::term::Terminal;
use std::{
    io,
    sync::{Arc, Mutex},
};
pub trait Session: Send {
    fn write(&mut self, data: &[u8]) -> io::Result<usize>;
    fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()>;
    fn exited(&mut self) -> io::Result<bool>;
    fn screen(&self) -> Arc<Mutex<Terminal>>;
}
pub mod shell;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;
