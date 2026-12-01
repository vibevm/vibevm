//! Explicit lifecycle persistence, separate from core Telegram account storage.
use super::{
    TgState,
    health::{AccountHealth, HealthVerdict},
};
use crate::commands::workspace_tui::tui_store::{
    TuiStoreLayout,
    network::{CheckReceipt, NetworkStore, account_key},
    safe_alias,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl TgState {
    pub(in crate::commands::workspace_tui) fn restore_ui(&mut self, layout: &TuiStoreLayout) {
        let mut store: NetworkStore = layout.read_toml(&layout.tg_file());
        let now = unix_now();
        store.sanitize(now);
        self.provider_collapsed = store.telegram_collapsed;
        self.unbound_collapsed = store.unbound_collapsed;
        self.restored_collapsed = store.collapsed_accounts.into_iter().collect();
        self.restored_health.clear();
        for receipt in store.checks {
            // Instant is used only for display. Persisted wall-clock values never authorize actions.
            let Some(checked_at) =
                Instant::now().checked_sub(Duration::from_secs(now - receipt.checked_unix))
            else {
                continue;
            };
            self.restored_health.insert(
                receipt.account_key,
                AccountHealth {
                    verdict: if receipt.online {
                        HealthVerdict::Verified
                    } else if receipt.needs_login {
                        HealthVerdict::NeedsLogin
                    } else {
                        HealthVerdict::Inconclusive
                    },
                    checked_at,
                    checked_unix: receipt.checked_unix,
                },
            );
        }
        self.apply_restored_ui();
    }

    pub(super) fn apply_restored_ui(&mut self) {
        for account in &self.snapshot.accounts {
            if !safe_alias(&account.alias) {
                continue;
            }
            let key = account_key(&account.alias);
            if self.restored_collapsed.remove(&key) {
                self.collapsed.insert(account.alias.clone());
            }
            if let Some(health) = self.restored_health.remove(&key) {
                self.health.entry(account.alias.clone()).or_insert(health);
            }
        }
        self.selected = self.selected.min(self.rows().len().saturating_sub(1));
    }

    pub(in crate::commands::workspace_tui) fn save_ui(
        &self,
        layout: &TuiStoreLayout,
    ) -> std::io::Result<()> {
        let mut store = NetworkStore {
            telegram_collapsed: self.provider_collapsed,
            unbound_collapsed: self.unbound_collapsed,
            collapsed_accounts: self
                .restored_collapsed
                .iter()
                .cloned()
                .chain(
                    self.collapsed
                        .iter()
                        .filter(|alias| safe_alias(alias))
                        .map(|alias| account_key(alias)),
                )
                .collect(),
            checks: self
                .restored_health
                .iter()
                .map(|(key, health)| receipt(key.clone(), health))
                .chain(
                    self.health
                        .iter()
                        .filter(|(alias, _)| safe_alias(alias))
                        .map(|(alias, health)| receipt(account_key(alias), health)),
                )
                .collect(),
            ..Default::default()
        };
        store.sanitize(unix_now());
        layout.write_toml(&layout.tg_file(), &store)
    }
}

fn receipt(account_key: String, health: &AccountHealth) -> CheckReceipt {
    CheckReceipt {
        account_key,
        checked_unix: health.checked_unix,
        online: health.verdict == HealthVerdict::Verified,
        needs_login: health.verdict == HealthVerdict::NeedsLogin,
    }
}

#[cfg(test)]
mod tests {
    use super::super::data::Account;
    use super::*;

    #[test]
    fn folds_and_receipts_round_trip_without_touching_core_tg_or_secrets() {
        let root = tempfile::tempdir().unwrap();
        let layout = TuiStoreLayout::from_settings_dir(root.path());
        std::fs::create_dir(root.path().join("tg")).unwrap();
        let core = root.path().join("tg/session");
        std::fs::write(&core, "SESSION_SENTINEL").unwrap();
        let mut state = TgState {
            provider_collapsed: true,
            unbound_collapsed: true,
            ..Default::default()
        };
        state
            .collapsed
            .extend(["work".into(), "+12025550123".into(), "token=SECRET".into()]);
        state.filter = "DRAFT_SENTINEL".into();
        state.record_account_check("work", Some(false));
        state.record_account_check("+12025550123", Some(true));
        state.save_ui(&layout).unwrap();
        let text = std::fs::read_to_string(layout.tg_file()).unwrap();
        for secret in [
            "work",
            "12025550123",
            "SECRET",
            "DRAFT_SENTINEL",
            "SESSION_SENTINEL",
        ] {
            assert!(!text.contains(secret));
        }
        let mut restored = TgState::default();
        restored.restore_ui(&layout);
        // Metadata loads before the asynchronous account snapshot arrives.
        restored.snapshot.accounts.push(Account {
            alias: "work".into(),
            ..Default::default()
        });
        restored.apply_restored_ui();
        assert!(restored.provider_collapsed && restored.unbound_collapsed);
        assert!(restored.collapsed.contains("work"));
        assert_eq!(
            restored.account_health("work").unwrap().verdict,
            HealthVerdict::NeedsLogin
        );
        assert_eq!(std::fs::read_to_string(core).unwrap(), "SESSION_SENTINEL");
        assert_eq!(
            std::fs::read_dir(root.path().join("tg")).unwrap().count(),
            1
        );
    }

    #[test]
    fn reading_absent_store_does_not_create_directories() {
        let root = tempfile::tempdir().unwrap();
        TgState::default().restore_ui(&TuiStoreLayout::from_settings_dir(root.path()));
        assert!(!root.path().join("tui").exists());
    }
}
