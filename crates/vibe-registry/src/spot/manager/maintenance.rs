//! Explicit initialization, access export, and verified head recovery.
use super::{SpotManagerError, save_new_spot_entry};
use crate::spot::{
    accounts::{AccountManager, PinnedAccount},
    catalog::SpotCatalogClient,
    peers::*,
    spot_telegram_locator,
    transport::*,
    wire::*,
};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Cursor, Write},
    path::Path,
};
use vibe_core::{
    GlobalRegistryConfig,
    manifest::RegistrySection,
    spot::{SpotAccessFile, SpotEndpointDecl, SpotRegistryConfig, SpotSecret, SpotTransportKind},
};
fn refuse(s: &str) -> SpotManagerError {
    SpotManagerError::RegistryConfig(s.into())
}
pub fn connect_chat(
    a: &PinnedAccount,
    link: &str,
    consent: &mut dyn JoinConsentPrompt,
    t: &dyn TelegramTransport,
) -> Result<(TelegramTarget, PeerInfo), SpotManagerError> {
    let target = parse_telegram_target(link)?;
    let PeerConnectOutcome::Connected { peer, .. } = connect_peer(
        a,
        &target,
        &PeerConnectOptions {
            interactive: true,
            ..Default::default()
        },
        consent,
        t,
    )?
    else {
        return Err(SpotPeerError::InvitePendingApproval.into());
    };
    Ok((target, peer))
}
#[allow(clippy::too_many_arguments)]
pub fn init_spot_in_existing_chat(
    m: &AccountManager,
    a: &PinnedAccount,
    path: &Path,
    alias: &str,
    link: &str,
    plain: bool,
    export: Option<&Path>,
    account: Option<&str>,
    consent: &mut dyn JoinConsentPrompt,
    t: &dyn TelegramTransport,
) -> Result<RegistrySection, SpotManagerError> {
    init_spot_with_carrier(
        m, a, path, alias, link, plain, false, export, account, consent, t,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn init_spot_with_carrier(
    m: &AccountManager,
    a: &PinnedAccount,
    path: &Path,
    alias: &str,
    link: &str,
    plain: bool,
    raw: bool,
    export: Option<&Path>,
    account: Option<&str>,
    consent: &mut dyn JoinConsentPrompt,
    t: &dyn TelegramTransport,
) -> Result<RegistrySection, SpotManagerError> {
    if (plain || raw) && export.is_some() || plain && raw {
        return Err(refuse("plain repositories need no access file"));
    }
    if path.exists()
        && GlobalRegistryConfig::load_from(path)
            .map_err(|_| refuse("invalid registry configuration"))?
            .registries
            .iter()
            .any(|r| r.name == alias)
    {
        return Err(SpotManagerError::RepoAlreadyExists { name: alias.into() });
    }
    let (target, peer) = connect_chat(a, link, consent, t)?;
    if !matches!(
        parse_head_pointer(&peer.about, &peer.id),
        Err(SpotPeerError::HeadPointerMissing)
    ) {
        return Err(refuse(
            "chat already has a Spot marker; use add, import or recover instead",
        ));
    }
    let repo = crate::spot::publish::random_id("spotrepo")?;
    let locator = spot_telegram_locator(&repo);
    let (endpoint, invite) = match target {
        TelegramTarget::PublicUsername(u) => {
            (format!("https://t.me/{}", u.to_ascii_lowercase()), None)
        }
        TelegramTarget::PrivateChannelId(id) => (format!("https://t.me/c/{id}"), None),
        TelegramTarget::PrivateInviteHash(h) => (
            locator.clone(),
            Some(SpotSecret(format!("https://t.me/+{h}"))),
        ),
        _ => return Err(SpotPeerError::InvalidTelegramTarget.into()),
    };
    let record = if plain || raw {
        if let Some(inv) = &invite {
            m.layout().store_plain_invite(alias, &repo, &inv.0)?;
        }
        None
    } else {
        Some(m.create_repo_key(&repo, invite)?)
    };
    let key = match &record {
        Some(r) => SpotProtection::Encrypted(SpotKey::from_base64(&r.key_b64.0)?),
        None if raw => SpotProtection::Raw,
        None => SpotProtection::Plain,
    };
    let publication = crate::spot::publish::random_id("genesis")?;
    let (pngs, sha) = if raw {
        let (b, h) = crate::spot::wire::encode_raw_meta(&SpotMetaSnapshot::empty(&repo))?;
        (vec![b], h)
    } else {
        encode_document_parts(
            &EncodeOptions {
                repo_id: repo.clone(),
                pub_id: publication.clone(),
                kind: SpotDocumentKind::Meta,
                max_chunk_plaintext: 1024 * 1024,
                cover: CoverSpec::Meta,
            },
            &key,
            &SpotMetaSnapshot::empty(&repo).to_json_bytes()?,
        )?
    };
    let caption = crate::spot::wire::raw::meta_caption(&repo, &publication, 0);
    let mut first = None;
    for png in &pngs {
        let msg = t.send_document(
            &a.session,
            &peer.id,
            if raw {
                crate::spot::wire::raw::META_NAME
            } else {
                "meta.png"
            },
            if raw { "application/json" } else { "image/png" },
            png,
            if raw { &caption } else { "spot:meta" },
        )?;
        first.get_or_insert(msg.local_msg_id);
    }
    let current = t.get_peer_info(&a.session, &peer.id)?;
    if current.about != peer.about {
        return Err(refuse(
            "chat description changed during initialization; left untouched",
        ));
    }
    let pointer = SpotHeadPointer::for_peer(&peer, publication, &sha, pngs.len() as u16, first);
    t.edit_peer_about(
        &a.session,
        &peer.id,
        &splice_head_pointer(&current.about, &pointer, current.about_limit)?,
    )?;
    let head = resolve_head(a, &peer.id, &repo, &key, Some(m.layout()), None, false, t)?;
    if head.doc_sha256 != sha {
        return Err(SpotPeerError::HeadDigestMismatch.into());
    }
    let entry = RegistrySection::new_spot(
        alias,
        SpotRegistryConfig {
            carrier: raw.then_some(vibe_core::spot::SpotCarrier::Raw),
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(endpoint),
            },
            data: None,
            depth: None,
            account: account.filter(|s| *s != "default").map(str::to_owned),
            repo_id: Some(repo),
            key_ref: record.map(|r| r.key_ref),
        },
    );
    if let Some(p) = export {
        write_access(&repository_access(m, &entry)?, alias, p, false)?;
    }
    save_new_spot_entry(path, entry.clone())?;
    Ok(entry)
}
pub fn repository_access(
    m: &AccountManager,
    reg: &RegistrySection,
) -> Result<SpotAccessFile, SpotManagerError> {
    let s = reg
        .spot
        .as_ref()
        .ok_or_else(|| refuse("not a Spot registry"))?;
    let k =
        m.load_repo_key(s.key_ref.as_deref().ok_or_else(|| {
            refuse("plain repositories need no access file; share the chat link")
        })?)?;
    if s.repo_id.as_ref() != Some(&k.repo_id) {
        return Err(refuse("key belongs to a different repository"));
    }
    let mut endpoint = s.registry.clone();
    if endpoint
        .url
        .as_deref()
        .is_some_and(crate::spot::is_spot_locator)
    {
        endpoint.url = Some(
            k.invite
                .as_ref()
                .ok_or_else(|| refuse("private locator unavailable"))?
                .0
                .clone(),
        );
    }
    let a = SpotAccessFile {
        schema: 1,
        protocol: "vibe-spot-access/1".into(),
        repo_id: k.repo_id,
        name: Some(reg.name.clone()),
        key_b64: k.key_b64,
        registry: endpoint,
        data: s.data.clone(),
        invite: k.invite,
        depth: s.depth,
        required_features: vec![],
    };
    a.validate().map_err(refuse)?;
    Ok(a)
}
pub fn access_bytes(
    a: &SpotAccessFile,
    name: &str,
    zip: bool,
) -> Result<Vec<u8>, SpotManagerError> {
    a.validate().map_err(refuse)?;
    let json = serde_json::to_vec_pretty(a).map_err(|_| refuse("cannot encode access document"))?;
    if !zip {
        return Ok(json);
    }
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(refuse("invalid access archive name"));
    }
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file(
        format!("{name}-spot-access.json"),
        zip::write::SimpleFileOptions::default().unix_permissions(0o600),
    )
    .map_err(|_| refuse("cannot encode access ZIP"))?;
    w.write_all(&json)
        .map_err(|_| refuse("cannot write access ZIP"))?;
    Ok(w.finish()
        .map_err(|_| refuse("cannot finish access ZIP"))?
        .into_inner())
}
pub fn write_access(
    a: &SpotAccessFile,
    name: &str,
    path: &Path,
    zip: bool,
) -> Result<(), SpotManagerError> {
    let bytes = access_bytes(a, name, zip)?;
    let parent = path
        .parent()
        .filter(|s| !s.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| refuse("cannot create private export"))?;
    tmp.write_all(&bytes)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| refuse("cannot write private export"))?;
    tmp.persist(path)
        .map_err(|_| refuse("cannot finalize private export"))?;
    Ok(())
}
/// Read candidate META documents with the enrolled protection, and refuse a fork at the newest generation.
pub fn recover_head_pointer(
    c: &SpotCatalogClient,
    t: &dyn TelegramTransport,
) -> Result<u64, SpotManagerError> {
    if c.offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let original = t.get_peer_info(&c.account.session, &c.peer.id)?;
    let mut before = None;
    let mut seen = HashSet::new();
    let mut best = BTreeMap::new();
    let mut highest = None;
    for page_num in 0..1024 {
        let page = t.get_history_page(&c.account.session, &c.peer.id, before, 100)?;
        let next = page.messages.iter().map(|m| m.local_msg_id).min();
        for msg in page.messages {
            let Some(doc) = msg.document else { continue };
            if c.key.is_raw()
                && (doc.filename != crate::spot::wire::raw::META_NAME
                    || doc.size_bytes > crate::spot::wire::raw::META_LIMIT)
            {
                continue;
            }
            if doc.size_bytes > MAX_PART_PNG_BYTES {
                continue;
            }
            let bytes = t.download_document_limited(
                &c.account.session,
                &c.peer.id,
                &doc.doc_id,
                MAX_PART_PNG_BYTES,
            )?;
            if c.key.is_raw() {
                if doc.filename != crate::spot::wire::raw::META_NAME
                    || doc.mime_type != "application/json"
                {
                    continue;
                }
                let Ok((snap, sha)) = crate::spot::wire::decode_raw_meta(&bytes, Some(&c.repo_id))
                else {
                    continue;
                };
                let Some((_, id)) = msg.text.rsplit_once(" pub=") else {
                    continue;
                };
                if !crate::spot::wire::is_valid_id(id)
                    || msg.text
                        != crate::spot::wire::raw::meta_caption(&c.repo_id, id, snap.generation)
                {
                    continue;
                }
                if highest.is_none_or(|n| snap.generation > n) {
                    best.clear();
                    highest = Some(snap.generation)
                }
                if highest == Some(snap.generation) {
                    best.insert(
                        sha.clone(),
                        SpotHeadPointer::for_peer(&c.peer, id, &sha, 1, Some(msg.local_msg_id)),
                    );
                }
                continue;
            }
            let Ok(info) = inspect_png_header(&bytes) else {
                continue;
            };
            let h = info.header;
            if h.repo_id != c.repo_id
                || h.kind != SpotDocumentKind::Meta
                || !seen.insert(h.pub_id.clone())
            {
                continue;
            }
            let (parts, mids) = match fetch_publication_parts(
                &c.account,
                &c.peer,
                &c.repo_id,
                &h.pub_id,
                h.part_count,
                &[],
                t,
            ) {
                Ok(parts) => parts,
                Err(SpotPeerError::HeadDocumentNotFound) => continue,
                Err(e) => return Err(e.into()),
            };
            let refs: Vec<_> = parts.iter().map(Vec::as_slice).collect();
            let Ok(verified) = decode_document_parts(
                &refs,
                &c.key,
                Some(&c.repo_id),
                Some(&h.pub_id),
                Some(SpotDocumentKind::Meta),
            ) else {
                continue;
            };
            let Ok(snap) = SpotMetaSnapshot::from_json_bytes(&verified.plaintext, Some(&c.repo_id))
            else {
                continue;
            };
            if highest.is_none_or(|n| snap.generation > n) {
                best.clear();
                highest = Some(snap.generation);
            }
            if highest == Some(snap.generation) {
                best.insert(
                    verified.doc_sha256.clone(),
                    SpotHeadPointer::for_peer(
                        &c.peer,
                        h.pub_id,
                        &verified.doc_sha256,
                        h.part_count,
                        mids.first().copied(),
                    ),
                );
            }
        }
        if !page.has_more {
            break;
        }
        if page_num == 1023 || next.is_none() || next == before {
            return Err(refuse("history scan incomplete; pointer not changed"));
        }
        before = next;
    }
    if best.len() != 1 {
        return Err(refuse(
            "no unique verified newest META; pointer not changed",
        ));
    }
    let (sha, pointer) = best
        .into_iter()
        .next()
        .ok_or_else(|| refuse("no recoverable META"))?;
    let fresh = t.get_peer_info(&c.account.session, &c.peer.id)?;
    if fresh.about != original.about {
        return Err(refuse("chat changed during recovery; retry"));
    }
    let updated = splice_head_pointer(&fresh.about, &pointer, fresh.about_limit)?;
    t.edit_peer_about(&c.account.session, &c.peer.id, &updated)?;
    let head = c.resolve_head(highest)?;
    if head.doc_sha256 != sha {
        return Err(SpotPeerError::HeadDigestMismatch.into());
    }
    Ok(head.snapshot.generation)
}
