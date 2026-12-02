//! Private per-account peer metadata, distinct from the disposable message archive.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::{DecodedLivePeer, PeerId, PeerInfo, PeerKind};
use crate::spot::accounts::{AccountManager, SpotAccountError};
use grammers_session::types::{DcOption, PeerId as GPeerId, PeerInfo as GPeerInfo, UpdatesState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Serialize, Deserialize)]
pub struct CachedDialogEntry {
    pub channel_id: i64,
    pub access_hash: Option<i64>,
    pub peer_id: PeerId,
    pub kind: PeerKind,
    pub title: String,
    pub username: Option<String>,
    pub updated_unix: i64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistentPeerCache {
    pub schema: u32,
    pub home_dc: Option<i32>,
    pub dc_options: BTreeMap<i32, DcOption>,
    pub peer_infos: Vec<(GPeerId, GPeerInfo)>,
    pub updates_state: Option<UpdatesState>,
    pub dialogs: BTreeMap<i64, CachedDialogEntry>,
    pub usernames: BTreeMap<String, CachedDialogEntry>,
}
impl Default for PersistentPeerCache {
    fn default() -> Self {
        Self {
            schema: 1,
            home_dc: None,
            dc_options: Default::default(),
            peer_infos: Vec::new(),
            updates_state: None,
            dialogs: Default::default(),
            usernames: Default::default(),
        }
    }
}
impl PersistentPeerCache {
    pub(super) fn remember(&mut self, p: &PeerInfo) {
        let (id, hash) = match DecodedLivePeer::parse(&p.id) {
            Ok(DecodedLivePeer::Channel { id, access_hash }) => (id, Some(access_hash)),
            Ok(DecodedLivePeer::BasicChat { id }) => (id, None),
            _ => return,
        };
        let entry = CachedDialogEntry {
            channel_id: id,
            access_hash: hash,
            peer_id: p.id.clone(),
            kind: p.kind,
            title: p.title.clone(),
            username: p.username.clone(),
            updated_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64),
        };
        self.usernames
            .retain(|_, v| v.peer_id != p.id && !(v.channel_id == id && v.kind == p.kind));
        if let Some(u) = &entry.username {
            self.usernames.insert(u.to_ascii_lowercase(), entry.clone());
        }
        self.dialogs.insert(id, entry);
    }
}
/// Persistence capability scoped to an enrolled local account.
/// ```
/// use vibe_registry::spot::{accounts::AccountManager,transport::PeerCacheStorage};
/// # fn inspect(m: &AccountManager) {
/// let _storage: &dyn PeerCacheStorage=m;
/// # }
/// ```
pub trait PeerCacheStorage: Send + Sync {
    fn load(&self, id: &str) -> Result<PersistentPeerCache, SpotAccountError>;
    fn save(&self, id: &str, cache: &PersistentPeerCache) -> Result<(), SpotAccountError>;
}
impl PeerCacheStorage for AccountManager {
    fn load(&self, id: &str) -> Result<PersistentPeerCache, SpotAccountError> {
        self.load_peer_metadata(id)
    }
    fn save(&self, id: &str, cache: &PersistentPeerCache) -> Result<(), SpotAccountError> {
        self.save_peer_metadata(id, cache)
    }
}
