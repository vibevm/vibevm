//! Request-local progress events. Never attach free-form messages, routes or credentials.
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, marker::PhantomData, path::Path, rc::Rc, sync::Arc};
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    Daemon,
    OpenRepo(String),
    ReadIndex(String),
    PackPackage(String),
    PrepareImage(String),
    UploadPackage {
        filename: String,
        part: u64,
        total: u64,
    },
    UpdateIndex {
        filename: String,
        generation: u64,
        reuse: bool,
    },
    VerifyIndex(String),
    CreateChat(String),
    ChannelHandle(String),
    DownloadPackage(String),
    DownloadAccess,
    VerifyAccess,
    PostAccess(String),
    ScanHistory(String),
    RecoverIndex(String),
    DialogScan(u64),
    Direct,
    CacheHit,
    RpcResolve,
    RpcGetMessage(u64),
    RpcDownloadDoc {
        bytes: u64,
    },
    RpcUploadDoc {
        filename: String,
        bytes: u64,
    },
    RpcEditDoc {
        msg_id: u64,
        filename: String,
        bytes: u64,
    },
    RpcEditAbout,
}
impl Phase {
    pub fn verbose(&self) -> bool {
        matches!(
            self,
            Self::Direct
                | Self::CacheHit
                | Self::RpcResolve
                | Self::RpcGetMessage(_)
                | Self::RpcDownloadDoc { .. }
                | Self::RpcUploadDoc { .. }
                | Self::RpcEditDoc { .. }
                | Self::RpcEditAbout
        )
    }
}
fn sensitive(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    ["t.me/", "telegram.me/", "tg:", "joinchat", "://"]
        .iter()
        .any(|p| s.contains(p))
        || s.trim_start().starts_with('+')
}
fn bounded(s: &str, max: usize) -> String {
    let label: String = s
        .trim()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect();
    if label.is_empty() || sensitive(&label) {
        "…".into()
    } else {
        label
    }
}
/// A display label, never a path, URL, invite or arbitrary operation payload.
pub fn safe_label(s: &str) -> String {
    if s.contains(['/', '\\']) || sensitive(s) {
        "…".into()
    } else {
        bounded(s, 96)
    }
}
/// Extract a leaf from a host path, also treating foreign-platform separators as boundaries.
pub fn safe_basename(path: &Path) -> String {
    if sensitive(&path.to_string_lossy()) {
        return "…".into();
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.rsplit(['/', '\\']).next())
        .map(|s| bounded(s, 128))
        .unwrap_or_else(|| "…".into())
}
pub fn coordinate(group: &str, name: &str, version: &str) -> String {
    format!(
        "{}/{}@{}",
        safe_label(group),
        safe_label(name),
        safe_label(version)
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_context_is_not_a_route_or_a_path() {
        for route in [
            "https://t.me/+private",
            "t.me/joinchat/example",
            "tg://join?invite=example",
        ] {
            assert_eq!(safe_label(route), "…");
            assert_eq!(safe_basename(route.as_ref()), "…");
        }
        assert_eq!(
            safe_basename(Path::new(r"C:\scratch\private\cover.png")),
            "cover.png"
        );
        assert_eq!(
            safe_basename(Path::new("/home/demo/image.png")),
            "image.png"
        );
        assert_eq!(safe_label("chat\nname"), "chatname");
        assert_eq!(
            safe_basename(Path::new(&"é".repeat(200))).chars().count(),
            128
        );
    }
}
