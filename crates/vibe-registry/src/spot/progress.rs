//! Request-local progress events. Never attach free-form messages, routes or credentials.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#DISPLAY");
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, marker::PhantomData, path::Path, rc::Rc, sync::Arc};
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    Daemon,
    OpenRepo(String),
    ConnectedChat {
        #[serde(default)]
        repo: Option<String>,
        chat: String,
    },
    #[serde(deserialize_with = "legacy_context")]
    ReadIndex {
        repo: String,
        #[serde(default)]
        chat: Option<String>,
    },
    PackPackage(String),
    /// One-based position of the package being processed.
    BatchItem {
        index: usize,
        total: usize,
        package: String,
    },
    /// Planned inter-package pause, independent of server-mandated flood waits.
    BatchDelay {
        millis: u64,
        next_index: usize,
        total: usize,
    },
    PrepareImage(String),
    TransferProgress {
        upload: bool,
        filename: String,
        done: u64,
        total: u64,
    },
    FloodWait {
        seconds: u32,
    },
    UploadPackage {
        #[serde(default)]
        bytes: Option<u64>,
        filename: String,
        #[serde(default)]
        chat: Option<String>,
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
    #[serde(deserialize_with = "legacy_context")]
    PostAccess {
        filename: String,
        #[serde(default)]
        chat: Option<String>,
    },
    #[serde(deserialize_with = "legacy_context")]
    ScanHistory {
        repo: String,
        #[serde(default)]
        chat: Option<String>,
    },
    #[serde(deserialize_with = "legacy_context")]
    RecoverIndex {
        repo: String,
        #[serde(default)]
        chat: Option<String>,
    },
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
// Earlier daemons sent a bare string for these four events.
fn legacy_context<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<(String, Option<String>), D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Context {
        Legacy(String),
        Named {
            #[serde(alias = "filename")]
            repo: String,
            #[serde(default)]
            chat: Option<String>,
        },
    }
    Ok(match Context::deserialize(d)? {
        Context::Legacy(s) => (s, None),
        Context::Named { repo, chat } => (repo, chat),
    })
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
pub fn peer_display_name(title: &str, username: Option<&str>) -> Option<String> {
    let title = safe_label(title);
    let username = username.filter(|u| {
        !u.is_empty() && u.len() <= 32 && u.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    });
    match (title.as_str(), username) {
        ("…", None) => None,
        ("…", Some(u)) => Some(format!("@{u}")),
        (_, None) => Some(title),
        (_, Some(u)) => {
            let label = bounded(&format!("{title} (@{u})"), 96);
            (label != "…").then_some(label)
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RepoContext {
    pub repo: String,
    pub chat: Option<String>,
}
impl RepoContext {
    pub fn new(repo: &str, title: &str, username: Option<&str>) -> Self {
        Self {
            repo: safe_label(repo),
            chat: peer_display_name(title, username),
        }
    }
    pub(crate) fn read_index(&self) {
        emit(Phase::ReadIndex {
            repo: self.repo.clone(),
            chat: self.chat.clone(),
        });
    }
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
    fn peer_names_are_optional_and_bounded() {
        let display = peer_display_name;
        assert_eq!(
            display("Team", Some("demo_42")).as_deref(),
            Some("Team (@demo_42)")
        );
        assert_eq!(display("Te\n\u{202e}am", None).as_deref(), Some("Team"));
        for unsafe_title in ["", "…", "https://t.me/+private", "/private/path"] {
            assert_eq!(
                display(unsafe_title, Some("demo")).as_deref(),
                Some("@demo")
            );
            assert_eq!(display(unsafe_title, None), None);
        }
        for bad in ["", "a-b", "a/b", "非", &"x".repeat(33)] {
            assert_eq!(display("Team", Some(bad)).as_deref(), Some("Team"));
        }
        assert_eq!(
            display(&"я".repeat(96), Some("demo"))
                .unwrap()
                .chars()
                .count(),
            96
        );
    }
    #[test]
    fn older_ipc_progress_without_chat_still_decodes() {
        for (tag, key) in [
            ("ReadIndex", "repo"),
            ("ScanHistory", "repo"),
            ("RecoverIndex", "repo"),
            ("PostAccess", "filename"),
        ] {
            let old: Phase = serde_json::from_value(serde_json::json!({tag:"demo"})).unwrap();
            let v = serde_json::to_value(old).unwrap();
            assert_eq!(v[tag][key], "demo");
            assert!(v[tag]["chat"].is_null());
            let value = serde_json::json!({tag:{key:"demo","chat":"Team"}});
            let phase: Phase = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(phase).unwrap(), value);
        }
        let old: Phase =
            serde_json::from_str(r#"{"UploadPackage":{"filename":"a","part":1,"total":1}}"#)
                .unwrap();
        assert!(matches!(
            old,
            Phase::UploadPackage {
                bytes: None,
                chat: None,
                ..
            }
        ));
    }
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
