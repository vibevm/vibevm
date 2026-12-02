//! Live `grammers`/MTProto API configuration, serializable `Session` storage,
//! peer-ID encoding, and secret-free RPC error mapping (`PROP-086#SPOT-TRANSPORT`,
//! `PROP-088#TG-ACCOUNT`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT");

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use grammers_mtsender::InvocationError;
use grammers_session::types::{
    ChannelState, DcOption, PeerAuth, PeerId as GPeerId, PeerInfo as GPeerInfo, PeerRef,
    UpdateState, UpdatesState,
};
use grammers_session::{BoxFuture, Session, SessionData};
use grammers_tl_types as tl;
use serde::{Deserialize, Serialize};

use super::{DEFAULT_ABOUT_LIMIT, PeerId, SessionToken, TelegramError};

const SESSION_PREFIX: &str = "vibe-grammers-v1:";

/// Built-in default Telegram MTProto client API ID (overridable via `app.toml` or env).
pub const DEFAULT_TG_API_ID: i32 = 2040;
/// Built-in default Telegram MTProto client API hash (overridable via `app.toml` or env).
pub const DEFAULT_TG_API_HASH: &str = "b18441a1ff607e10a989891a5462e627";

/// Telegram MTProto client API credentials (redacted in `Debug`/`Display`).
#[derive(Clone, PartialEq, Eq)]
pub struct GrammersApiConfig {
    pub api_id: i32,
    pub api_hash: String,
}

impl Default for GrammersApiConfig {
    fn default() -> Self {
        Self {
            api_id: DEFAULT_TG_API_ID,
            api_hash: DEFAULT_TG_API_HASH.to_string(),
        }
    }
}

impl fmt::Debug for GrammersApiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrammersApiConfig")
            .field("api_id", &self.api_id)
            .field("api_hash", &"[REDACTED]")
            .finish()
    }
}

impl fmt::Display for GrammersApiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GrammersApiConfig(api_id={}, api_hash=[REDACTED])",
            self.api_id
        )
    }
}

#[derive(Deserialize)]
struct AppToml {
    api_id: i32,
    api_hash: String,
}

impl GrammersApiConfig {
    /// Load `api_id` and `api_hash` with precedence:
    /// 1. `VIBE_TG_API_ID` / `VIBE_TG_API_HASH` environment variables;
    /// 2. `$VIBE_SETTINGS/tg/private/app.toml`;
    /// 3. built-in defaults (`DEFAULT_TG_API_ID` / `DEFAULT_TG_API_HASH`).
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "ambient-env: `VIBE_TG_API_ID` and `VIBE_TG_API_HASH` are the explicit operator-supplied live Telegram API credentials permitted alongside `$VIBE_SETTINGS/tg/private/app.toml` (PROP-088#TG-ACCOUNT)"
    )]
    pub fn load(settings_dir: &Path) -> Result<Self, TelegramError> {
        if let (Ok(id_raw), Ok(hash)) = (
            std::env::var("VIBE_TG_API_ID"),
            std::env::var("VIBE_TG_API_HASH"),
        ) && !id_raw.trim().is_empty()
            && !hash.trim().is_empty()
        {
            let api_id = id_raw.trim().parse::<i32>().map_err(|_| {
                TelegramError::Internal("VIBE_TG_API_ID must be a valid 32-bit integer".into())
            })?;
            if api_id <= 0 {
                return Err(TelegramError::Internal(
                    "VIBE_TG_API_ID must be a positive 32-bit integer".into(),
                ));
            }
            return Ok(Self {
                api_id,
                api_hash: hash.trim().to_string(),
            });
        }
        let app_file = settings_dir.join("tg").join("private").join("app.toml");
        if app_file.is_file() {
            let text = fs::read_to_string(&app_file).map_err(|e| {
                TelegramError::Internal(format!("reading Telegram app config: {e}"))
            })?;
            let parsed: AppToml = toml::from_str(&text)
                .map_err(|_| TelegramError::Internal("invalid Telegram app.toml".into()))?;
            if parsed.api_id <= 0 || parsed.api_hash.trim().is_empty() {
                return Err(TelegramError::Internal(
                    "Telegram app.toml requires positive api_id and non-empty api_hash".into(),
                ));
            }
            return Ok(Self {
                api_id: parsed.api_id,
                api_hash: parsed.api_hash.trim().to_string(),
            });
        }
        Ok(Self::default())
    }
}

/// Pure-Rust serializable `grammers` session snapshot stored inside Vibe's `SessionToken`.
#[derive(Clone, Serialize, Deserialize)]
pub struct SerializableSessionData {
    pub home_dc: i32,
    pub dc_options: BTreeMap<i32, DcOption>,
    pub peer_infos: Vec<(GPeerId, GPeerInfo)>,
    pub updates_state: UpdatesState,
}

impl Default for SerializableSessionData {
    fn default() -> Self {
        let base = SessionData::default();
        Self {
            home_dc: base.home_dc,
            dc_options: base.dc_options.into_iter().collect(),
            peer_infos: Vec::new(),
            updates_state: base.updates_state,
        }
    }
}

