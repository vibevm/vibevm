//! Local transport presentation; endpoint credentials never reach a buffer.
use super::data::{RepoEntry, RepoKind};
use vibe_core::spot::SpotTransportKind;

pub(super) fn valid_tracker(value: &str) -> bool {
    crate::commands::torrent_output::validate_tracker(value).is_ok()
}

impl RepoEntry {
    pub(super) fn transport_badge(&self) -> &'static str {
        if !matches!(
            self.kind,
            RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted
        ) {
            return "";
        }
        if self
            .registry
            .as_ref()
            .and_then(|r| r.spot.as_ref())
            .and_then(|s| s.data.as_ref())
            .and_then(|d| d.r#type)
            == Some(SpotTransportKind::Torrent)
        {
            "tg+bt"
        } else {
            "tg+tg"
        }
    }

    pub(super) fn badges(&self) -> String {
        let transport = self.transport_badge();
        if transport.is_empty() {
            self.kind.badge().into()
        } else {
            format!("{} {transport}", self.kind.badge())
        }
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
