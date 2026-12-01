//! Cache-only profile enrichment. Never opens a transport or starts a daemon.
use super::{
    data::{RepoEntry, RepoKind},
    repo_card::RepoCard,
};
use vibe_registry::spot::{
    accounts::AccountManager,
    peers::{CachedHead, strip_head_pointer},
    transport::PeerId,
};

pub(super) struct Snapshot {
    pub accounts: Vec<String>,
    pub title: Option<String>,
    pub about: Option<String>,
    pub generation: Option<u64>,
    pub packages: Option<usize>,
    pub bytes: Option<u64>,
}
impl Snapshot {
    pub(super) fn load(repo: &RepoEntry) -> Option<Self> {
        let settings = vibe_core::settings::settings_dir()?;
        let manager = AccountManager::from_settings_dir(settings);
        let mut accounts = vec!["default".into()];
        accounts.extend(manager.list_accounts().ok()?.into_iter().map(|a| a.alias));
        accounts.sort();
        accounts.dedup();
        let mut out = Self {
            accounts,
            title: None,
            about: None,
            generation: None,
            packages: None,
            bytes: None,
        };
        let Some((account, peer)) = repo.account_id.as_ref().zip(repo.peer_id.as_ref()) else {
            return Some(out);
        };
        let peer = PeerId(peer.clone());
        out.bytes = manager.layout().peer_cache_bytes(account, &peer).ok();
        let dir = manager.layout().peer_cache_dir(account, &peer).ok()?;
        let file = match repo.kind {
            RepoKind::SpotRaw => "raw-head.json",
            RepoKind::SpotEncrypted => "head.json",
            _ => "plain-head.json",
        };
        let path = dir.join(file);
        if !std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
        {
            return Some(out);
        }
        if let Ok(bytes) = std::fs::read(path)
            && let Ok(head) = serde_json::from_slice::<CachedHead>(&bytes)
            && head.peer.id == peer
            && repo.repo_id.as_ref() == Some(&head.snapshot.repo_id)
            && head.snapshot.validate(repo.repo_id.as_deref()).is_ok()
        {
            out.title = Some(head.peer.title);
            out.about = strip_head_pointer(&head.peer.about).ok();
            out.generation = Some(head.snapshot.generation);
            out.packages = Some(head.snapshot.entries.len());
        }
        Some(out)
    }
    pub(super) fn apply(self, card: &mut RepoCard) {
        card.accounts = self.accounts;
        if !card.accounts.contains(&card.fields.account) {
            card.accounts.push(card.fields.account.clone());
        }
        // A late cache read must not overwrite edits made while it was loading.
        if card.accept_cached_metadata
            && card.fields.title == card.original.title
            && let Some(title) = self.title
        {
            card.fields.title = title.clone();
            card.original.title = title;
        }
        if card.accept_cached_metadata
            && card.fields.about == card.original.about
            && let Some(about) = self.about
        {
            card.fields.about = about.clone();
            card.original.about = about;
        }
        card.generation = self.generation;
        card.packages = self.packages.or(card.packages);
        card.cache_bytes = self.bytes;
    }
}

/// Only explicitly configured data endpoints are shown; inherited chat links stay private.
pub(super) fn data_endpoint(repo: &RepoEntry) -> Option<String> {
    let data = repo.registry.as_ref()?.spot.as_ref()?.data.as_ref()?;
    let url = data.url.as_deref()?;
    Some(crate::commands::torrent_output::safe_tracker(url))
}
