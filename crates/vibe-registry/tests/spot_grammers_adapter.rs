//! Contract tests for the live `GrammersTransport` adapter (`SPOT14-LIVE-GRAMMERS` / S23B)
//! verifying credential loading/redaction, `SessionToken` persistence round-trip,
//! peer locator encoding, and local guards without making live network calls.

use tempfile::TempDir;
use vibe_registry::spot::transport::{
    DEFAULT_TG_API_HASH, DEFAULT_TG_API_ID, DecodedLivePeer, GrammersApiConfig,
    GrammersSessionStore, GrammersTransport, PeerKind, SessionToken, TelegramError,
    TelegramTransport,
};

#[test]
fn spot_grammers_adapter_contract() {
    let settings = TempDir::new().unwrap();
    let env_overridden = std::env::var("VIBE_TG_API_ID").is_ok();

    // Built-in default API credentials are used when no app.toml or env override exists.
    let default_cfg = GrammersApiConfig::load(settings.path()).unwrap();
    if !env_overridden {
        assert_eq!(default_cfg.api_id, DEFAULT_TG_API_ID);
        assert_eq!(default_cfg.api_hash, DEFAULT_TG_API_HASH);
        assert_eq!(default_cfg.api_id, 2040);
    }
    let default_dbg = format!("{default_cfg:?} {default_cfg}");
    assert!(
        !default_dbg.contains(DEFAULT_TG_API_HASH),
        "default api_hash must remain redacted in Debug and Display output"
    );

    // Custom local private app.toml overrides the built-in defaults.
    let priv_dir = settings.path().join("tg").join("private");
    std::fs::create_dir_all(&priv_dir).unwrap();
    std::fs::write(
        priv_dir.join("app.toml"),
        "api_id = 123456\napi_hash = \"CANARY_API_HASH_0123456789abcdef\"\n",
    )
    .unwrap();

    let cfg = GrammersApiConfig::load(settings.path()).unwrap();
    if !env_overridden {
        assert_eq!(cfg.api_id, 123456);
        assert_eq!(cfg.api_hash, "CANARY_API_HASH_0123456789abcdef");
    }
    let dbg_str = format!("{cfg:?} {cfg}");
    assert!(
        !dbg_str.contains("CANARY_API_HASH_0123456789abcdef"),
        "api_hash must NEVER appear in Debug or Display output"
    );

    // Invalid explicit app.toml fails closed rather than silently falling back to defaults.
    let bad_settings = TempDir::new().unwrap();
    let bad_priv = bad_settings.path().join("tg").join("private");
    std::fs::create_dir_all(&bad_priv).unwrap();
    std::fs::write(bad_priv.join("app.toml"), "api_id = 0\napi_hash = \"\"\n").unwrap();
    if !env_overridden {
        assert!(GrammersApiConfig::load(bad_settings.path()).is_err());
    }

    // Session store round-trips cleanly through Vibe's redacted SessionToken.
    let store = GrammersSessionStore::default();
    let token = store.to_token().unwrap();
    assert_eq!(format!("{token:?}"), "SessionToken([REDACTED])");
    let reloaded = GrammersSessionStore::from_token(&token).unwrap();
    let token2 = reloaded.to_token().unwrap();
    assert_eq!(token.0, token2.0);
    assert!(matches!(
        GrammersSessionStore::from_token(&SessionToken("invalid-token".into())),
        Err(TelegramError::SessionRevoked)
    ));

    // Peer ID encoding round-trips for channels/supergroups and basic groups.
    let ch = DecodedLivePeer::Channel {
        id: 100200300,
        access_hash: -9876543210,
    };
    assert_eq!(DecodedLivePeer::parse(&ch.to_peer_id()).unwrap(), ch);
    let grp = DecodedLivePeer::BasicChat { id: 556677 };
    assert_eq!(DecodedLivePeer::parse(&grp.to_peer_id()).unwrap(), grp);

    // Live transport refuses DirectDialog locally before opening any MTProto socket!
    let transport = GrammersTransport::new(cfg).unwrap();
    assert!(matches!(
        transport.create_peer(&token, PeerKind::DirectDialog, "DM", ""),
        Err(TelegramError::UnsupportedDirectDialog)
    ));
}
