//! Only remove superseded posts after verifying their identity and committing META.
use super::SpotPublishError;
use crate::spot::{
    accounts::PinnedAccount,
    peers::fetch_publication_parts,
    transport::{PeerInfo, TelegramTransport},
    wire::*,
};

pub(crate) fn verified_message_ids(
    account: &PinnedAccount,
    peer: &PeerInfo,
    repo_id: &str,
    key: &SpotProtection,
    e: &SpotMetaEntry,
    t: &dyn TelegramTransport,
) -> Result<Vec<u64>, SpotPublishError> {
    if key.is_raw() {
        let (_, id) = crate::spot::peers::raw::archive(account, peer, e, t)?;
        return Ok(vec![id]);
    }
    let (parts, ids) = fetch_publication_parts(
        account,
        peer,
        repo_id,
        &e.pub_id,
        e.part_count,
        &e.part_locators,
        t,
    )?;
    let refs: Vec<_> = parts.iter().map(Vec::as_slice).collect();
    let kind = match e.kind {
        SpotEntryKind::Package => SpotDocumentKind::Package,
        SpotEntryKind::Redirect => SpotDocumentKind::Redirect,
    };
    let d = decode_document_parts(&refs, key, Some(repo_id), Some(&e.pub_id), Some(kind))?;
    if d.doc_sha256 != e.doc_sha256 {
        return Err(crate::spot::peers::SpotPeerError::HeadDigestMismatch.into());
    }
    Ok(ids)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn clean_old(
    account: &PinnedAccount,
    peer: &PeerInfo,
    repo_id: &str,
    key: &SpotProtection,
    old: &SpotMetaEntry,
    protected: &[u64],
    meta: &[u64],
    t: &dyn TelegramTransport,
) -> (Vec<u64>, Option<String>) {
    let Ok(mut ids) = verified_message_ids(account, peer, repo_id, key, old, t) else {
        return (vec![], Some("could not verify superseded posts".into()));
    };
    ids.retain(|id| !protected.contains(id) && !meta.contains(id));
    if ids.is_empty() {
        return (vec![], None);
    }
    match t.delete_messages(&account.session, &peer.id, &ids) {
        Ok(result) => (
            result.deleted,
            (!result.refused.is_empty()).then(|| "some deletions were refused".into()),
        ),
        Err(_) => (vec![], Some("Telegram did not confirm deletion".into())),
    }
}