/// Thread-safe `grammers_session::Session` backed by `SerializableSessionData`.
#[derive(Default)]
pub struct GrammersSessionStore(
    Mutex<SerializableSessionData>,
    Mutex<super::PersistentPeerCache>,
);

#[derive(Debug)]
pub struct SessionStoreError;

impl fmt::Display for SessionStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Telegram session store lock poisoned")
    }
}

impl std::error::Error for SessionStoreError {}

impl GrammersSessionStore {
    pub(super) fn hydrate(&self, c: super::PersistentPeerCache) -> Result<(), TelegramError> {
        let mut d = self.0.lock().map_err(|_| TelegramError::Disconnected)?;
        if let Some(home) = c.home_dc {
            d.home_dc = home;
        }
        d.dc_options.extend(c.dc_options.clone());
        if !c.peer_infos.is_empty() {
            d.peer_infos = c.peer_infos.clone();
        }
        if let Some(u) = &c.updates_state {
            d.updates_state = u.clone();
        }
        *self.1.lock().map_err(|_| TelegramError::Disconnected)? = c;
        Ok(())
    }
    pub(super) fn snapshot_cache(&self) -> Result<super::PersistentPeerCache, TelegramError> {
        let d = self.0.lock().map_err(|_| TelegramError::Disconnected)?;
        let mut c = self
            .1
            .lock()
            .map_err(|_| TelegramError::Disconnected)?
            .clone();
        c.home_dc = Some(d.home_dc);
        c.dc_options = d.dc_options.clone();
        c.peer_infos = d.peer_infos.clone();
        c.updates_state = Some(d.updates_state.clone());
        Ok(c)
    }
    pub(super) fn remember(&self, p: &super::PeerInfo) -> Result<(), TelegramError> {
        self.1
            .lock()
            .map_err(|_| TelegramError::Disconnected)?
            .remember(p);
        Ok(())
    }
    pub(super) fn cached_channel(&self, id: i64) -> Option<DecodedLivePeer> {
        let c = self.1.lock().ok()?;
        let entry = c.dialogs.get(&id)?;
        Some(DecodedLivePeer::Channel {
            id,
            access_hash: entry.access_hash?,
        })
    }
    pub fn from_token(token: &SessionToken) -> Result<Self, TelegramError> {
        let b64 = token
            .0
            .strip_prefix(SESSION_PREFIX)
            .ok_or(TelegramError::SessionRevoked)?;
        let raw = STANDARD
            .decode(b64)
            .map_err(|_| TelegramError::SessionRevoked)?;
        let data: SerializableSessionData =
            serde_json::from_slice(&raw).map_err(|_| TelegramError::SessionRevoked)?;
        Ok(Self(Mutex::new(data), Mutex::default()))
    }

    pub fn to_token(&self) -> Result<SessionToken, TelegramError> {
        let guard = self
            .0
            .lock()
            .map_err(|_| TelegramError::Internal("session store lock poisoned".into()))?;
        let raw = serde_json::to_vec(&*guard)
            .map_err(|e| TelegramError::Internal(format!("serializing session: {e}")))?;
        Ok(SessionToken(format!(
            "{SESSION_PREFIX}{}",
            STANDARD.encode(raw)
        )))
    }
}

impl Session for GrammersSessionStore {
    type Error = SessionStoreError;

    fn home_dc_id(&self) -> Result<i32, Self::Error> {
        Ok(self.0.lock().map_err(|_| SessionStoreError)?.home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            self.0.lock().map_err(|_| SessionStoreError)?.home_dc = dc_id;
            Ok(())
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Self::Error> {
        Ok(self
            .0
            .lock()
            .map_err(|_| SessionStoreError)?
            .dc_options
            .get(&dc_id)
            .cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), Self::Error>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            self.0
                .lock()
                .map_err(|_| SessionStoreError)?
                .dc_options
                .insert(dc_option.id, dc_option);
            Ok(())
        })
    }

    fn peer(&self, peer: GPeerId) -> BoxFuture<'_, Result<Option<GPeerInfo>, Self::Error>> {
        Box::pin(async move {
            let guard = self.0.lock().map_err(|_| SessionStoreError)?;
            Ok(guard
                .peer_infos
                .iter()
                .find(|(id, _)| *id == peer)
                .map(|(_, info)| info.clone()))
        })
    }

    fn cache_peer(&self, peer: GPeerInfo) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut guard = self.0.lock().map_err(|_| SessionStoreError)?;
            let id = peer.id();
            if let Some((_, existing)) = guard.peer_infos.iter_mut().find(|(k, _)| *k == id) {
                existing.extend_info(&peer);
            } else {
                guard.peer_infos.push((id, peer));
            }
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Self::Error>> {
        Box::pin(async move {
            Ok(self
                .0
                .lock()
                .map_err(|_| SessionStoreError)?
                .updates_state
                .clone())
        })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut guard = self.0.lock().map_err(|_| SessionStoreError)?;
            match update {
                UpdateState::All(state) => guard.updates_state = state,
                UpdateState::Primary { pts, date, seq } => {
                    guard.updates_state.pts = pts;
                    guard.updates_state.date = date;
                    guard.updates_state.seq = seq;
                }
                UpdateState::Secondary { qts } => guard.updates_state.qts = qts,
                UpdateState::Channel { id, pts } => {
                    if let Some(ch) = guard.updates_state.channels.iter_mut().find(|c| c.id == id) {
                        ch.pts = pts;
                    } else {
                        guard.updates_state.channels.push(ChannelState { id, pts });
                    }
                }
            }
            Ok(())
        })
    }
}

