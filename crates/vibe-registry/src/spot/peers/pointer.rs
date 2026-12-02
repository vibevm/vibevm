//! Portable chat-description head pointer formatting, parsing, splicing, and
//! stripping (`PROP-086#SPOT-HEAD`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD");

use serde::{Deserialize, Serialize};

use crate::spot::transport::{PeerId, PeerInfo};
use crate::spot::wire::MAX_PARTS_PER_PUBLICATION;

use super::SpotPeerError;

const POINTER_PREFIX: &str = "[vibe-spot:v1 ";
const POINTER_ANY_VERSION_PREFIX: &str = "[vibe-spot:v";

/// Portable head pointer embedded inside Telegram chat `about`.
///
/// - Channels & supergroups include `msg=<local_msg_id>` for direct lookup.
/// - Basic groups omit `msg=` because message IDs are account-local; readers
///   resolve `(peer, pub_id, doc_sha256_prefix, parts)` from their own history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotHeadPointer {
    pub peer_id: String,
    pub pub_id: String,
    pub doc_sha256_prefix: String,
    pub part_count: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg_id: Option<u64>,
}

impl SpotHeadPointer {
    pub fn for_peer(
        peer: &PeerInfo,
        pub_id: impl Into<String>,
        doc_sha256: &str,
        part_count: u16,
        first_msg_id: Option<u64>,
    ) -> Self {
        let prefix: String = doc_sha256.chars().take(16).collect();
        let msg_id = if peer.kind.uses_per_account_message_ids() {
            None
        } else {
            first_msg_id
        };
        Self {
            peer_id: stable_pointer_id(&peer.id.0),
            pub_id: pub_id.into(),
            doc_sha256_prefix: prefix,
            part_count,
            msg_id,
        }
    }

    pub fn format_marker(&self) -> String {
        match self.msg_id {
            Some(msg) => format!(
                "{POINTER_PREFIX}peer={} pub={} sha={} parts={} msg={}]",
                self.peer_id, self.pub_id, self.doc_sha256_prefix, self.part_count, msg
            ),
            None => format!(
                "{POINTER_PREFIX}peer={} pub={} sha={} parts={}]",
                self.peer_id, self.pub_id, self.doc_sha256_prefix, self.part_count
            ),
        }
    }
}

/// Parse the single Spot head pointer from `about` and verify it targets `expected_peer_id`.
pub fn parse_head_pointer(
    about: &str,
    expected_peer_id: &PeerId,
) -> Result<SpotHeadPointer, SpotPeerError> {
    let spans = find_pointer_spans(about)?;
    match spans.as_slice() {
        [] => Err(SpotPeerError::HeadPointerMissing),
        [_, _, ..] => Err(SpotPeerError::HeadPointerAmbiguous),
        [(start, end)] => {
            let marker = &about[*start..*end];
            let inner = marker
                .strip_prefix(POINTER_PREFIX)
                .and_then(|s| s.strip_suffix(']'))
                .ok_or(SpotPeerError::HeadPointerMalformed)?;
            let mut peer_id: Option<String> = None;
            let mut pub_id: Option<String> = None;
            let mut sha: Option<String> = None;
            let mut parts: Option<u16> = None;
            let mut msg_id: Option<u64> = None;
            for token in inner.split_whitespace() {
                let (k, v) = token
                    .split_once('=')
                    .ok_or(SpotPeerError::HeadPointerMalformed)?;
                match k {
                    "peer" => peer_id = Some(v.to_string()),
                    "pub" => pub_id = Some(v.to_string()),
                    "sha" => sha = Some(v.to_string()),
                    "parts" => {
                        parts = Some(
                            v.parse::<u16>()
                                .map_err(|_| SpotPeerError::HeadPointerMalformed)?,
                        );
                    }
                    "msg" => {
                        msg_id = Some(
                            v.parse::<u64>()
                                .map_err(|_| SpotPeerError::HeadPointerMalformed)?,
                        );
                    }
                    _ => return Err(SpotPeerError::HeadPointerMalformed),
                }
            }
            let peer_id = peer_id.ok_or(SpotPeerError::HeadPointerMalformed)?;
            let pub_id = pub_id.ok_or(SpotPeerError::HeadPointerMalformed)?;
            let doc_sha256_prefix = sha.ok_or(SpotPeerError::HeadPointerMalformed)?;
            let part_count = parts.ok_or(SpotPeerError::HeadPointerMalformed)?;
            if pub_id.is_empty()
                || doc_sha256_prefix.len() < 16
                || !doc_sha256_prefix.bytes().all(|b| b.is_ascii_hexdigit())
                || part_count == 0
                || usize::from(part_count) > MAX_PARTS_PER_PUBLICATION
            {
                return Err(SpotPeerError::HeadPointerMalformed);
            }
            if stable_pointer_id(&peer_id) != stable_pointer_id(&expected_peer_id.0) {
                return Err(SpotPeerError::HeadPointerForeignPeer);
            }
            Ok(SpotHeadPointer {
                peer_id,
                pub_id,
                doc_sha256_prefix: doc_sha256_prefix.to_ascii_lowercase(),
                part_count,
                msg_id,
            })
        }
    }
}

