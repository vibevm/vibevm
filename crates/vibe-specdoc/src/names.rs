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
