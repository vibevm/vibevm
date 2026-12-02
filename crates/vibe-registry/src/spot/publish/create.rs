//! Resumable remote Spot repository creation (`PROP-088#UI-CREATE`, `PROP-086#SPOT-RIGHTS`).
//!
//! Creates the Telegram channel/group, generates repo ID and 32-byte key, publishes &
//! verifies the initial empty META snapshot, writes the head pointer to `about` (preserving
//! initial description text), builds a secret-free `RegistrySection`, and optionally exports
//! a validated `0o600` `SpotAccessFile`.
//!
//! If a failure occurs AFTER peer creation, the secret-free `CreateRepoReceipt` preserves
//! the existing `peer_id` and `key_ref` so retrying with the same `op_id` resumes on that
//! exact chat instead of creating a duplicate chat!
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE");

use crate::spot::progress::{self, Phase};
use std::path::PathBuf;

use vibe_core::manifest::RegistrySection;
use vibe_core::spot::{SpotAccessFile, SpotEndpointDecl, SpotSecret, SpotTransportKind};

use crate::spot::accounts::{AccountManager, PinnedAccount};
use crate::spot::peers::{SpotHeadPointer, resolve_head, splice_head_pointer};
use crate::spot::transport::{PeerInfo, PeerKind, TelegramError, TelegramTransport};
use crate::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, SpotMetaSnapshot, SpotProtection,
    encode_document_parts,
};

use super::SpotPublishError;
use super::receipt::{
    CreateRepoReceipt, load_create_receipt, random_id, reconcile_sent_parts, save_create_receipt,
};

/// Request to create a brand-new Spot repository in Telegram.
#[derive(Debug, Clone)]
pub struct CreateRepoRequest {
    pub data_endpoint: Option<SpotEndpointDecl>,
    pub alias: String,
    pub kind: PeerKind,
    pub title: String,
    pub initial_about: String,
    pub repo_id: Option<String>,
    pub op_id: Option<String>,
    pub export_access_to: Option<PathBuf>,
}

/// Result of creating (or resuming creation of) a remote Spot repository.
#[derive(Debug, Clone)]
pub struct CreateRepoReport {
    pub repo_id: String,
    pub peer: PeerInfo,
    pub key_ref: String,
    pub locator_ref: String,
    pub registry_entry: RegistrySection,
    pub head_pointer: SpotHeadPointer,
    pub head_doc_sha256: String,
    pub exported_access_path: Option<PathBuf>,
    pub resumed_existing_peer: bool,
    pub completed_steps: Vec<String>,
}

