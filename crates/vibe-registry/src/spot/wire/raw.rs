//! Explicitly unencrypted archive and index carrier (PROP-087#WIRE-INDEX).
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Write},
    path::Path,
};
pub const META_NAME: &str = "vibe-spot-meta.json";
pub const META_LIMIT: usize = 8 * 1024 * 1024;
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn pack_package_dir_zip(root: &Path) -> Result<(Vec<u8>, String), SpotWireError> {
    let entries = super::archive::collect_package_files(root)?;
    let manifest = entries
        .get("vibe.toml")
        .ok_or(SpotWireError::InvalidPayload("missing vibe.toml"))?;
    let manifest = vibe_core::manifest::Manifest::parse_str(
        std::str::from_utf8(&manifest.0)
            .map_err(|_| SpotWireError::InvalidPayload("invalid manifest"))?,
    )
    .map_err(|_| SpotWireError::InvalidPayload("invalid manifest"))?;
    manifest
        .require_package()
        .map_err(|_| SpotWireError::InvalidPayload("not a package"))?;
    let sha = super::archive::hash_entries(&entries);
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, (data, exec)) in entries {
        let opts = zip::write::SimpleFileOptions::default()
            .last_modified_time(zip::DateTime::default())
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(if exec { 0o755 } else { 0o644 });
        z.start_file(name, opts)
            .map_err(|_| SpotWireError::InvalidPayload("cannot create ZIP member"))?;
        z.write_all(&data)
            .map_err(|_| SpotWireError::InvalidPayload("cannot write ZIP member"))?;
    }
    Ok((
        z.finish()
            .map_err(|_| SpotWireError::InvalidPayload("cannot finish ZIP"))?
            .into_inner(),
        sha,
    ))
}
pub fn extract_and_verify_raw_archive(
    b: &[u8],
    doc: &str,
    content: &str,
    group: &str,
    name: &str,
    version: &str,
) -> Result<VerifiedPackageStage, SpotWireError> {
    if digest(b) != doc {
        return Err(SpotWireError::DigestMismatch("archive document"));
    }
    if b.starts_with(b"\x1f\x8b") {
        return extract_verified_package(b, Some(group), Some(name), Some(version), Some(content));
    }
    if !b.starts_with(b"PK\x03\x04") {
        return Err(SpotWireError::InvalidPayload(
            "expected ZIP or gzip archive",
        ));
    }
    let stage = extract_verified_zip_package(b)?;
    if stage.content_sha256() != content {
        return Err(SpotWireError::DigestMismatch("archive content"));
    }
    if (stage.group(), stage.name(), stage.version()) != (group, name, version) {
        return Err(SpotWireError::CoordinateMismatch);
    }
    Ok(stage)
}
pub fn encode_raw_meta(s: &SpotMetaSnapshot) -> Result<(Vec<u8>, String), SpotWireError> {
    s.validate(None)?;
    let b = serde_json::to_vec_pretty(s)
        .map_err(|_| SpotWireError::InvalidPayload("invalid raw META"))?;
    if b.len() > META_LIMIT {
        return Err(SpotWireError::LimitExceeded("raw META"));
    }
    let sha = digest(&b);
    Ok((b, sha))
}
pub fn decode_raw_meta(
    b: &[u8],
    repo: Option<&str>,
) -> Result<(SpotMetaSnapshot, String), SpotWireError> {
    if b.len() > META_LIMIT {
        return Err(SpotWireError::LimitExceeded("raw META"));
    }
    Ok((SpotMetaSnapshot::from_json_bytes(b, repo)?, digest(b)))
}
pub(crate) fn meta_caption(repo: &str, pub_id: &str, generation: u64) -> String {
    format!("spot:meta gen={generation} repo={repo} pub={pub_id}")
}
