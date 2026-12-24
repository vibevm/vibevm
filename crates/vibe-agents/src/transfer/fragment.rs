#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Code,
    #[default]
    Output,
    Reply,
    Path,
    Commit,
    Link,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub source_kind: SourceKind,
    pub agent_id: Option<String>,
    pub host: Option<String>,
    pub turn_id: Option<String>,
    pub path: Option<String>,
    pub line_range: Option<(u32, u32)>,
    pub url: Option<String>,
    pub terminal_title: Option<String>,
    pub captured_at_ms: u64,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Fragment {
    pub text: String,
    pub provenance: Provenance,
    pub secret: bool,
}
impl Fragment {
    pub fn output(transcript: &str, as_shown: Option<&str>, provenance: Provenance) -> Self {
        Self {
            text: as_shown.unwrap_or(transcript).into(),
            provenance,
            secret: false,
        }
    }
    pub fn quoted(&self, text: String) -> Self {
        Self {
            text,
            provenance: self.provenance.clone(),
            secret: self.secret,
        }
    }
}
