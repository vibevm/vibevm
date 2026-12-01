use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibe_core::{
    manifest::RegistrySection,
    spot::{SpotAccessFile, is_private_telegram_invite_url, redact_spot_url},
};
#[derive(Serialize, Deserialize)]
struct Rows {
    registry: Vec<RegistrySection>,
}
const SAMPLE: &str = include_str!("../../../formats/corpora/spot-access/e1/sample.json");
#[test]
fn private_registry_access_preserves_torrent_payload_endpoint() {
    for endpoint in [
        json!({"type":"torrent", "url":"http://127.0.0.1:7070/announce"}),
        json!({"type":"torrent"}),
        json!({"url":"magnet:?xt=urn:btih:0000000000000000000000000000000000000000"}),
    ] {
        let mut data: Value = serde_json::from_str(SAMPLE).unwrap();
        data["invite"] = json!("https://t.me/+private-placeholder");
        data["data"] = endpoint;
        let access: SpotAccessFile = serde_json::from_value(data).unwrap();
        let expected = access.data.clone();
        let entry = access.to_registry_entry(
            "alias",
            "keyring:local",
            "spot-ref://telegram/synthetic-spot",
        );
        let spot = entry.spot.unwrap();
        assert_eq!(spot.data, expected);
        assert_eq!(
            spot.registry.url.as_deref(),
            Some("spot-ref://telegram/synthetic-spot")
        );
    }
}

#[test]
fn spot_config_roundtrip() {
    let decl = "[[registry]]\nname='sample'\ntype='spot'\nregistry={type='telegram',url='https://t.me/example_public_channel'}\ndata={type='telegram'}\n";
    for (extra, depth, account) in [
        ("", None, None),
        ("depth=20", Some(20), None),
        ("depth=0\naccount='work'", Some(0), Some("work")),
    ] {
        let input = format!(
            "{decl}{extra}\n[[registry]]\nname='local'\nurl='file:///registry'\nenabled=false\n"
        );
        let rows: Rows = toml::from_str(&input).unwrap();
        let c = rows.registry[0].spot.as_ref().unwrap();
        assert_eq!(c.depth, depth);
        assert_eq!(c.effective_depth(), depth.unwrap_or(20));
        assert_eq!(c.account.as_deref(), account);
        let text = toml::to_string(&rows).unwrap();
        assert_eq!(text.contains("depth ="), depth.is_some());
        assert_eq!(text.contains("account ="), account.is_some());
        let again: Rows = toml::from_str(&text).unwrap();
        assert_eq!(again.registry, rows.registry);
        assert!(!again.registry[1].enabled);
    }
    for bad in [
        "name='bad'",
        "name='bad'\nurl=''",
        "name='bad'\ntype='spot'",
        "name='bad'\nurl='file:///r'\ndepth=12",
    ] {
        assert!(toml::from_str::<RegistrySection>(bad).is_err());
    }
    for field in [
        "url='z'",
        "ref='main'",
        "auth='none'",
        "naming='fqdn'",
        "token_env='TOKEN'",
        "index_url='none'",
    ] {
        assert!(toml::from_str::<Rows>(&format!("{decl}{field}")).is_err());
    }
    let mut data: Value = serde_json::from_str(SAMPLE).unwrap();
    let key = data["key_b64"].as_str().unwrap().to_owned();
    data["optional_extension"] = json!({"v":1});
    data["invite"] = json!("https://t.me/+canary");
    let access: SpotAccessFile = serde_json::from_value(data.clone()).unwrap();
    let entry = access.to_registry_entry(
        "alias",
        "keyring:local",
        "spot-ref://telegram/synthetic-spot",
    );
    for text in [
        format!("{access:?} {access}"),
        toml::to_string(&entry).unwrap(),
        format!("{entry:?}"),
    ] {
        assert!(!text.contains("canary") && !text.contains(&key));
    }
    assert!(
        toml::to_string(&entry)
            .unwrap()
            .contains("spot-ref://telegram/")
    );
    for input in [
        "tg://join?invite=canary",
        "https://telegram.me/joinchat/canary",
        "t.me/+canary",
    ] {
        assert!(is_private_telegram_invite_url(input));
        assert!(!redact_spot_url(input).contains("canary"));
    }
    for (field, value) in [
        ("schema", json!(2)),
        ("key_b64", json!("canary")),
        ("required_features", json!(["canary"])),
        ("extra", json!({"auth_key":"canary"})),
    ] {
        let mut bad = data.clone();
        bad[field] = value;
        let err = serde_json::from_value::<SpotAccessFile>(bad)
            .unwrap_err()
            .to_string();
        assert!(!err.contains("canary") && !err.contains(&key));
    }
    for k in [
        "session",
        "telegram_session",
        "auth_key",
        "phone",
        "code",
        "password",
        "publish_key",
        "publishers",
    ] {
        let mut bad = data.clone();
        bad[k] = json!(null);
        assert!(serde_json::from_value::<SpotAccessFile>(bad).is_err());
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("access.json");
    access.write_private_file(&p).unwrap();
    let read: SpotAccessFile = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(access).unwrap(),
        serde_json::to_value(read).unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
