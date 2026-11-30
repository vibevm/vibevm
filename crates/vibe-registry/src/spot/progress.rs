//! Request-local progress vocabulary. Progress cannot carry credentials, chat names or caption text.
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, marker::PhantomData, rc::Rc, sync::Arc};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    Daemon,
    Direct,
    Resolve,
    DialogScan(u64),
    CacheHit,
    Message,
    Download,
    DocumentBytes(u64),
    Access,
    Index,
    Part(u64),
    Meta(u64),
    ChannelHandle,
}
impl Phase {
    pub fn verbose(self) -> bool {
        matches!(self, Self::Direct | Self::CacheHit | Self::DocumentBytes(_))
    }
}
pub type Reporter = Arc<dyn Fn(Phase) + Send + Sync>;
thread_local! {static SINK:RefCell<Option<Reporter>>=const{RefCell::new(None)};}
/// Installed on the thread performing a synchronous transport operation (including its block_on future).
pub struct Scope(Option<Reporter>, PhantomData<Rc<()>>);
pub fn scope(sink: Reporter) -> Scope {
    Scope(SINK.with(|s| s.replace(Some(sink))), PhantomData)
}
impl Drop for Scope {
    fn drop(&mut self) {
        SINK.with(|s| s.replace(self.0.take()));
    }
}
pub fn emit(phase: Phase) {
    let sink = SINK.with(|s| s.borrow().clone());
    if let Some(s) = sink {
        s(phase)
    }
}

pub(crate) fn enabled() -> bool {
    SINK.with(|s| s.borrow().is_some())
}
