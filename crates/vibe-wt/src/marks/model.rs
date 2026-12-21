#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MarkId(pub String);

impl MarkId {
    /// Generate once at creation; keep this ID across edits and moves.
    pub fn generate() -> crate::WtResult<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|e| crate::WtError::io("mark ID", std::io::Error::other(e.to_string())))?;
        Ok(Self(format!("{:032x}", u128::from_be_bytes(bytes))))
    }
}

impl fmt::Display for MarkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum DocKey {
    Git { place_id: String, rel_path: String },
    Standalone { canonical_path: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoredMarkKind {
    Bookmark,
    ReviewNote,
    Problem,
    Custom(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorBias {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnchorFingerprint {
    pub line_hint: usize,
    pub col_hint: usize,
    pub line_hash: u64,
    pub before_hash: u64,
    pub after_hash: u64,
    pub struct_path: String,
    #[serde(with = "hex_digest")]
    pub file_sha256: [u8; 32],
    pub git_blob: Option<String>,
    pub snippet: Option<String>,
    pub bias: AnchorBias,
    pub end_bias: Option<AnchorBias>,
    pub range_len: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredMarkRecord {
    pub id: MarkId,
    pub doc: DocKey,
    pub kind: StoredMarkKind,
    pub fingerprint: AnchorFingerprint,
    pub note: Option<String>,
    pub updated_epoch_ms: u64,
}

mod hex_digest {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::fmt::Write;

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        let mut hex = String::with_capacity(64);
        for byte in bytes {
            write!(hex, "{byte:02x}").expect("writing to String");
        }
        s.serialize_str(&hex)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let hex = String::deserialize(d)?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(D::Error::custom("expected 64 hexadecimal digits"));
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(D::Error::custom)?;
        }
        Ok(bytes)
    }
}
