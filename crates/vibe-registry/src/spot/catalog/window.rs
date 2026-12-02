//! Configurable per-entry Telegram history window scanner with pinned high-water
//! mark, backwards paging, deduplication, and resumable account+peer cursors
//! (`PROP-086#SPOT-WINDOW`).
//!
//! Never downloads package PNG payloads merely to enumerate chat history.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-WINDOW");

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::transport::{PeerId, TelegramError, TelegramMessage, TelegramTransport};

use super::SpotCatalogError;

pub const DEFAULT_HISTORY_DEPTH: u32 = 20;
const CURSOR_CACHE_FILE: &str = "history_cursor.json";

/// Interpreted `depth` setting for one Spot `[[registry]]` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryDepth {
    /// Positive raw message limit (omitted defaults to 20).
    Limit(usize),
    /// `depth = 0`: scan all accessible history to the end.
    All,
}

impl HistoryDepth {
    pub fn from_config(depth: Option<u32>) -> Self {
        match depth {
            None => Self::Limit(DEFAULT_HISTORY_DEPTH as usize),
            Some(0) => Self::All,
            Some(n) => Self::Limit(n as usize),
        }
    }

    pub fn raw_value(self) -> u32 {
        match self {
            Self::Limit(n) => n as u32,
            Self::All => 0,
        }
    }
}

/// Completion state of a history window scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryScanStatus {
    Complete,
    Partial { reason: String },
}

/// Persisted account+peer cursor stored under `<settings>/tg/cache/<acct>/<peer>/history_cursor.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryCursor {
    pub pinned_high_water_msg_id: Option<u64>,
    pub next_before_msg_id: Option<u64>,
    pub messages: Vec<TelegramMessage>,
    pub reached_end: bool,
    pub depth_requested: u32,
}

/// Observable snapshot returned by `scan_history_window`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryWindowSnapshot {
    pub account_id: String,
    pub peer_id: PeerId,
    pub configured_depth: Option<u32>,
    pub effective_depth: HistoryDepth,
    pub scanned_message_count: usize,
    pub messages: Vec<TelegramMessage>,
    pub status: HistoryScanStatus,
    pub pinned_high_water_msg_id: Option<u64>,
    pub can_resume: bool,
}

