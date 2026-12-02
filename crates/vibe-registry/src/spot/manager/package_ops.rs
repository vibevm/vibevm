//! Act on a coordinate only after its publication identity has been verified.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-PACKAGE");
use super::{PhysicalMessageDeletePlan, SpotManagerError};
use crate::spot::{
    catalog::SpotCatalogClient,
    publish::{apply_meta_mutation_with_rebase, random_id},
    transport::TelegramTransport,
    wire::*,
};
fn invalid(s: &str) -> SpotManagerError {
    SpotManagerError::RegistryConfig(s.into())
}
pub fn delete_plan(
    c: &SpotCatalogClient,
    g: &str,
    n: &str,
    v: &str,
    t: &dyn TelegramTransport,
) -> Result<PhysicalMessageDeletePlan, SpotManagerError> {
    let (entry, ids) = verified_parts(c, g, n, v, t)?;
    Ok(PhysicalMessageDeletePlan {
        pub_id: entry.pub_id,
        peer_id: c.peer.id.clone(),
        msg_ids: ids,
    })
}
/// Change only the first verified post. Basic groups require account-local message IDs.
pub fn edit_package_caption(
    c: &SpotCatalogClient,
    g: &str,
    n: &str,
    v: &str,
    note: &crate::spot::markdown::FormattedTelegramText,
    t: &dyn TelegramTransport,
) -> Result<u64, SpotManagerError> {
    if c.offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    crate::spot::markdown::validate_caption(&note.text)?;
    let (entry, ids) = verified_parts(c, g, n, v, t)?;
    if entry.kind != SpotEntryKind::Package {
        return Err(invalid("not a package post"));
    }
    let id = ids
        .first()
        .copied()
        .ok_or_else(|| invalid("missing verified package post"))?;
    t.edit_message_caption(
        &c.account.session,
        &c.peer.id,
        id,
        &note.text,
        &note.entities,
    )?;
    Ok(id)
}
fn verified_parts(
    c: &SpotCatalogClient,
    g: &str,
    n: &str,
    v: &str,
    t: &dyn TelegramTransport,
) -> Result<(SpotMetaEntry, Vec<u64>), SpotManagerError> {
    let head = c.resolve_head_fresh(None)?;
    let e = head
        .snapshot
        .entries
        .iter()
        .find(|e| e.group == g && e.name == n && e.version == v)
        .ok_or_else(|| invalid("package coordinate not found in verified META"))?;
    let ids =
        crate::spot::publish::verified_message_ids(&c.account, &c.peer, &c.repo_id, &c.key, e, t)?;
    Ok((e.clone(), ids))
}
#[allow(clippy::too_many_arguments)]
pub fn add_package_redirect(
    c: &SpotCatalogClient,
    g: &str,
    n: &str,
    v: &str,
    target: &str,
    description: Option<String>,
    new_meta: bool,
    t: &dyn TelegramTransport,
) -> Result<crate::spot::publish::MetaMutationReport, SpotManagerError> {
    if c.key.is_raw() {
        return Err(invalid(
            "redirect publications are not supported in raw repositories",
        ));
    }
    if c.offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let _ = vibe_core::PackageRef::parse(&format!("{g}/{n}@={v}"))
        .map_err(|_| invalid("invalid package coordinate"))?;
    semver::Version::parse(v).map_err(|_| invalid("invalid package version"))?;
    let head = c.resolve_head_fresh(None)?;
    let id = if let Some(id) = target.strip_prefix("pub:").or_else(|| {
        target
            .strip_prefix("spot-tg://same-peer/")
            .map(|s| s.split('?').next().unwrap_or(s))
    }) {
        id.to_owned()
    } else if let Some(link) = crate::spot::share_link::parse_telegram_message_link(target) {
        use crate::spot::peers::TelegramTarget;
        let peer = match link.target {
            TelegramTarget::PublicUsername(u) => t.resolve_public_peer(&c.account.session, &u)?,
            TelegramTarget::PrivateChannelId(id) => {
                t.resolve_channel_by_id(&c.account.session, id)?
            }
            _ => return Err(invalid("unsupported redirect target")),
        };
        if peer.id != c.peer.id {
            return Err(invalid("target must belong to the same repository"));
        }
        let m = t
            .get_message_by_id(&c.account.session, &peer.id, link.msg_id)?
            .filter(|m| m.local_msg_id == link.msg_id)
            .and_then(|m| m.document)
            .ok_or_else(|| invalid("target document missing"))?;
        let bytes = t.download_document_limited(
            &c.account.session,
            &peer.id,
            &m.doc_id,
            MAX_PART_PNG_BYTES,
        )?;
        let h = inspect_png_header(&bytes)?.header;
        if h.repo_id != c.repo_id || h.kind != SpotDocumentKind::Package {
            return Err(invalid("target is not a package from this repository"));
        }
        h.pub_id
    } else {
        return Err(invalid(
            "use a verified same-repository Telegram package link or pub:<publication-id>",
        ));
    };
    let e = head
        .snapshot
        .entries
        .iter()
        .find(|e| e.pub_id == id && e.kind == SpotEntryKind::Package)
        .ok_or_else(|| invalid("target publication is absent from verified META"))?;
    if e.group != g || e.name != n || e.version != v {
        return Err(invalid(
            "redirect coordinate must match the verified target manifest",
        ));
    }
    c.fetch_package_default(&e.group, &e.name, &e.version, None)?;
    let payload = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: vibe_core::spot::SpotTransportKind::Telegram,
        target_locator: format!("spot-tg://same-peer/{id}?parts={}", e.part_count),
        expected_doc_sha256: e.doc_sha256.clone(),
        expected_content_sha256: e.content_sha256.clone(),
        target_pub_id: Some(id),
        required_features: vec![],
    };
    let same = |x: &SpotMetaEntry| x.group == g && x.name == n && x.version == v;
    let pub_id = random_id("redir")?;
    let (pngs, sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: c.repo_id.clone(),
            pub_id: pub_id.clone(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: format!("{g}/{n}"),
                version: v.into(),
            },
        },
        &c.key,
        &payload.to_json_bytes()?,
    )?;
    let mut ids = Vec::new();
    for p in &pngs {
        ids.push(
            t.send_document(
                &c.account.session,
                &c.peer.id,
                "redirect.png",
                "image/png",
                p,
                "spot:redirect",
            )?
            .local_msg_id,
        );
    }
    let entry = SpotMetaEntry {
        group: g.into(),
        name: n.into(),
        version: v.into(),
        kind: SpotEntryKind::Redirect,
        pub_id: pub_id.clone(),
        content_sha256: e.content_sha256.clone(),
        doc_sha256: sha,
        part_count: pngs.len() as u16,
        part_locators: if c.peer.kind.uses_per_account_message_ids() {
            (0..pngs.len())
                .map(|idx| format!("pub:{pub_id}:part:{idx}"))
                .collect()
        } else {
            ids.iter().map(|n| format!("msg:{n}")).collect()
        },
        description,
    };
    let out = apply_meta_mutation_with_rebase(
        &c.account,
        &c.storage,
        &c.peer.id,
        &c.repo_id,
        &c.key,
        new_meta,
        Some(&head),
        &pub_id,
        &ids,
        t,
        |entries| {
            let current = entries.iter_mut().find(|x| same(x)).ok_or_else(|| {
                crate::spot::publish::SpotPublishError::Io("target coordinate disappeared".into())
            })?;
            if current != e {
                return Err(crate::spot::publish::SpotPublishError::Io(
                    "target publication changed".into(),
                ));
            }
            *current = entry.clone();
            Ok(())
        },
    )?;
    c.invalidate_head_cache();
    Ok(out)
}
