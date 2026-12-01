//! Authenticated multipart Spot PNG container, archive safety, and independent
//! foreign reader tests (`PROP-087#WIRE-FREEZE`, `#WIRE-PROTECTION`, `#WIRE-PACKAGE`).

use std::fs;
use std::path::Path;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, PNG_SIGNATURE, SpotDocumentKind, SpotEntryKind, SpotKey,
    SpotMetaEntry, SpotMetaSnapshot, SpotRedirectPayload, SpotWireError, VBSP_CHUNK_TYPE,
    VBSP_MAGIC, canonical_package_content_sha256, decode_document_parts, doc_sha256,
    encode_document_parts, encode_document_parts_with_nonces, extract_verified_package,
    inject_vbsp_chunk, pack_package_dir, render_default_cover,
};

fn synthetic_key(byte: u8) -> SpotKey {
    SpotKey::from_bytes([byte; 32])
}

fn write_sample_package(dir: &Path) {
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::write(
        dir.join("vibe.toml"),
        "[package]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"1.0.0\"\nkind = \"flow\"\n",
    )
    .unwrap();
    fs::write(dir.join("README.md"), "# Demo package\n".repeat(400)).unwrap();
    fs::write(dir.join("bin/hello.txt"), "hello-spot-wire\n".repeat(250)).unwrap();
}

fn rebuild_png_with_chunk(cover_png: &[u8], chunk_type: [u8; 4], data: &[u8]) -> Vec<u8> {
    let iend_pos = cover_png.len() - 12;
    let mut crc = crc32fast::Hasher::new();
    crc.update(&chunk_type);
    crc.update(data);
    let mut out = Vec::with_capacity(cover_png.len() + data.len() + 12);
    out.extend_from_slice(&cover_png[..iend_pos]);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
    out.extend_from_slice(&cover_png[iend_pos..]);
    out
}