/// Scan the configured Telegram history window for `(account, peer_id)`.
///
/// Guarantees:
/// - Counts raw Telegram messages before filtering (`omitted = 20`, `N > 0 = N`, `0 = all`);
/// - Never widens the returned window even when a larger cache exists on disk;
/// - Pins the high-water mark on page 1 so resumed `depth = 0` scans ignore newer incoming
///   messages and never emit duplicates;
/// - Never calls `download_document` while enumerating history;
/// - Reports `Partial` (not `Complete`) on cancel, `FLOOD_WAIT`, disconnect, or incomplete offline cache.
#[allow(clippy::too_many_arguments)]
pub fn scan_history_window(
    account: &PinnedAccount,
    peer_id: &PeerId,
    configured_depth: Option<u32>,
    page_size: usize,
    resume: bool,
    cancel: Option<&AtomicBool>,
    storage: Option<&SpotStorageLayout>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<HistoryWindowSnapshot, SpotCatalogError> {
    let effective = HistoryDepth::from_config(configured_depth);
    let page_size = page_size.max(1);

    if offline {
        return build_offline_window(account, peer_id, configured_depth, effective, storage);
    }

    let mut cursor = if resume {
        load_cursor(storage, &account.account_id, peer_id)?.unwrap_or_default()
    } else {
        HistoryCursor {
            depth_requested: effective.raw_value(),
            ..Default::default()
        }
    };
    cursor.depth_requested = effective.raw_value();

    let mut seen: BTreeSet<u64> = cursor.messages.iter().map(|m| m.local_msg_id).collect();
    let mut partial_reason: Option<String> = None;

    loop {
        if let HistoryDepth::Limit(limit) = effective
            && cursor.messages.len() >= limit
        {
            break;
        }
        if cursor.reached_end {
            break;
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            partial_reason = Some("scan cancelled".into());
            break;
        }
        let ask = match effective {
            HistoryDepth::Limit(limit) => {
                let remaining = limit.saturating_sub(cursor.messages.len());
                remaining.min(page_size).max(1)
            }
            HistoryDepth::All => page_size,
        };
        let page = match transport.get_history_page(
            &account.session,
            peer_id,
            cursor.next_before_msg_id,
            ask,
        ) {
            Ok(p) => p,
            Err(
                err @ (TelegramError::FloodWait { .. }
                | TelegramError::Disconnected
                | TelegramError::TimeoutAfterWrite
                | TelegramError::SessionRevoked),
            ) => {
                partial_reason = Some(err.to_string());
                break;
            }
            Err(other) => return Err(SpotCatalogError::Transport(other)),
        };

        if page.messages.is_empty() {
            cursor.reached_end = true;
            break;
        }

        let mut oldest_in_page = u64::MAX;
        for msg in page.messages {
            oldest_in_page = oldest_in_page.min(msg.local_msg_id);
            let high_water = match cursor.pinned_high_water_msg_id {
                Some(hw) => hw,
                None => {
                    cursor.pinned_high_water_msg_id = Some(msg.local_msg_id);
                    msg.local_msg_id
                }
            };
            // Skip messages newer than the pinned snapshot high-water mark.
            if msg.local_msg_id > high_water {
                continue;
            }
            if seen.insert(msg.local_msg_id) {
                cursor.messages.push(msg);
            }
        }
        cursor
            .messages
            .sort_by_key(|m| std::cmp::Reverse(m.local_msg_id));

        if !page.has_more
            || oldest_in_page == u64::MAX
            || Some(oldest_in_page) == cursor.next_before_msg_id
        {
            cursor.reached_end = true;
            cursor.next_before_msg_id = None;
        } else {
            cursor.next_before_msg_id = Some(oldest_in_page);
        }

        save_cursor(storage, &account.account_id, peer_id, &cursor)?;
    }

    // Persist cursor even on interruption so caller can resume cleanly.
    save_cursor(storage, &account.account_id, peer_id, &cursor)?;

    Ok(project_window_from_cursor(
        account,
        peer_id,
        configured_depth,
        effective,
        &cursor,
        partial_reason,
    ))
}

fn build_offline_window(
    account: &PinnedAccount,
    peer_id: &PeerId,
    configured_depth: Option<u32>,
    effective: HistoryDepth,
    storage: Option<&SpotStorageLayout>,
) -> Result<HistoryWindowSnapshot, SpotCatalogError> {
    let Some(cursor) = load_cursor(storage, &account.account_id, peer_id)? else {
        return Err(SpotCatalogError::OfflineCacheMiss);
    };
    let offline_incomplete = match effective {
        HistoryDepth::All => !cursor.reached_end,
        HistoryDepth::Limit(limit) => cursor.messages.len() < limit && !cursor.reached_end,
    };
    let reason =
        offline_incomplete.then(|| "offline cached history snapshot is incomplete".to_string());
    Ok(project_window_from_cursor(
        account,
        peer_id,
        configured_depth,
        effective,
        &cursor,
        reason,
    ))
}

fn project_window_from_cursor(
    account: &PinnedAccount,
    peer_id: &PeerId,
    configured_depth: Option<u32>,
    effective: HistoryDepth,
    cursor: &HistoryCursor,
    partial_reason: Option<String>,
) -> HistoryWindowSnapshot {
    // Strictly cap returned messages to the requested depth (a previously warmed larger
    // cache must NEVER widen a smaller configured window!).
    let mut visible = cursor.messages.clone();
    visible.sort_by_key(|m| std::cmp::Reverse(m.local_msg_id));
    if let HistoryDepth::Limit(limit) = effective {
        visible.truncate(limit);
    }
    let complete = match effective {
        HistoryDepth::All => cursor.reached_end && partial_reason.is_none(),
        HistoryDepth::Limit(limit) => {
            partial_reason.is_none() && (visible.len() >= limit || cursor.reached_end)
        }
    };
    let status = if complete {
        HistoryScanStatus::Complete
    } else {
        HistoryScanStatus::Partial {
            reason: partial_reason.unwrap_or_else(|| "history scan incomplete".into()),
        }
    };
    let can_resume = !cursor.reached_end && cursor.next_before_msg_id.is_some();
    HistoryWindowSnapshot {
        account_id: account.account_id.clone(),
        peer_id: peer_id.clone(),
        configured_depth,
        effective_depth: effective,
        scanned_message_count: visible.len(),
        messages: visible,
        status,
        pinned_high_water_msg_id: cursor.pinned_high_water_msg_id,
        can_resume,
    }
}

fn load_cursor(
    storage: Option<&SpotStorageLayout>,
    account_id: &str,
    peer_id: &PeerId,
) -> Result<Option<HistoryCursor>, SpotCatalogError> {
    let Some(layout) = storage else {
        return Ok(None);
    };
    let Some(bytes) = layout.read_peer_cache_file(account_id, peer_id, CURSOR_CACHE_FILE)? else {
        return Ok(None);
    };
    let cursor: HistoryCursor = serde_json::from_slice(&bytes)
        .map_err(|e| SpotCatalogError::Io(format!("invalid cached history cursor: {e}")))?;
    Ok(Some(cursor))
}

fn save_cursor(
    storage: Option<&SpotStorageLayout>,
    account_id: &str,
    peer_id: &PeerId,
    cursor: &HistoryCursor,
) -> Result<(), SpotCatalogError> {
    let Some(layout) = storage else {
        return Ok(());
    };
    let bytes = serde_json::to_vec(cursor)
        .map_err(|e| SpotCatalogError::Io(format!("serializing history cursor: {e}")))?;
    layout.write_peer_cache_file(account_id, peer_id, CURSOR_CACHE_FILE, &bytes)?;
    Ok(())
}