/// Update ONLY the Spot head pointer inside `existing_about`, preserving all unrelated text.
/// Refuses to overwrite if the result exceeds `about_limit`.
pub fn splice_head_pointer(
    existing_about: &str,
    pointer: &SpotHeadPointer,
    about_limit: usize,
) -> Result<String, SpotPeerError> {
    let marker = pointer.format_marker();
    let spans = find_pointer_spans(existing_about)?;
    let updated = match spans.as_slice() {
        [] => {
            if existing_about.trim().is_empty() {
                marker
            } else {
                format!("{}\n{marker}", existing_about.trim_end())
            }
        }
        [(start, end)] => {
            let mut out = String::with_capacity(existing_about.len() + marker.len());
            out.push_str(&existing_about[..*start]);
            out.push_str(&marker);
            out.push_str(&existing_about[*end..]);
            out
        }
        _ => return Err(SpotPeerError::HeadPointerAmbiguous),
    };
    let actual = updated.chars().count();
    if actual > about_limit {
        return Err(SpotPeerError::AboutLimitExceeded {
            limit: about_limit,
            actual,
        });
    }
    Ok(updated)
}

/// Remove ONLY the confirmed Spot head pointer from `existing_about`, keeping unrelated text.
pub fn strip_head_pointer(existing_about: &str) -> Result<String, SpotPeerError> {
    let spans = find_pointer_spans(existing_about)?;
    match spans.as_slice() {
        [] => Err(SpotPeerError::HeadPointerMissing),
        [(start, end)] => {
            let before = existing_about[..*start].trim_end();
            let after = existing_about[*end..].trim_start();
            let out = match (before.is_empty(), after.is_empty()) {
                (true, true) => String::new(),
                (false, true) => before.to_string(),
                (true, false) => after.to_string(),
                (false, false) => format!("{before}\n{after}"),
            };
            Ok(out)
        }
        _ => Err(SpotPeerError::HeadPointerAmbiguous),
    }
}

fn find_pointer_spans(about: &str) -> Result<Vec<(usize, usize)>, SpotPeerError> {
    let mut spans = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = about[cursor..].find(POINTER_ANY_VERSION_PREFIX) {
        let start = cursor + rel;
        let tail = &about[start..];
        let Some(end_rel) = tail.find(']') else {
            return Err(SpotPeerError::HeadPointerMalformed);
        };
        let end = start + end_rel + 1;
        spans.push((start, end));
        cursor = end;
    }
    Ok(spans)
}

// Access hashes are account-local capabilities, never a cross-reader identity.
fn stable_pointer_id(raw: &str) -> String {
    if let Ok(crate::spot::transport::DecodedLivePeer::Channel { id, .. }) =
        crate::spot::transport::DecodedLivePeer::parse(&PeerId(raw.into()))
    {
        format!("tg_channel_{id}")
    } else {
        raw.to_owned()
    }
}
