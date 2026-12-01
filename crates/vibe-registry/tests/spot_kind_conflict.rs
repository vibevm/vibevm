//! Integration tests for `SPOT14-REDIRECT` / S12 (`PROP-087#WIRE-KIND`, `#WIRE-INDEX`).

use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::resolve::{
    DecodedSpotMessage, SpotResolveError, decode_and_classify_publication, parse_caption_kind_hint,
    scan_message_png,
};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SPOT_REDIRECT_PROTOCOL, SpotDocumentKind, SpotEntryKind, SpotKey,
    SpotMetaSnapshot, SpotRedirectPayload, SpotWireError, encode_document_parts,
    render_default_cover,
};

#[test]
fn spot_kind_conflict() {
    let key = SpotKey::from_bytes([0x77u8; 32]);
    let repo_id = "repo-kind-check";

    // 1. All three authenticated kinds decode cleanly.
    let meta_snap = SpotMetaSnapshot::empty(repo_id);
    let (meta_pngs, meta_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-meta".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &meta_snap.to_json_bytes().unwrap(),
    )
    .unwrap();

    let pkg_bytes = b"synthetic-tar-gz-bytes";
    let (pkg_pngs, pkg_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-pkg".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 8,
            cover: CoverSpec::Package {
                name: "org.demo/pkg".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        pkg_bytes,
    )
    .unwrap();
    assert!(pkg_pngs.len() >= 2);

    let redirect = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: "pub:pub-pkg".into(),
        expected_doc_sha256: pkg_sha.clone(),
        expected_content_sha256: "b".repeat(64),
        target_pub_id: Some("pub-pkg".into()),
        required_features: vec![],
    };
    let (redir_pngs, redir_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-redir".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/pkg".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &redirect.to_json_bytes().unwrap(),
    )
    .unwrap();

    let meta_slices: Vec<&[u8]> = meta_pngs.iter().map(Vec::as_slice).collect();
    let pkg_slices: Vec<&[u8]> = pkg_pngs.iter().map(Vec::as_slice).collect();
    let redir_slices: Vec<&[u8]> = redir_pngs.iter().map(Vec::as_slice).collect();

    assert!(matches!(
        decode_and_classify_publication(
            &meta_slices,
            &key,
            repo_id,
            Some("pub-meta"),
            parse_caption_kind_hint("spot:meta"),
            None,
            false,
        )
        .unwrap(),
        DecodedSpotMessage::Meta { ref doc_sha256, .. } if *doc_sha256 == meta_sha
    ));
    assert!(matches!(
        decode_and_classify_publication(
            &pkg_slices,
            &key,
            repo_id,
            Some("pub-pkg"),
            parse_caption_kind_hint("release package spot:package"),
            Some(SpotEntryKind::Package),
            true,
        )
        .unwrap(),
        DecodedSpotMessage::Package { ref doc_sha256, .. } if *doc_sha256 == pkg_sha
    ));
    assert!(matches!(
        decode_and_classify_publication(
            &redir_slices,
            &key,
            repo_id,
            Some("pub-redir"),
            parse_caption_kind_hint("spot:redirect"),
            Some(SpotEntryKind::Redirect),
            true,
        )
        .unwrap(),
        DecodedSpotMessage::Redirect { ref doc_sha256, .. } if *doc_sha256 == redir_sha
    ));

    // Arbitrary text never classifies a message.
    assert_eq!(parse_caption_kind_hint("look at this nice png"), None);

    // 2. Caption hint conflict with authenticated inner kind is a hard error.
    assert!(matches!(
        decode_and_classify_publication(
            &redir_slices,
            &key,
            repo_id,
            Some("pub-redir"),
            Some(SpotDocumentKind::Package),
            None,
            true,
        ),
        Err(SpotResolveError::KindConflict {
            declared_hint: "package",
            actual_inner: "redirect",
        })
    ));

    // 3. Index row hint conflict with authenticated inner kind is a hard error.
    assert!(matches!(
        decode_and_classify_publication(
            &pkg_slices,
            &key,
            repo_id,
            Some("pub-pkg"),
            None,
            Some(SpotEntryKind::Redirect),
            true,
        ),
        Err(SpotResolveError::KindConflict {
            declared_hint: "redirect",
            actual_inner: "package",
        })
    ));

    // 4. META in a package slot is always refused.
    assert!(matches!(
        decode_and_classify_publication(
            &meta_slices,
            &key,
            repo_id,
            Some("pub-meta"),
            None,
            Some(SpotEntryKind::Package),
            true,
        ),
        Err(SpotResolveError::MetaInPackageSlot)
    ));
    assert!(matches!(
        decode_and_classify_publication(
            &meta_slices,
            &key,
            repo_id,
            Some("pub-meta"),
            None,
            None,
            true,
        ),
        Err(SpotResolveError::MetaInPackageSlot)
    ));

    // 5. Unsupported mandatory required_features in redirect payload fails closed.
    let bad_redir_json = br#"{"schema":1,"protocol":"vibe-spot-redirect/1","target_type":"telegram","target_locator":"pub:x","expected_doc_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","expected_content_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","required_features":["future-v2"]}"#;
    let (bad_redir_pngs, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-future".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        bad_redir_json,
    )
    .unwrap();
    let bad_redir_slices: Vec<&[u8]> = bad_redir_pngs.iter().map(Vec::as_slice).collect();
    assert!(matches!(
        decode_and_classify_publication(&bad_redir_slices, &key, repo_id, None, None, None, true),
        Err(SpotResolveError::Wire(SpotWireError::InvalidPayload(_)))
    ));

    // 6. Unrelated PNG is ignored during chat scan, but fails when resolving an indexed publication.
    let plain_png = render_default_cover(&["RANDOM MEME"]).unwrap();
    assert!(scan_message_png(&plain_png).is_none());
    assert!(matches!(
        decode_and_classify_publication(
            &[plain_png.as_slice()],
            &key,
            repo_id,
            None,
            None,
            None,
            true
        ),
        Err(SpotResolveError::Wire(SpotWireError::MissingPayloadChunk))
    ));

    // 7. Multipart publication missing a part fails cleanly.
    assert!(matches!(
        decode_and_classify_publication(
            &[pkg_pngs[0].as_slice()],
            &key,
            repo_id,
            None,
            None,
            None,
            true
        ),
        Err(SpotResolveError::Wire(SpotWireError::Multipart(_)))
    ));
}