/// Decoded Telegram peer locator carried inside Spot's non-secret `PeerId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedLivePeer {
    Channel { id: i64, access_hash: i64 },
    BasicChat { id: i64 },
}

impl DecodedLivePeer {
    pub fn to_peer_id(self) -> PeerId {
        match self {
            Self::Channel { id, access_hash } => PeerId(format!("tg_ch_{id}_{access_hash}")),
            Self::BasicChat { id } => PeerId(format!("tg_chat_{id}")),
        }
    }

    pub fn parse(peer_id: &PeerId) -> Result<Self, TelegramError> {
        if let Some(rest) = peer_id.0.strip_prefix("tg_ch_") {
            let (id_s, hash_s) = rest.split_once('_').ok_or(TelegramError::NotFound)?;
            let id = id_s.parse::<i64>().map_err(|_| TelegramError::NotFound)?;
            let access_hash = hash_s.parse::<i64>().map_err(|_| TelegramError::NotFound)?;
            return Ok(Self::Channel { id, access_hash });
        }
        if let Some(id_s) = peer_id.0.strip_prefix("tg_chat_") {
            let id = id_s.parse::<i64>().map_err(|_| TelegramError::NotFound)?;
            return Ok(Self::BasicChat { id });
        }
        Err(TelegramError::NotFound)
    }

    pub fn to_input_peer(self) -> tl::enums::InputPeer {
        match self {
            Self::Channel { id, access_hash } => {
                tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
                    channel_id: id,
                    access_hash,
                })
            }
            Self::BasicChat { id } => {
                tl::enums::InputPeer::Chat(tl::types::InputPeerChat { chat_id: id })
            }
        }
    }

    pub fn to_peer_ref(self) -> Result<PeerRef, TelegramError> {
        match self {
            Self::Channel { id, access_hash } => Ok(PeerRef {
                id: GPeerId::channel(id).ok_or(TelegramError::NotFound)?,
                auth: PeerAuth::from_hash(access_hash),
            }),
            Self::BasicChat { id } => Ok(PeerRef {
                id: GPeerId::chat(id).ok_or(TelegramError::NotFound)?,
                auth: PeerAuth::default(),
            }),
        }
    }
}

/// Map `grammers` MTProto / RPC errors into secret-free `TelegramError` variants.
pub(crate) fn map_invocation_error(op: &'static str, err: InvocationError) -> TelegramError {
    match err {
        InvocationError::Rpc(rpc) => {
            if rpc.name == "FLOOD_WAIT" || rpc.name == "FLOOD_PREMIUM_WAIT" {
                return TelegramError::FloodWait {
                    seconds: rpc.value.unwrap_or(1),
                };
            }
            if rpc.code == 401
                || matches!(
                    rpc.name.as_str(),
                    "AUTH_KEY_UNREGISTERED" | "SESSION_REVOKED" | "SESSION_EXPIRED"
                )
            {
                return TelegramError::SessionRevoked;
            }
            if matches!(
                rpc.name.as_str(),
                "CHAT_ADMIN_REQUIRED"
                    | "CHAT_WRITE_FORBIDDEN"
                    | "CHANNEL_PRIVATE"
                    | "MESSAGE_DELETE_FORBIDDEN"
                    | "RIGHT_FORBIDDEN"
            ) {
                return TelegramError::PermissionDenied { op };
            }
            if rpc.name == "ABOUT_TOO_LONG" {
                return TelegramError::AboutTooLong {
                    limit: DEFAULT_ABOUT_LIMIT,
                    actual: DEFAULT_ABOUT_LIMIT + 1,
                };
            }
            if matches!(
                rpc.name.as_str(),
                "INVITE_HASH_EXPIRED" | "INVITE_HASH_INVALID" | "INVITE_HASH_EMPTY"
            ) {
                return TelegramError::InviteExpiredOrRevoked;
            }
            if rpc.name == "INVITE_REQUEST_SENT" {
                return TelegramError::PendingApproval;
            }
            if matches!(
                rpc.name.as_str(),
                "CHANNEL_INVALID"
                    | "CHAT_ID_INVALID"
                    | "PEER_ID_INVALID"
                    | "USERNAME_NOT_OCCUPIED"
                    | "USERNAME_INVALID"
            ) {
                return TelegramError::NotFound;
            }
            TelegramError::Internal(format!("Telegram RPC {} (code {})", rpc.name, rpc.code))
        }
        InvocationError::Io(_) | InvocationError::Dropped(_) => TelegramError::Disconnected,
        other => TelegramError::Internal(other.to_string()),
    }
}
