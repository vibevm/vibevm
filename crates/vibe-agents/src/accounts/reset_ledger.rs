#![deny(unsafe_code)]
//! Serialized by the daemon's exclusive sessions.writer guard and mutable W5 state.
use super::{claude_home::Reset, settings::reset_decision};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Serialize, Deserialize)]
struct Attempt {
    account: String,
    scope: String,
    outcome: Value,
}
#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    attempts: BTreeMap<String, Attempt>,
    balances: BTreeMap<String, BTreeMap<String, u32>>,
}
const FILE: &str = "codex-reset-attempts.json";
impl Ledger {
    fn load(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
            Ok(m) => {
                if !m.is_file() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::{MetadataExt, PermissionsExt};
                    if m.permissions().mode() & 0o777 != 0o600 || m.uid() != dir.metadata()?.uid() {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                }
            }
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
    fn save(&self, dir: &Path) -> io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tmp.as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        serde_json::to_writer(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join(FILE))?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    }
}
fn field<'a>(
    p: &'a Value,
    keys: &[&str],
    default: Option<&'a str>,
) -> Result<&'a str, &'static str> {
    let mut result = None;
    for key in keys {
        if let Some(value) = p.get(key) {
            let text = value
                .as_str()
                .filter(|s| {
                    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
                })
                .ok_or("invalid_argument")?;
            if result.is_some_and(|r| r != text) {
                return Err("invalid_argument");
            }
            result = Some(text);
        }
    }
    result.or(default).ok_or("invalid_argument")
}

pub(crate) fn grant(
    dir: &Path,
    active: &str,
    settings: &Value,
    p: &Value,
) -> Result<Value, &'static str> {
    let account = field(p, &["account_id", "account"], Some(active))?;
    if account != active {
        return Err("account_mismatch");
    }
    let scope = field(p, &["reset_scope", "scope", "kind"], Some("default"))?;
    let key = if p.get("attempt_id").is_some() || p.get("idempotency_key").is_some() {
        field(p, &["attempt_id", "idempotency_key"], None)?
    } else {
        field(p, &["request"], None)?
    };
    let mut ledger = Ledger::load(dir).map_err(|_| "storage")?;
    if let Some(old) = ledger.attempts.get(key) {
        if old.account != account || old.scope != scope {
            return Err("operation_conflict");
        }
        if old.outcome["decision"] != "confirm" || p["confirmed"] != true {
            return Ok(old.outcome.clone());
        }
    }
    let available = p["remaining"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or("invalid_argument")?;
    let offer = match &p["offer_revision"] {
        Value::Null | Value::Number(_) | Value::String(_) => p["offer_revision"].to_string(),
        _ => return Err("invalid_argument"),
    };
    let balance = ledger
        .balances
        .entry(account.into())
        .or_default()
        .entry(offer)
        .or_insert(available);
    let remaining = available.min(*balance);
    let outcome = match reset_decision(settings, p, remaining, p["ru"] == true) {
        Reset::ChooseKind => return Ok(json!({"decision":"choose_kind"})),
        Reset::Confirm(message) => json!({"decision":"confirm","message":message}),
        Reset::Denied => json!({"decision":"denied"}),
        Reset::Spend => {
            *balance = remaining - 1;
            json!({"decision":"spend","remaining":*balance,"idempotency_key":key})
        }
    };
    ledger.attempts.insert(
        key.into(),
        Attempt {
            account: account.into(),
            scope: scope.into(),
            outcome: outcome.clone(),
        },
    );
    ledger.save(dir).map_err(|_| "storage")?;
    Ok(outcome)
}

#[test]
fn reload_and_replay() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut p = json!({"provider":"codex","remaining":1,"attempt_id":"one","scope":"weekly","skip_confirmation":true});
    let prefs = json!({"skip_codex_reset_confirm":false});
    let prompt = grant(root, "work", &prefs, &p).unwrap();
    assert_eq!(prompt["decision"], "confirm");
    p["confirmed"] = json!(true);
    let spent = grant(root, "work", &prefs, &p).unwrap();
    assert_eq!(spent["remaining"], 0);
    let path = root.join(FILE);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    let bytes = fs::read(&path).unwrap();
    p["offer_revision"] = json!(2);
    assert_eq!(grant(root, "work", &prefs, &p).unwrap(), spent);
    assert_eq!(bytes, fs::read(&path).unwrap());
    assert!(grant(root, "other", &prefs, &p).is_err());
    p["scope"] = json!("other");
    assert!(grant(root, "work", &prefs, &p).is_err());
    p["attempt_id"] = json!("two");
    p["offer_revision"] = Value::Null;
    assert_eq!(
        grant(root, "work", &prefs, &p).unwrap()["decision"],
        "denied"
    );
    p["confirmed"] = json!(false);
    p["skip_confirmation"] = json!(false);
    p["attempt_id"] = json!("three");
    assert_eq!(
        grant(root, "other", &json!({"skip_codex_reset_confirm":true}), &p).unwrap()["decision"],
        "spend"
    );
}
