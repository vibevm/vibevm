//! In-session, allowlisted action receipts. Never retain command output or credentials.
use super::TgState;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HealthVerdict {
    Verified,
    NeedsLogin,
    Inconclusive,
}
#[derive(Clone, Debug)]
pub(super) struct AccountHealth {
    pub verdict: HealthVerdict,
    pub checked_at: Instant,
    pub checked_unix: u64,
}
#[derive(Clone, Debug)]
pub(super) struct RecentActivity {
    pub succeeded: bool,
    pub at: Instant,
}
impl TgState {
    /// `None` means offline/unreachable, not proof that the session was revoked.
    pub(in crate::commands::workspace_tui) fn record_account_check(
        &mut self,
        alias: &str,
        verified: Option<bool>,
    ) {
        let verdict = match verified {
            Some(true) => HealthVerdict::Verified,
            Some(false) => HealthVerdict::NeedsLogin,
            None => HealthVerdict::Inconclusive,
        };
        self.health.insert(
            alias.into(),
            AccountHealth {
                verdict,
                checked_at: Instant::now(),
                checked_unix: super::preferences::unix_now(),
            },
        );
        self.record_activity(Some(alias), verified == Some(true));
    }
    pub(super) fn account_health(&self, alias: &str) -> Option<&AccountHealth> {
        self.health.get(alias)
    }
    pub(in crate::commands::workspace_tui) fn record_activity(
        &mut self,
        account: Option<&str>,
        succeeded: bool,
    ) {
        self.activity.insert(
            account.map(str::to_owned),
            RecentActivity {
                succeeded,
                at: Instant::now(),
            },
        );
    }
    pub(super) fn recent_activity(&self, account: Option<&str>) -> Option<&RecentActivity> {
        self.activity.get(&account.map(str::to_owned))
    }
}
