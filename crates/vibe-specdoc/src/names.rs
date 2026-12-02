//! Dialect names as ordinary anchors: the title codec, version 1 (PROP-079).
//!
//! A dialect names a unit by text, such as the heading `Idle timeout`, while
//! an anchor holds only ASCII letters, digits, `_` and `-` and starts with a
//! letter. The codec turns any such key into an anchor and back, reversibly.
//! It is a pure function of its input: no file, no environment, no clock.
//! Version 1 is frozen, because the ids it gives are parts of addresses that
//! other projects cite (`#TITLE-CODEC-V1-IS-FROZEN`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-OWNER");

use specmark::spec;
use std::fmt;

/// Why a key cannot be encoded or an id cannot be decoded. The variants carry
/// no fields; `encode_title` returns only the first three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ERROR-TYPE")]
pub enum NameError {
    /// The key or the id is empty.
    Empty,
    /// The key starts or ends with a whitespace character.
    SurroundingWhitespace,
    /// The key contains a control character.
    ControlCharacter,
    /// The id does not start with an ASCII letter.
    BadFirstCharacter,
    /// An `x` or `-` escape is not followed by two lowercase hexadecimal digits.
    BadEscape,
    /// The escaped bytes are not valid UTF-8.
    InvalidUtf8,
    /// The id is not the one `encode_title` gives for its decoded key.
    NotCanonical,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NameError::Empty => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-INPUT: \
                 the key or the id is empty; fix surface: a non-empty dialect key"
            }
            NameError::SurroundingWhitespace => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ENCODE-REFUSALS: \
                 the key starts or ends with whitespace; fix surface: the key as its edition trims it"
            }
            NameError::ControlCharacter => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ENCODE-REFUSALS: \
                 the key contains a control character; fix surface: the dialect key text"
            }
            NameError::BadFirstCharacter => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-DECODE: \
                 the id does not start with an ASCII letter; fix surface: an id written by \
                 encode_title"
            }
            NameError::BadEscape => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-HEX-DIGITS: \
                 an `x` or `-` escape is not followed by two lowercase hexadecimal digits; fix \
                 surface: an id written by encode_title, a composite id split at `-s-` first"
            }
            NameError::InvalidUtf8 => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-DECODE: \
                 the escaped bytes are not valid UTF-8; fix surface: an id written by encode_title"
            }
            NameError::NotCanonical => {
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-REFUSALS: \
                 the id is not the one encode_title gives for its decoded key; fix surface: an id \
                 written by encode_title"
            }
        })
    }
}

impl std::error::Error for NameError {}

/// The lowercase hexadecimal digits the codec writes, indexed by value.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Append `prefix` and the two lowercase hexadecimal digits of `byte`.
fn push_escape(out: &mut String, prefix: char, byte: u8) {
    out.push(prefix);
    out.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
    out.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
}

/// Encode a dialect key as an anchor id (PROP-079 §3).
///
/// The first character is written as is when it is an ASCII letter other
/// than lowercase `x`; otherwise its first UTF-8 byte becomes `x` plus two
/// lowercase hexadecimal digits and each further byte `-` plus two digits.
/// Every later ASCII letter or digit is written as is, a space becomes `_`,
/// and any other character is written byte by byte as `-` plus two digits.
/// The key is checked first, in this order: empty, whitespace at either end,
/// a control character anywhere.
///
/// ```
/// use vibe_specdoc::names::{NameError, encode_title};
///
/// assert_eq!(encode_title("Idle timeout"), Ok("Idle_timeout".to_string()));
/// assert_eq!(encode_title("2FA enrollment"), Ok("x32FA_enrollment".to_string()));
/// assert_eq!(encode_title(" padded"), Err(NameError::SurroundingWhitespace));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-INPUT")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ENCODE-REFUSALS")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-FIRST-CHARACTER")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-LATER-CHARACTERS")]
pub fn encode_title(key: &str) -> Result<String, NameError> {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return Err(NameError::Empty);
    };
    let last = key.chars().next_back().unwrap_or(first);
    if first.is_whitespace() || last.is_whitespace() {
        return Err(NameError::SurroundingWhitespace);
    }
    if key.chars().any(char::is_control) {
        return Err(NameError::ControlCharacter);
    }
    let mut out = String::with_capacity(key.len() * 3);
    let mut utf8 = [0u8; 4];
    if first.is_ascii_alphabetic() && first != 'x' {
        out.push(first);
    } else {
        for (index, byte) in first.encode_utf8(&mut utf8).bytes().enumerate() {
            push_escape(&mut out, if index == 0 { 'x' } else { '-' }, byte);
        }
    }
    for later in chars {
        if later.is_ascii_alphanumeric() {
            out.push(later);
        } else if later == ' ' {
            out.push('_');
        } else {
            for byte in later.encode_utf8(&mut utf8).bytes() {
                push_escape(&mut out, '-', byte);
            }
        }
    }
    Ok(out)
}