fn foreign_extract_vbsp(png_bytes: &[u8]) -> Vec<u8> {
    assert_eq!(&png_bytes[..8], &PNG_SIGNATURE);
    let mut pos = 8usize;
    let mut found = None;
    while pos < png_bytes.len() {
        let len = u32::from_be_bytes(png_bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let ctype = &png_bytes[pos + 4..pos + 8];
        let data = &png_bytes[pos + 8..pos + 8 + len];
        let crc_stored =
            u32::from_be_bytes(png_bytes[pos + 8 + len..pos + 12 + len].try_into().unwrap());
        let mut h = crc32fast::Hasher::new();
        h.update(ctype);
        h.update(data);
        assert_eq!(h.finalize(), crc_stored);
        if ctype == b"vbSp" {
            assert!(found.is_none());
            found = Some(data.to_vec());
        }
        pos += 12 + len;
    }
    found.expect("foreign reader must find vbSp")
}

#[test]
fn spot_authenticated_parts() {
    let src = tempfile::tempdir().unwrap();
    write_sample_package(src.path());
    let (tar_gz, content_sha) = pack_package_dir(src.path()).unwrap();
    assert_eq!(
        canonical_package_content_sha256(src.path()).unwrap(),
        content_sha
    );

    let key = synthetic_key(0x42);
    assert_eq!(format!("{key}"), "[REDACTED]");
    assert_eq!(format!("{key:?}"), "SpotKey([REDACTED])");

    // Force 3 parts by choosing a small chunk budget.
    let chunk_size = (tar_gz.len() / 3).max(1);
    let opts = EncodeOptions {
        repo_id: "repo-synthetic-01".into(),
        pub_id: "pub-demo-100".into(),
        kind: SpotDocumentKind::Package,
        max_chunk_plaintext: chunk_size,
        cover: CoverSpec::Package {
            name: "demo".into(),
            version: "1.0.0".into(),
        },
    };
    let (parts, digest) = encode_document_parts(&opts, &key, &tar_gz).unwrap();
    assert!(parts.len() >= 3);

    // Out-of-order permutation + identical duplicate part succeeds.
    let mut permuted: Vec<&[u8]> = parts.iter().rev().map(Vec::as_slice).collect();
    permuted.push(parts[0].as_slice());
    let decoded = decode_document_parts(
        &permuted,
        &key,
        Some("repo-synthetic-01"),
        Some("pub-demo-100"),
        Some(SpotDocumentKind::Package),
    )
    .unwrap();
    assert_eq!(decoded.plaintext, tar_gz);
    assert_eq!(decoded.doc_sha256, digest);

    let staged = extract_verified_package(
        &decoded.plaintext,
        Some("org.example"),
        Some("demo"),
        Some("1.0.0"),
        Some(&content_sha),
    )
    .unwrap();
    assert_eq!(staged.content_sha256(), content_sha);
    assert!(staged.root().join("vibe.toml").is_file());
    assert!(staged.root().join("bin/hello.txt").is_file());

    // Wrong key fails closed.
    let wrong_key = synthetic_key(0x99);
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    assert!(matches!(
        decode_document_parts(&refs, &wrong_key, None, None, None),
        Err(SpotWireError::AuthenticationFailed)
    ));

    // Missing part fails closed.
    assert!(matches!(
        decode_document_parts(&refs[..refs.len() - 1], &key, None, None, None),
        Err(SpotWireError::Multipart(_))
    ));

    // Conflicting duplicate part fails closed.
    let (alt_parts, _) = encode_document_parts(&opts, &key, &tar_gz).unwrap();
    let mut conflicting = refs.clone();
    conflicting.push(alt_parts[0].as_slice());
    assert!(matches!(
        decode_document_parts(&conflicting, &key, None, None, None),
        Err(SpotWireError::Multipart(_))
    ));

    // Corrupted PNG chunk CRC fails closed.
    let mut bad_crc = parts[0].clone();
    let idx = bad_crc.len() - 15;
    bad_crc[idx] ^= 0xff;
    let mut bad_crc_refs = refs.clone();
    bad_crc_refs[0] = &bad_crc;
    assert!(matches!(
        decode_document_parts(&bad_crc_refs, &key, None, None, None),
        Err(SpotWireError::InvalidChunkCrc)
    ));

    // Trailing garbage after IEND fails closed.
    let mut trailing = parts[0].clone();
    trailing.extend_from_slice(b"junk");
    assert!(matches!(
        decode_document_parts(&[trailing.as_slice()], &key, None, None, None),
        Err(SpotWireError::InvalidPng(_))
    ));

    // Tampered AEAD tag with recomputed valid PNG CRC fails authentication.
    let cover = render_default_cover(&["demo", "1.0.0"]).unwrap();
    let mut tampered_vbsp = foreign_extract_vbsp(&parts[0]);
    let last = tampered_vbsp.len() - 1;
    tampered_vbsp[last] ^= 0x01;
    let tampered_png = rebuild_png_with_chunk(&cover, VBSP_CHUNK_TYPE, &tampered_vbsp);
    let mut tampered_refs = refs.clone();
    tampered_refs[0] = &tampered_png;
    assert!(matches!(
        decode_document_parts(&tampered_refs, &key, None, None, None),
        Err(SpotWireError::AuthenticationFailed)
    ));

    // Unsupported version / flags / suite / kind fail closed.
    let mut bad_ver = foreign_extract_vbsp(&parts[0]);
    bad_ver[4] = 2;
    let bad_ver_png = rebuild_png_with_chunk(&cover, VBSP_CHUNK_TYPE, &bad_ver);
    assert!(matches!(
        decode_document_parts(&[bad_ver_png.as_slice()], &key, None, None, None),
        Err(SpotWireError::UnsupportedVersion(2))
    ));
    let mut bad_flags = foreign_extract_vbsp(&parts[0]);
    bad_flags[7] = 0x01;
    let bad_flags_png = rebuild_png_with_chunk(&cover, VBSP_CHUNK_TYPE, &bad_flags);
    assert!(matches!(
        decode_document_parts(&[bad_flags_png.as_slice()], &key, None, None, None),
        Err(SpotWireError::UnsupportedFlags(1))
    ));

    // Mixed pub_id / foreign repo_id / META in package slot fail closed.
    let meta = SpotMetaSnapshot::empty("repo-synthetic-01");
    let (meta_parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "repo-synthetic-01".into(),
            pub_id: "pub-meta-000".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 65536,
            cover: CoverSpec::Meta,
        },
        &key,
        &meta.to_json_bytes().unwrap(),
    )
    .unwrap();
    assert!(matches!(
        decode_document_parts(
            &[meta_parts[0].as_slice()],
            &key,
            Some("repo-synthetic-01"),
            None,
            Some(SpotDocumentKind::Package),
        ),
        Err(SpotWireError::Multipart(_))
    ));
    let mut mixed = refs.clone();
    mixed[0] = &meta_parts[0];
    assert!(matches!(
        decode_document_parts(&mixed, &key, None, None, None),
        Err(SpotWireError::Multipart(_))
    ));

    // Malicious tar.gz archives (traversal, absolute path, symlink, wrong coordinate/hash) fail closed.
    type TarGzBuilder = tar::Builder<flate2::write::GzEncoder<Vec<u8>>>;
    let make_tar_gz = |add_fn: &dyn Fn(&mut TarGzBuilder)| {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut tar = tar::Builder::new(gz);
        add_fn(&mut tar);
        tar.into_inner().unwrap().finish().unwrap()
    };
    let traversal = make_tar_gz(&|tar| {
        let data = b"evil";
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        let raw = h.as_gnu_mut().unwrap();
        let name = b"../escape.txt";
        raw.name[..name.len()].copy_from_slice(name);
        h.set_cksum();
        tar.append(&h, data.as_slice()).unwrap();
    });
    assert!(matches!(
        extract_verified_package(&traversal, None, None, None, None),
        Err(SpotWireError::UnsafeArchive(_))
    ));
    let symlink_tar = make_tar_gz(&|tar| {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_mode(0o777);
        tar.append_link(&mut h, "link", "/etc/passwd").unwrap();
    });
    assert!(matches!(
        extract_verified_package(&symlink_tar, None, None, None, None),
        Err(SpotWireError::UnsafeArchive(_))
    ));
    assert!(matches!(
        extract_verified_package(
            &tar_gz,
            Some("org.other"),
            Some("demo"),
            Some("1.0.0"),
            None
        ),
        Err(SpotWireError::CoordinateMismatch)
    ));
    assert!(matches!(
        extract_verified_package(
            &tar_gz,
            Some("org.example"),
            Some("demo"),
            Some("1.0.0"),
            Some(&"0".repeat(64)),
        ),
        Err(SpotWireError::DigestMismatch(_))
    ));

    // META & Redirect JSON forward-compatibility (unknown optional field allowed; required_features refused).
    let meta_ext = serde_json::json!({
        "schema": 1,
        "protocol": "vibe-spot-meta/1",
        "repo_id": "repo-synthetic-01",
        "generation": 1,
        "predecessor_doc_sha256": "a".repeat(64),
        "future_optional_note": "ignored",
        "entries": [SpotMetaEntry {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
            pub_id: "pub-demo-100".into(),
            kind: SpotEntryKind::Package,
            content_sha256: content_sha.clone(),
            doc_sha256: digest.clone(),
            part_count: parts.len() as u16,
            part_locators: vec!["pub:pub-demo-100".into()],
            description: Some("Demo".into()),
        }]
    });
    assert!(
        SpotMetaSnapshot::from_json_bytes(
            &serde_json::to_vec(&meta_ext).unwrap(),
            Some("repo-synthetic-01")
        )
        .is_ok()
    );
    let mut bad_req = meta_ext.clone();
    bad_req["required_features"] = serde_json::json!(["quantum-v9"]);
    assert!(
        SpotMetaSnapshot::from_json_bytes(&serde_json::to_vec(&bad_req).unwrap(), None).is_err()
    );
    let redir = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: "vibe-spot-redirect/1".into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: "pub:target-002".into(),
        expected_doc_sha256: digest.clone(),
        expected_content_sha256: content_sha.clone(),
        target_pub_id: Some("target-002".into()),
        required_features: Vec::new(),
    };
    let parsed_redir =
        SpotRedirectPayload::from_json_bytes(&redir.to_json_bytes().unwrap()).unwrap();
    assert_eq!(parsed_redir, redir);
}

