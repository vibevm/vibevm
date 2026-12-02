//! Headless-drivable TUI state model for the Spot Repository Manager (`PROP-088#UI-REPO`).
//!
//! Calls the exact same `repo_ops` library operations as CLI, keeps all 4 route pairs
//! visible (with the 3 unsupported pairs explicitly non-submittable), and surfaces
//! progress, offline posture, and Telegram permission refusals without leaking secrets.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO");

use std::path::PathBuf;

use vibe_core::spot::SpotTransportKind;

use crate::spot::accounts::PinnedAccount;
use crate::spot::transport::{PeerId, TelegramTransport};

use super::SpotManagerError;
use super::repo_ops::{
    DestructiveChatConfirmation, SpotRepoLocalPatch, SpotRepoSummary, SpotRoutePairStatus,
    delete_remote_spot_chat, disable_spot_on_shared_chat, forget_spot_repo_local, list_spot_repos,
    supported_route_pairs, update_remote_peer_metadata, update_spot_local_entry,
};

/// Visible banner/notice surfaced inside the TUI repository manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotRepoUiNotice {
    Info(String),
    Progress(String),
    Error(String),
}

/// High-level actions triggered by the TUI repository manager form.
#[derive(Debug, Clone)]
pub enum SpotRepoFormAction {
    UpdateLocal(SpotRepoLocalPatch),
    ForgetLocal,
    UpdateRemoteMetadata {
        peer_id: PeerId,
        new_title: Option<String>,
        new_user_about: Option<String>,
    },
    DisableSpotPointer {
        peer_id: PeerId,
    },
    DeleteRemoteChat {
        peer_id: PeerId,
        confirmation: DestructiveChatConfirmation,
    },
}

/// Stateful TUI view model backed directly by `registry.toml` and `repo_ops`.
#[derive(Debug, Clone)]
pub struct SpotRepoManagerState {
    registry_toml: PathBuf,
    pub offline: bool,
    pub repos: Vec<SpotRepoSummary>,
    pub selected: usize,
    pub route_pairs: [SpotRoutePairStatus; 4],
    pub last_notice: Option<SpotRepoUiNotice>,
}

impl SpotRepoManagerState {
    pub fn load(registry_toml: PathBuf, offline: bool) -> Result<Self, SpotManagerError> {
        let repos = list_spot_repos(&registry_toml)?;
        let last_notice = offline.then(|| {
            SpotRepoUiNotice::Info(
                "Offline mode: local settings and cached metadata are readable; remote Telegram writes are disabled."
                    .into(),
            )
        });
        Ok(Self {
            registry_toml,
            offline,
            repos,
            selected: 0,
            route_pairs: supported_route_pairs(),
            last_notice,
        })
    }

    pub fn reload(&mut self) -> Result<(), SpotManagerError> {
        self.repos = list_spot_repos(&self.registry_toml)?;
        if self.selected >= self.repos.len() && !self.repos.is_empty() {
            self.selected = self.repos.len() - 1;
        }
        Ok(())
    }

    pub fn select_by_name(&mut self, name: &str) -> bool {
        if let Some(pos) = self.repos.iter().position(|r| r.name == name) {
            self.selected = pos;
            true
        } else {
            false
        }
    }

    pub fn selected_repo(&self) -> Option<&SpotRepoSummary> {
        self.repos.get(self.selected)
    }

    /// Check whether a route pair may be submitted in 1.0.14 (only Telegram/Telegram).
    pub fn can_submit_route_pair(
        &self,
        registry: SpotTransportKind,
        data: SpotTransportKind,
    ) -> bool {
        self.route_pairs
            .iter()
            .any(|p| p.registry == registry && p.data == data && p.supported_in_1_0_14)
    }

    /// Execute one repository action on the currently selected entry using the shared library ops.
    pub fn apply_action(
        &mut self,
        action: SpotRepoFormAction,
        account: Option<&PinnedAccount>,
        transport: Option<&dyn TelegramTransport>,
    ) -> Result<(), SpotManagerError> {
        let Some(selected) = self.selected_repo().cloned() else {
            return Err(SpotManagerError::RepoNotFound {
                name: "<none>".into(),
            });
        };
        let result: Result<(), SpotManagerError> = (|| match action {
            SpotRepoFormAction::UpdateLocal(patch) => {
                update_spot_local_entry(&self.registry_toml, &selected.name, &patch)?;
                self.reload()?;
                self.last_notice = Some(SpotRepoUiNotice::Info(format!(
                    "Saved local settings for `{}`.",
                    selected.name
                )));
                Ok(())
            }
            SpotRepoFormAction::ForgetLocal => {
                forget_spot_repo_local(&self.registry_toml, &selected.name)?;
                self.reload()?;
                self.last_notice = Some(SpotRepoUiNotice::Info(format!(
                    "Forgot local Spot repo `{}` without contacting Telegram.",
                    selected.name
                )));
                Ok(())
            }
            SpotRepoFormAction::UpdateRemoteMetadata {
                peer_id,
                new_title,
                new_user_about,
            } => {
                let (acct, tr) = require_remote(account, transport, self.offline)?;
                self.last_notice = Some(SpotRepoUiNotice::Progress(
                    "Updating Telegram chat metadata while preserving head pointer...".into(),
                ));
                let updated = update_remote_peer_metadata(
                    acct,
                    &peer_id,
                    new_title.as_deref(),
                    new_user_about.as_deref(),
                    self.offline,
                    tr,
                )?;
                self.last_notice = Some(SpotRepoUiNotice::Info(format!(
                    "Updated Telegram chat `{}`.",
                    updated.title
                )));
                Ok(())
            }
            SpotRepoFormAction::DisableSpotPointer { peer_id } => {
                let (acct, tr) = require_remote(account, transport, self.offline)?;
                disable_spot_on_shared_chat(acct, &peer_id, self.offline, tr)?;
                self.last_notice = Some(SpotRepoUiNotice::Info(
                    "Removed Spot head pointer from chat description; all posts and chat kept."
                        .into(),
                ));
                Ok(())
            }
            SpotRepoFormAction::DeleteRemoteChat {
                peer_id,
                confirmation,
            } => {
                let (acct, tr) = require_remote(account, transport, self.offline)?;
                delete_remote_spot_chat(acct, &peer_id, &confirmation, self.offline, tr)?;
                self.last_notice = Some(SpotRepoUiNotice::Info(format!(
                    "Deleted remote Telegram chat `{}`.",
                    peer_id.0
                )));
                Ok(())
            }
        })();
        if let Err(ref err) = result {
            self.last_notice = Some(SpotRepoUiNotice::Error(err.to_string()));
        }
        result
    }
}

fn require_remote<'a>(
    account: Option<&'a PinnedAccount>,
    transport: Option<&'a dyn TelegramTransport>,
    offline: bool,
) -> Result<(&'a PinnedAccount, &'a dyn TelegramTransport), SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let acct = account.ok_or_else(|| {
        SpotManagerError::Account(crate::spot::accounts::SpotAccountError::LoginRequired {
            hint: "log in with `vibe tg login` before remote Spot operations".into(),
        })
    })?;
    let tr = transport.ok_or(SpotManagerError::OfflineWriteForbidden)?;
    Ok((acct, tr))
}