/// The value of one lowercase hexadecimal digit, or `None`.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// The byte written by the two lowercase hexadecimal digits at `at` in `id`,
/// or `BadEscape` when either digit is missing or not lowercase hexadecimal.
fn escaped_byte(id: &[u8], at: usize) -> Result<u8, NameError> {
    let high = id.get(at).copied().and_then(hex_value);
    let low = id.get(at + 1).copied().and_then(hex_value);
    match (high, low) {
        (Some(high), Some(low)) => Ok((high << 4) | low),
        _ => Err(NameError::BadEscape),
    }
}

/// Decode an anchor id back into the dialect key `encode_title` made it from
/// (PROP-079 §3). An id that `encode_title` cannot produce is refused: an
/// empty id (`Empty`); a first character that is not an ASCII letter
/// (`BadFirstCharacter`); an `x` or `-` without two lowercase hexadecimal
/// digits after it (`BadEscape`); any other character after the first
/// (`NotCanonical`); bytes that are not UTF-8 (`InvalidUtf8`); and an id that
/// decodes but is not the one `encode_title` gives for that key
/// (`NotCanonical`). A composite child id is split at `-s-` before its parts
/// are decoded.
///
/// ```
/// use vibe_specdoc::names::{NameError, decode_title};
///
/// assert_eq!(
///     decode_title("Rate_limit_-28per_user-29"),
///     Ok("Rate limit (per user)".to_string())
/// );
/// assert_eq!(decode_title("Idle-timeout"), Err(NameError::BadEscape));
/// assert_eq!(decode_title("x41bc"), Err(NameError::NotCanonical));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-DECODE")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-REFUSALS")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-HEX-DIGITS")]
pub fn decode_title(id: &str) -> Result<String, NameError> {
    let bytes = id.as_bytes();
    let Some(&first) = bytes.first() else {
        return Err(NameError::Empty);
    };
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = if first == b'x' {
        decoded.push(escaped_byte(bytes, 1)?);
        3
    } else if first.is_ascii_alphabetic() {
        decoded.push(first);
        1
    } else {
        return Err(NameError::BadFirstCharacter);
    };
    while let Some(&byte) = bytes.get(at) {
        if byte.is_ascii_alphanumeric() {
            decoded.push(byte);
            at += 1;
        } else if byte == b'_' {
            decoded.push(b' ');
            at += 1;
        } else if byte == b'-' {
            decoded.push(escaped_byte(bytes, at + 1)?);
            at += 3;
        } else {
            return Err(NameError::NotCanonical);
        }
    }
    let key = String::from_utf8(decoded).map_err(|_| NameError::InvalidUtf8)?;
    match encode_title(&key) {
        Ok(again) if again == id => Ok(key),
        _ => Err(NameError::NotCanonical),
    }
}

/// The three characters that join a parent id and the encoded key of a child
/// unit named under the `title` policy. They cannot occur inside an encoded
/// title, because there every `-` is followed by two hexadecimal digits and
/// `s` is not one.
pub const CHILD_JOINER: &str = "-s-";

/// The id of a child unit named under the `title` policy (PROP-079 §5): the
/// full id of its parent, then [`CHILD_JOINER`], then `encode_title` of the
/// child's key. The parent id is used as given and may itself be composite.
/// A refused child key returns the error of `encode_title`.
///
/// ```
/// use vibe_specdoc::names::child_id;
///
/// assert_eq!(
///     child_id("Idle_timeout", "Active session is kept"),
///     Ok("Idle_timeout-s-Active_session_is_kept".to_string())
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-ID-JOINER-IS-UNAMBIGUOUS")]
pub fn child_id(parent_id: &str, child_key: &str) -> Result<String, NameError> {
    Ok(format!(
        "{parent_id}{CHILD_JOINER}{}",
        encode_title(child_key)?
    ))
}
