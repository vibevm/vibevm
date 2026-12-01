//! Network UI metadata only: opaque account keys, folds and check receipts.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) const MAX_ENTRIES: usize = 128;

/// Domain separation keeps account identifiers out of the on-disk UI surface.
pub(crate) fn account_key(alias: &str) -> String {
    format!("{:x}", Sha256::digest(format!("vibe-tui-account:{alias}")))
}

pub(crate) fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct CheckReceipt {
    pub account_key: String,
    pub checked_unix: u64,
    pub online: bool,
    pub needs_login: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct NetworkStore {
    pub schema: u32,
    pub telegram_collapsed: bool,
    pub unbound_collapsed: bool,
    pub collapsed_accounts: Vec<String>,
    pub checks: Vec<CheckReceipt>,
}

impl Default for NetworkStore {
    fn default() -> Self {
        Self {
            schema: 1,
            telegram_collapsed: false,
            unbound_collapsed: false,
            collapsed_accounts: Vec::new(),
            checks: Vec::new(),
        }
    }
}

impl NetworkStore {
    pub(crate) fn sanitize(&mut self, now: u64) {
        if self.schema != 1 {
            *self = Self::default();
            return;
        }
        self.collapsed_accounts.retain(|key| valid_key(key));
        self.collapsed_accounts.sort();
        self.collapsed_accounts.dedup();
        self.collapsed_accounts.truncate(MAX_ENTRIES);
        self.checks.retain(|check| {
            valid_key(&check.account_key)
                && check.checked_unix > 0
                && check.checked_unix <= now
                && !(check.online && check.needs_login)
        });
        self.checks.sort_by(|a, b| {
            a.account_key
                .cmp(&b.account_key)
                .then_with(|| b.checked_unix.cmp(&a.checked_unix))
        });
        self.checks.dedup_by(|a, b| a.account_key == b.account_key);
        self.checks
            .sort_by_key(|check| std::cmp::Reverse(check.checked_unix));
        self.checks.truncate(MAX_ENTRIES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bounded_valid_receipts_and_opaque_keys_survive() {
        let mut store = NetworkStore::default();
        for i in 0..300 {
            let key = account_key(&format!("account-{i}"));
            store.collapsed_accounts.push(key.clone());
            store.checks.push(CheckReceipt {
                account_key: key,
                checked_unix: 1,
                online: true,
                needs_login: false,
            });
        }
        store.collapsed_accounts.push("+12025550123".into());
        store.checks.push(CheckReceipt {
            account_key: account_key("future"),
            checked_unix: 101,
            ..Default::default()
        });
        store.sanitize(100);
        assert_eq!(store.collapsed_accounts.len(), MAX_ENTRIES);
        assert_eq!(store.checks.len(), MAX_ENTRIES);
        assert!(store.collapsed_accounts.iter().all(|key| valid_key(key)));
        assert_ne!(account_key("work"), "work");
    }
}
