# POLY-NAMES-CODEC-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_specdoc::names::encode_title` turns each of the sixteen keys of PROP-079 into its listed id (for example `Idle timeout` into `Idle_timeout`, `2FA enrollment` into `x32FA_enrollment`) and refuses an empty key with `NameError::Empty`, a key with whitespace at either end with `NameError::SurroundingWhitespace` and a key holding a control character with `NameError::ControlCharacter`, in that order.

**Write.** `crates/vibe-specdoc/src/names.rs` (new), `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/tests/names_codec.rs` (new), `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --test names_codec encode_`

**Depends on.** none

**Read first.**
- `crates/vibe-specdoc/src/lib.rs`: the module list (`pub mod commonmark;` … `pub mod load;` `pub mod xml_data;`) and the crate's own `Error` with a hand-written `fmt::Display`.
- `crates/vibe-specdoc/src/xml_comment.rs`: `XmlCommentCodecError`, the house pattern of a codec error enum in this crate (hand-written `impl fmt::Display`, `impl std::error::Error`), and `#[spec(implements = …)]` on public functions.
- `crates/vibe-specdoc/Cargo.toml`: the dependencies are `specmark`, `quick-xml`, `progress-core`, `pulldown-cmark`; there is no `thiserror`, and this entry adds no dependency.
- `crates/vibe-specdoc/tests/inline_anchor_opacity.rs`: the integration-test style of the crate (`specmark::scope!` first, a `#[specmark::…]` edge on each test).
- `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`: the sections `<codec>` and `<vectors>` (the facts this entry turns to `impl/done`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-INPUT`, `spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ENCODE-REFUSALS`, `spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-FIRST-CHARACTER`, `spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-LATER-CHARACTERS`, `spec://org.vibevm.core/vibevm/common/PROP-079#NON-ASCII-TITLES-ARE-ESCAPED`, and the encode half of `spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ERROR-TYPE`. Status: TITLE-CODEC-INPUT, TITLE-CODEC-ENCODE-REFUSALS, TITLE-CODEC-FIRST-CHARACTER, TITLE-CODEC-LATER-CHARACTERS and NON-ASCII-TITLES-ARE-ESCAPED become impl/done in this entry (step 5). TITLE-CODEC-ERROR-TYPE, the vectors and the decode facts become impl/done in POLY-NAMES-CODEC-2.

**Decisions already made.**
- The check before and after the work: Today `vibe-specdoc` has no test target `names_codec`, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- The rule, restated from PROP-079 so nothing else needs to be read. The input is the key's text; the codec works on its UTF-8 bytes and applies no Unicode normalisation, no case folding and no trimming. `encode_title` checks in this order and returns the first error that applies: an empty key gives `Empty`; a key whose first or last character satisfies `char::is_whitespace` gives `SurroundingWhitespace`; a key holding any character that satisfies `char::is_control` gives `ControlCharacter` (so a key that starts with a tab gives `SurroundingWhitespace`, because that check comes first). Then the first character: an ASCII letter other than lowercase `x` is written unchanged; otherwise its first UTF-8 byte is written as `x` plus two lowercase hexadecimal digits and each further byte as `-` plus two lowercase hexadecimal digits (`x` gives `x78`, `2` gives `x32`, `é` gives `xc3-a9`; uppercase `X` is an ordinary letter). Every later character: an ASCII letter or digit is written unchanged (lowercase `x` included); a space U+0020 is written as `_`; any other character is written byte by byte, each byte as `-` plus two lowercase hexadecimal digits (`-` gives `-2d`, `_` gives `-5f`, `:` gives `-3a`, `#` gives `-23`).
- The module is `vibe_specdoc::names` in the new file `crates/vibe-specdoc/src/names.rs`, declared `pub mod names;` in `lib.rs`; nothing is re-exported at the crate root. Signature: `pub fn encode_title(key: &str) -> Result<String, NameError>`. It is a pure function: no file, no environment variable, no clock.
- `NameError` is `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum NameError` with exactly seven field-less variants, in this order: `Empty`, `SurroundingWhitespace`, `ControlCharacter`, `BadFirstCharacter`, `BadEscape`, `InvalidUtf8`, `NotCanonical`. All seven are declared now; `decode_title` (POLY-NAMES-CODEC-2) returns the last four. It implements `fmt::Display` and `std::error::Error` by hand, like `XmlCommentCodecError`. Each message has the house form `violates REQ <address>: <why>; fix surface: <where>` with the exact texts of step 1. `vibe-specdoc` is exempt from conform's message rule; the form is used anyway because the gated crate `vibe-dialect` will put these messages into its diagnostics.
- The test fixtures are literal Rust arrays in `crates/vibe-specdoc/tests/names_codec.rs`: `VECTORS` (the sixteen pairs of PROP-079, key first) and the eight refused keys of step 4. The keys `naïve café`, `é` and `Тайм-аут сессии` are written with `\u{…}` escapes, so that no editor can decompose `ï`, `é` or `й`; the comment beside each shows the readable text.
- Gates the focused check does not run. `vibe-specdoc` is listed in `[[rust.exempt]]` of `conform.toml` ("PROP-045 S1, provisional"), so conform's gated rules (no `unwrap` in domain code, doctest on every seam, REQ edges and REQ messages on error enums) do not apply to it. Still applying: conform's file budget (`max_file_lines = 600` for every file under `src/`; `names.rs` is new and ends near 140 lines here, about 245 after the three entries; `lib.rs` has 189 lines and grows by 1); the specmap orphan ratchet, because `vibe-specdoc` is not in `exempt` of `specmap.toml` (every public item needs an own `#[spec]` edge or the file's `scope!`; `names.rs` has both); clippy with `-D warnings` on all targets; `cargo fmt --all --check`; and the doctest written on `encode_title`, which `cargo test --workspace` runs. Production code in `names.rs` uses no `unwrap` or `expect` all the same. `specmap.json` is regenerated by the lead on the main tree, never by the executor.

**Tests and steps.**
1. Create `crates/vibe-specdoc/src/names.rs` with exactly this text:
````rust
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
````
2. In `crates/vibe-specdoc/src/lib.rs` insert the line `pub mod names;` between `pub mod load;` and `pub mod xml_data;`.
3. Create `crates/vibe-specdoc/tests/names_codec.rs` with exactly this text (POLY-NAMES-CODEC-2 appends its decode tests to the same file and reuses `VECTORS`):
```rust
//! The title codec of PROP-079 against its own test vectors and refusals.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-VECTORS");

use vibe_specdoc::names::{NameError, encode_title};

/// The sixteen pairs of PROP-079 `#TITLE-CODEC-VECTORS`, key first, then id.
const VECTORS: [(&str, &str); 16] = [
    ("Idle timeout", "Idle_timeout"),
    ("Two-factor auth", "Two-2dfactor_auth"),
    ("API: rate limits", "API-3a_rate_limits"),
    ("2FA enrollment", "x32FA_enrollment"),
    ("xml export", "x78ml_export"),
    ("XML export", "XML_export"),
    ("C#", "C-23"),
    ("a_b", "a-5fb"),
    ("A  B", "A__B"),
    ("x", "x78"),
    ("Rate limit (per user)", "Rate_limit_-28per_user-29"),
    ("FR-001", "FR-2d001"),
    // naïve café
    ("na\u{ef}ve caf\u{e9}", "na-c3-afve_caf-c3-a9"),
    ("100% uptime", "x3100-25_uptime"),
    // é
    ("\u{e9}", "xc3-a9"),
    // Тайм-аут сессии
    (
        "\u{422}\u{430}\u{439}\u{43c}-\u{430}\u{443}\u{442} \u{441}\u{435}\u{441}\u{441}\u{438}\u{438}",
        "xd0-a2-d0-b0-d0-b9-d0-bc-2d-d0-b0-d1-83-d1-82_-d1-81-d0-b5-d1-81-d1-81-d0-b8-d0-b8",
    ),
];

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-FIRST-CHARACTER")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-LATER-CHARACTERS")]
fn encode_title_gives_the_sixteen_vector_ids() {
    for (key, id) in VECTORS {
        assert_eq!(encode_title(key), Ok(id.to_string()), "key {key:?}");
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ENCODE-REFUSALS")]
fn encode_title_refuses_bad_keys_in_the_stated_order() {
    let refused: [(&str, NameError); 8] = [
        ("", NameError::Empty),
        (" Idle", NameError::SurroundingWhitespace),
        ("Idle ", NameError::SurroundingWhitespace),
        ("\tab", NameError::SurroundingWhitespace),
        ("ab\n", NameError::SurroundingWhitespace),
        ("\u{a0}a", NameError::SurroundingWhitespace),
        ("a\tb", NameError::ControlCharacter),
        ("a\u{7f}b", NameError::ControlCharacter),
    ];
    for (key, error) in refused {
        assert_eq!(encode_title(key), Err(error), "key {key:?}");
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-OUTPUT-PROPERTIES")]
fn encode_title_ids_keep_the_anchor_properties() {
    for (key, _) in VECTORS {
        let id = encode_title(key).unwrap();
        let bytes = id.as_bytes();
        assert!(bytes[0].is_ascii_alphabetic(), "{id}");
        assert!(
            bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-'),
            "{id}"
        );
        assert!(!id.contains("--"), "{id}");
        assert!(!id.contains('.'), "{id}");
        assert!(!id.contains("-s"), "{id}");
        for (at, byte) in bytes.iter().enumerate() {
            if *byte == b'-' {
                let digits = bytes.get(at + 1..at + 3).unwrap_or_default();
                assert!(
                    digits.len() == 2
                        && digits
                            .iter()
                            .all(|digit| matches!(*digit, b'0'..=b'9' | b'a'..=b'f')),
                    "{id}"
                );
            }
        }
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-ERROR-TYPE")]
fn encode_errors_cite_the_codec_facts() {
    let all = [
        NameError::Empty,
        NameError::SurroundingWhitespace,
        NameError::ControlCharacter,
        NameError::BadFirstCharacter,
        NameError::BadEscape,
        NameError::InvalidUtf8,
        NameError::NotCanonical,
    ];
    for error in all {
        let text = error.to_string();
        assert!(
            text.starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-"),
            "{text}"
        );
        assert!(text.contains("; fix surface: "), "{text}");
    }
}
```
4. The four test names above all start with `encode_`, which is what the check filters on; keep them as written.
5. In `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` make five replacements, each string occurs once: `<TITLE-CODEC-INPUT fact="true" status="spec/done">` becomes `<TITLE-CODEC-INPUT fact="true" status="impl/done">`; `<TITLE-CODEC-ENCODE-REFUSALS fact="true" status="spec/done">` becomes `<TITLE-CODEC-ENCODE-REFUSALS fact="true" status="impl/done">`; `<TITLE-CODEC-FIRST-CHARACTER fact="true" status="spec/done">` becomes `<TITLE-CODEC-FIRST-CHARACTER fact="true" status="impl/done">`; `<TITLE-CODEC-LATER-CHARACTERS fact="true" status="spec/done">` becomes `<TITLE-CODEC-LATER-CHARACTERS fact="true" status="impl/done">`; `<NON-ASCII-TITLES-ARE-ESCAPED fact="true" status="spec/done">` becomes `<NON-ASCII-TITLES-ARE-ESCAPED fact="true" status="impl/done">`. Change no other byte of the file.
6. Run the check `bash tools/cargo-test-ran.sh -p vibe-specdoc --test names_codec encode_` (4 passed), then `cargo test -p vibe-specdoc --doc names` (the doctest on `encode_title`), `cargo fmt -p vibe-specdoc` and `cargo clippy -p vibe-specdoc --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** `decode_title` and its refusals (POLY-NAMES-CODEC-2); `child_id` (POLY-NAMES-CODEC-3); the mount name check, which POLY-DIALECT-ROW writes in `vibe-core`, never in `vibe-specdoc`; any caller of the codec (recipes come with POLY-DIALECT and POLY-OPENSPEC); widening the anchor grammar or the address parser; adding `thiserror` to the crate; the tombstone facts of PROP-079.

Entries that write `crates/vibe-specdoc/src/names.rs`, `crates/vibe-specdoc/tests/names_codec.rs` or `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` run one after another.