#[test]
fn spot_authenticated_parts_independent_foreign_reader() {
    // 1. Production encodes -> independent foreign reader decodes without calling production decoder.
    let key_bytes = [0x5Au8; 32];
    let key = SpotKey::from_bytes(key_bytes);
    let plaintext = b"synthetic-spot-interop-vector-payload-bytes";
    let nonces = [[0x11u8; 12], [0x22u8; 12]];
    let opts = EncodeOptions {
        repo_id: "interop-repo".into(),
        pub_id: "interop-pub-1".into(),
        kind: SpotDocumentKind::Meta,
        max_chunk_plaintext: 22,
        cover: CoverSpec::Meta,
    };
    let (parts, prod_digest) =
        encode_document_parts_with_nonces(&opts, &key, plaintext, &nonces).unwrap();
    assert_eq!(parts.len(), 2);

    let mut foreign_chunks = Vec::new();
    let mut foreign_plain = Vec::new();
    for (idx, png) in parts.iter().enumerate() {
        let vbsp = foreign_extract_vbsp(png);
        assert_eq!(&vbsp[0..4], &VBSP_MAGIC);
        assert_eq!(vbsp[4], 1);
        assert_eq!(vbsp[5], 1);
        assert_eq!(vbsp[6], 1);
        assert_eq!(vbsp[7], 0);
        assert_eq!(u16::from_be_bytes([vbsp[8], vbsp[9]]), idx as u16);
        assert_eq!(u16::from_be_bytes([vbsp[10], vbsp[11]]), 2);
        let rlen = u16::from_be_bytes([vbsp[12], vbsp[13]]) as usize;
        let plen = u16::from_be_bytes([vbsp[14], vbsp[15]]) as usize;
        let header_end = 16 + rlen + plen;
        let nonce: [u8; 12] = vbsp[header_end..header_end + 12].try_into().unwrap();
        let mut ct = vbsp[header_end + 12..].to_vec();
        let aead = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key_bytes).unwrap());
        let plain = aead
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(&vbsp[..header_end]),
                &mut ct,
            )
            .unwrap();
        foreign_plain.extend_from_slice(plain);
        foreign_chunks.push(vbsp);
    }
    assert_eq!(foreign_plain, plaintext);
    let chunk_refs: Vec<&[u8]> = foreign_chunks.iter().map(Vec::as_slice).collect();
    assert_eq!(doc_sha256(&chunk_refs), prod_digest);

    // 2. Independent foreign encoder builds a PNG -> production decoder authenticates it.
    let foreign_msg = b"from-independent-encoder";
    let mut header = Vec::new();
    header.extend_from_slice(b"VBSP");
    header.extend_from_slice(&[1, 1, 3, 0]);
    header.extend_from_slice(&0u16.to_be_bytes());
    header.extend_from_slice(&1u16.to_be_bytes());
    header.extend_from_slice(&(12u16).to_be_bytes());
    header.extend_from_slice(&(13u16).to_be_bytes());
    header.extend_from_slice(b"interop-repo");
    header.extend_from_slice(b"interop-pub-2");
    let nonce = [0x33u8; 12];
    let mut sealed = foreign_msg.to_vec();
    let aead = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key_bytes).unwrap());
    aead.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(header.as_slice()),
        &mut sealed,
    )
    .unwrap();
    let mut raw_chunk = header;
    raw_chunk.extend_from_slice(&nonce);
    raw_chunk.extend_from_slice(&sealed);
    let cover = render_default_cover(&["META"]).unwrap();
    let foreign_png = inject_vbsp_chunk(&cover, &raw_chunk).unwrap();
    let decoded = decode_document_parts(
        &[foreign_png.as_slice()],
        &key,
        Some("interop-repo"),
        Some("interop-pub-2"),
        Some(SpotDocumentKind::Redirect),
    )
    .unwrap();
    assert_eq!(decoded.plaintext, foreign_msg);
}
