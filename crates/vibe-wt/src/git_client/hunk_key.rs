#![deny(unsafe_code)]
//! Content anchors are for matching, never for reconstructing file bytes.
use super::invalid;
use crate::WtResult;
use serde::{Deserialize, Serialize, de::Error};
use sha2::{Digest, Sha256};
use std::ops::Range;

mod hex {
    use super::*;
    pub fn serialize<S: serde::Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        use std::fmt::Write;
        let mut text = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            write!(text, "{b:02x}").unwrap();
        }
        s.serialize_str(&text)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        if s.len() % 2 != 0
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return Err(D::Error::custom("expected lowercase hex"));
        }
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(D::Error::custom))
            .collect()
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize)]
pub struct Fingerprint(#[serde(serialize_with = "hex::serialize")] pub [u8; 32]);
impl<'de> Deserialize<'de> for Fingerprint {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        hex::deserialize(d)?
            .try_into()
            .map(Self)
            .map_err(|_| D::Error::custom("expected 32-byte fingerprint"))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ObjectFormat {
    Sha1,
    Sha256,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Base {
    Absent,
    Blob {
        algorithm: ObjectFormat,
        #[serde(with = "hex")]
        oid: Vec<u8>,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HunkKey {
    #[serde(with = "hex")]
    pub path: Vec<u8>,
    pub base: Base,
    pub old_start0: u64,
    pub old_len: u64,
    pub removed: Fingerprint,
    pub added: Fingerprint,
    pub before: Fingerprint,
    pub after: Fingerprint,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Layer {
    HeadIndex,
    HeadWork,
    IndexWork,
}
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionKey {
    pub anchor: HunkKey,
    pub layer: Layer,
    pub source_digest: Fingerprint,
    pub lines: Vec<(u64, Fingerprint)>,
}
impl SelectionKey {
    /// Lines are (edit-stream offset, is_addition, original bytes including terminator).
    pub fn from_lines<'a>(
        anchor: HunkKey,
        layer: Layer,
        mode: u32,
        source: &[u8],
        lines: impl IntoIterator<Item = (u64, bool, &'a [u8])>,
    ) -> WtResult<Self> {
        anchor.validate()?;
        let mut signed = Vec::new();
        for (offset, added, line) in lines {
            if signed
                .last()
                .is_some_and(|(previous, _)| *previous >= offset)
            {
                return Err(invalid("selection offsets must be strictly increasing"));
            }
            signed.push((offset, Fingerprint::signed_line(added, line)));
        }
        Ok(Self {
            anchor,
            layer,
            source_digest: Fingerprint::source(mode, source),
            lines: signed,
        })
    }
}
fn digest(role: &str, edge: bool, lines: &[&[u8]], normalize: bool) -> Fingerprint {
    let mut sha = Sha256::new();
    sha.update(b"vwt-hunk-v1\0");
    sha.update(role);
    sha.update([0, edge as u8]);
    sha.update((lines.len() as u64).to_be_bytes());
    for &line in lines {
        let crlf = normalize && line.ends_with(b"\r\n");
        sha.update(((line.len() - usize::from(crlf)) as u64).to_be_bytes());
        if crlf {
            sha.update(&line[..line.len() - 2]);
            sha.update(b"\n");
        } else {
            sha.update(line);
        }
    }
    Fingerprint(sha.finalize().into())
}
impl Fingerprint {
    /// Exact precondition including Git mode and file type.
    pub fn source(mode: u32, bytes: &[u8]) -> Self {
        digest("source", false, &[&mode.to_be_bytes(), bytes], false)
    }
    pub fn signed_line(added: bool, line: &[u8]) -> Self {
        digest(if added { "+" } else { "-" }, false, &[line], false)
    }
}
fn span(token: &str, sign: char) -> WtResult<Range<usize>> {
    let token = token
        .strip_prefix(sign)
        .ok_or_else(|| invalid("missing U0 sign"))?;
    let (start, len) = token.split_once(',').unwrap_or((token, "1"));
    let len = len.parse::<usize>().map_err(invalid)?;
    let start = start
        .parse::<usize>()
        .map_err(invalid)?
        .checked_sub(usize::from(len != 0))
        .ok_or_else(|| invalid("bad U0 start"))?;
    Ok(start
        ..start
            .checked_add(len)
            .ok_or_else(|| invalid("U0 overflow"))?)
}
impl HunkKey {
    pub fn validate(&self) -> WtResult<()> {
        if self.path.contains(&0)
            || self
                .path
                .split(|&b| b == b'/')
                .any(|p| p.is_empty() || p == b"." || p == b".." || p.eq_ignore_ascii_case(b".git"))
            || self.old_start0.checked_add(self.old_len).is_none()
        {
            return Err(invalid("invalid hunk path or range"));
        }
        match &self.base {
            Base::Blob { algorithm, oid }
                if oid.len()
                    != match algorithm {
                        ObjectFormat::Sha1 => 20,
                        ObjectFormat::Sha256 => 32,
                    } =>
            {
                Err(invalid("invalid blob oid"))
            }
            Base::Absent if self.old_start0 != 0 || self.old_len != 0 => {
                Err(invalid("absent base has no lines"))
            }
            _ => Ok(()),
        }
    }
    /// Parse one file's zero-context headers; slice original bytes (not patch text).
    pub fn from_u0(
        path: &[u8],
        base: Base,
        diff: &[u8],
        old: &[u8],
        new: &[u8],
    ) -> WtResult<Vec<Self>> {
        if base == Base::Absent && !old.is_empty() {
            return Err(invalid("unexpected absent base bytes"));
        }
        let old: Vec<_> = old.split_inclusive(|&b| b == b'\n').collect();
        let new: Vec<_> = new.split_inclusive(|&b| b == b'\n').collect();
        let mut edits = Vec::new();
        let mut unchanged = Vec::new();
        let (mut i, mut j) = (0, 0);
        for line in diff
            .split(|&b| b == b'\n')
            .filter_map(|line| line.strip_prefix(b"@@ "))
        {
            let mut fields = line.split(|&b| b == b' ');
            let a = span(
                std::str::from_utf8(fields.next().unwrap_or_default()).map_err(invalid)?,
                '-',
            )?;
            let b = span(
                std::str::from_utf8(fields.next().unwrap_or_default()).map_err(invalid)?,
                '+',
            )?;
            if fields.next() != Some(b"@@".as_slice())
                || a.end > old.len()
                || b.end > new.len()
                || a.start < i
                || b.start < j
                || old[i..a.start] != new[j..b.start]
                || (a.is_empty() && b.is_empty())
            {
                return Err(invalid("inconsistent U0 ranges"));
            }
            unchanged.extend_from_slice(&old[i..a.start]);
            i = a.end;
            j = b.end;
            edits.push((a, b, unchanged.len()));
        }
        if old[i..] != new[j..] {
            return Err(invalid("incomplete U0 diff"));
        }
        unchanged.extend_from_slice(&old[i..]);
        edits
            .into_iter()
            .map(|(a, b, k)| {
                let key = Self {
                    path: path.to_vec(),
                    base: base.clone(),
                    old_start0: a.start as u64,
                    old_len: a.len() as u64,
                    removed: digest("removed", false, &old[a], true),
                    added: digest("added", false, &new[b], true),
                    before: digest("before", k <= 3, &unchanged[k.saturating_sub(3)..k], true),
                    after: digest(
                        "after",
                        unchanged.len() - k <= 3,
                        &unchanged[k..(k + 3).min(unchanged.len())],
                        true,
                    ),
                };
                key.validate()?;
                Ok(key)
            })
            .collect()
    }
}