/// Create (or resume creating) a remote Spot repository under `account`.
pub fn create_spot_repo(
    accounts: &AccountManager,
    account: &PinnedAccount,
    req: &CreateRepoRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CreateRepoReport, SpotPublishError> {
    create_with_mode(accounts, account, req, false, false, offline, transport)
}
impl CreateRepoRequest {
    pub(crate) fn create_plain(
        &self,
        accounts: &AccountManager,
        account: &PinnedAccount,
        raw: bool,
        offline: bool,
        transport: &dyn TelegramTransport,
    ) -> Result<CreateRepoReport, SpotPublishError> {
        create_with_mode(accounts, account, self, true, raw, offline, transport)
    }
}
fn create_with_mode(
    accounts: &AccountManager,
    account: &PinnedAccount,
    req: &CreateRepoRequest,
    plain: bool,
    raw: bool,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CreateRepoReport, SpotPublishError> {
    if plain && req.export_access_to.is_some() {
        return Err(SpotPublishError::Io(
            "plain repositories have no access file; share the chat link instead".into(),
        ));
    }
    if offline {
        return Err(SpotPublishError::OfflineWriteForbidden);
    }
    if !req.kind.is_supported_for_spot() {
        return Err(SpotPublishError::DirectDialogUnsupported);
    }

    let op_id = match &req.op_id {
        Some(id) => id.clone(),
        None => random_id("create")?,
    };
    let mut completed_steps = Vec::new();
    let existing = load_create_receipt(accounts.layout(), &account.account_id, &op_id)?;
    let resumed_existing_peer = existing.as_ref().is_some_and(|r| r.peer_id.is_some());

    let mut receipt = match existing {
        Some(r) if r.raw != raw || r.plain != plain || r.alias != req.alias => {
            return Err(SpotPublishError::Io(
                "create receipt does not match alias or protection".into(),
            ));
        }
        Some(r) => r,
        None => CreateRepoReceipt {
            raw,
            plain,
            op_id: op_id.clone(),
            alias: req.alias.clone(),
            repo_id: match &req.repo_id {
                Some(id) => id.clone(),
                None => random_id("spotrepo")?,
            },
            peer_id: None,
            key_ref: None,
            initial_meta_pub_id: None,
            initial_meta_doc_sha256: None,
            initial_meta_msg_ids: Vec::new(),
            head_set: false,
        },
    };

    // Step 1: Create peer (ONLY if not already created in receipt!).
    let peer = if let Some(existing_peer_id) = &receipt.peer_id {
        let info = transport.get_peer_info(&account.session, existing_peer_id)?;
        completed_steps.push("resumed_existing_peer".into());
        info
    } else {
        progress::emit(Phase::CreateChat(progress::safe_label(&req.title)));
        let (peer_info, invite_hash) =
            transport.create_peer(&account.session, req.kind, &req.title, &req.initial_about)?;
        let invite_url = format!("https://t.me/+{invite_hash}");
        receipt.peer_id = Some(peer_info.id.clone());
        if plain {
            if peer_info.username.is_none() {
                accounts
                    .layout()
                    .store_plain_invite(&req.alias, &receipt.repo_id, &invite_url)?;
            }
        } else {
            receipt.key_ref = Some(
                accounts
                    .create_repo_key(&receipt.repo_id, Some(SpotSecret(invite_url)))?
                    .key_ref,
            );
        }
        save_create_receipt(accounts.layout(), &account.account_id, &receipt)?;
        completed_steps.push("created_peer_and_key".into());
        peer_info
    };

    let record = receipt
        .key_ref
        .as_deref()
        .map(|r| accounts.load_repo_key(r))
        .transpose()?;
    let (key, key_ref) = match (plain, record.as_ref()) {
        (true, None) => (
            if raw {
                SpotProtection::Raw
            } else {
                SpotProtection::Plain
            },
            String::new(),
        ),
        (false, Some(record)) => (
            SpotProtection::Encrypted(SpotKey::from_base64(&record.key_b64.0)?),
            record.key_ref.clone(),
        ),
        _ => {
            return Err(SpotPublishError::Io(
                "invalid protection state in create receipt".into(),
            ));
        }
    };
    // Step 2: Publish & verify initial empty META snapshot (reconciling on timeout!).
    let meta_pub_id = receipt
        .initial_meta_pub_id
        .clone()
        .unwrap_or_else(|| format!("meta-init-{}", receipt.op_id));
    receipt.initial_meta_pub_id = Some(meta_pub_id.clone());

    let (meta_doc_sha, meta_msg_ids) = if !receipt.initial_meta_msg_ids.is_empty()
        && let Some(sha) = &receipt.initial_meta_doc_sha256
    {
        completed_steps.push("reused_initial_meta".into());
        (sha.clone(), receipt.initial_meta_msg_ids.clone())
    } else {
        let already = reconcile_sent_parts(
            account,
            &peer.id,
            &receipt.repo_id,
            &meta_pub_id,
            SpotDocumentKind::Meta,
            transport,
        )?;
        if !already.is_empty()
            && let Some(sha) = &receipt.initial_meta_doc_sha256
        {
            let mids: Vec<u64> = already.into_values().collect();
            receipt.initial_meta_msg_ids = mids.clone();
            save_create_receipt(accounts.layout(), &account.account_id, &receipt)?;
            completed_steps.push("reconciled_initial_meta".into());
            (sha.clone(), mids)
        } else {
            let empty_snap = SpotMetaSnapshot::empty(&receipt.repo_id);
            let meta_bytes = empty_snap.to_json_bytes()?;
            let (meta_pngs, doc_sha) = if raw {
                let (b, h) = crate::spot::wire::encode_raw_meta(&empty_snap)?;
                (vec![b], h)
            } else {
                encode_document_parts(
                    &EncodeOptions {
                        repo_id: receipt.repo_id.clone(),
                        pub_id: meta_pub_id.clone(),
                        kind: SpotDocumentKind::Meta,
                        max_chunk_plaintext: 1024 * 1024,
                        cover: CoverSpec::Meta,
                    },
                    &key,
                    &meta_bytes,
                )?
            };
            receipt.initial_meta_doc_sha256 = Some(doc_sha.clone());
            save_create_receipt(accounts.layout(), &account.account_id, &receipt)?;

            let mut mids = Vec::with_capacity(meta_pngs.len());
            for (idx, png) in meta_pngs.iter().enumerate() {
                let filename = if raw {
                    crate::spot::wire::raw::META_NAME.into()
                } else {
                    format!("meta-init-{idx}.png")
                };

                progress::emit(Phase::UpdateIndex {
                    filename: filename.clone(),
                    generation: 0,
                    reuse: false,
                });
                match transport.send_document(
                    &account.session,
                    &peer.id,
                    &filename,
                    if raw { "application/json" } else { "image/png" },
                    png,
                    crate::spot::wire::META_CAPTION,
                ) {
                    Ok(mref) => mids.push(mref.local_msg_id),
                    Err(TelegramError::TimeoutAfterWrite) => {
                        let rec = reconcile_sent_parts(
                            account,
                            &peer.id,
                            &receipt.repo_id,
                            &meta_pub_id,
                            SpotDocumentKind::Meta,
                            transport,
                        )?;
                        if let Some(&mid) = rec.get(&(idx as u16)) {
                            mids.push(mid);
                        } else {
                            return Err(SpotPublishError::CreateFailedAfterPeer {
                                peer_id: peer.id.clone(),
                                repo_id: receipt.repo_id.clone(),
                                key_ref,
                                failed_step: "publish_initial_meta",
                                reason: TelegramError::TimeoutAfterWrite.to_string(),
                            });
                        }
                    }
                    Err(err) => {
                        return Err(SpotPublishError::CreateFailedAfterPeer {
                            peer_id: peer.id.clone(),
                            repo_id: receipt.repo_id.clone(),
                            key_ref,
                            failed_step: "publish_initial_meta",
                            reason: err.to_string(),
                        });
                    }
                }
            }
            receipt.initial_meta_msg_ids = mids.clone();
            save_create_receipt(accounts.layout(), &account.account_id, &receipt)?;
            completed_steps.push("published_initial_meta".into());
            (doc_sha, mids)
        }
    };

    // Step 3: Splice head pointer into `about` (preserving existing description) and verify read-back!
    let pointer = SpotHeadPointer::for_peer(
        &peer,
        &meta_pub_id,
        &meta_doc_sha,
        meta_msg_ids.len() as u16,
        meta_msg_ids.first().copied(),
    );
    let fresh_peer = transport.get_peer_info(&account.session, &peer.id)?;
    let updated_about = splice_head_pointer(&fresh_peer.about, &pointer, fresh_peer.about_limit)
        .map_err(|e| SpotPublishError::CreateFailedAfterPeer {
            peer_id: peer.id.clone(),
            repo_id: receipt.repo_id.clone(),
            key_ref: key_ref.clone(),
            failed_step: "edit_peer_about",
            reason: e.to_string(),
        })?;
    match transport.edit_peer_about(&account.session, &peer.id, &updated_about) {
        Ok(()) | Err(TelegramError::TimeoutAfterWrite) => {}
        Err(err) => {
            return Err(SpotPublishError::CreateFailedAfterPeer {
                peer_id: peer.id.clone(),
                repo_id: receipt.repo_id.clone(),
                key_ref,
                failed_step: "edit_peer_about",
                reason: err.to_string(),
            });
        }
    }

    // Verify head actually reads back identically!
    progress::emit(Phase::VerifyIndex(if raw {
        crate::spot::wire::raw::META_NAME.into()
    } else {
        "meta-init-0.png".into()
    }));
    let verified_head = resolve_head(
        account,
        &peer.id,
        &receipt.repo_id,
        &key,
        Some(accounts.layout()),
        None,
        false,
        transport,
    )
    .map_err(|e| SpotPublishError::CreateFailedAfterPeer {
        peer_id: peer.id.clone(),
        repo_id: receipt.repo_id.clone(),
        key_ref: key_ref.clone(),
        failed_step: "verify_initial_head",
        reason: e.to_string(),
    })?;
    receipt.head_set = true;
    save_create_receipt(accounts.layout(), &account.account_id, &receipt)?;
    completed_steps.push("verified_initial_head".into());

    // Step 4: Build secret-free RegistrySection and optionally export private 0o600 SpotAccessFile.
    let locator_ref = crate::spot::spot_telegram_locator(&receipt.repo_id);
    let (registry_entry, exported_access_path) = if let Some(key_record) = record {
        let public_or_invite_url = match (&verified_head.peer.username, &key_record.invite) {
            (Some(user), _) => format!("https://t.me/{user}"),
            (None, Some(inv)) => inv.0.clone(),
            (None, None) => crate::spot::spot_telegram_locator(&receipt.repo_id),
        };
        let access = SpotAccessFile {
            schema: 1,
            protocol: "vibe-spot-access/1".into(),
            repo_id: receipt.repo_id.clone(),
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(public_or_invite_url),
            },
            key_b64: key_record.key_b64.clone(),
            name: Some(req.alias.clone()),
            data: req.data_endpoint.clone(),
            invite: key_record.invite.clone(),
            depth: None,
            required_features: vec![],
        };

        let registry_entry = access.to_registry_entry(&req.alias, &key_ref, &locator_ref);

        let mut exported_access_path = None;
        if let Some(dest) = &req.export_access_to {
            accounts.export_access_file(&access, dest)?;
            exported_access_path = Some(dest.clone());
            completed_steps.push("exported_access_file".into());
        }

        (registry_entry, exported_access_path)
    } else {
        let url = verified_head
            .peer
            .username
            .as_ref()
            .map(|u| format!("https://t.me/{u}"))
            .unwrap_or_else(|| locator_ref.clone());
        (
            RegistrySection::new_spot(
                &req.alias,
                vibe_core::spot::SpotRegistryConfig {
                    carrier: raw.then_some(vibe_core::spot::SpotCarrier::Raw),
                    registry: SpotEndpointDecl {
                        r#type: Some(SpotTransportKind::Telegram),
                        url: Some(url),
                    },
                    repo_id: Some(receipt.repo_id.clone()),
                    key_ref: None,
                    depth: None,
                    data: req.data_endpoint.clone(),
                    account: None,
                },
            ),
            None,
        )
    };
    Ok(CreateRepoReport {
        repo_id: receipt.repo_id,
        peer: verified_head.peer,
        key_ref,
        locator_ref,
        registry_entry,
        head_pointer: pointer,
        head_doc_sha256: verified_head.doc_sha256,
        exported_access_path,
        resumed_existing_peer,
        completed_steps,
    })
}
