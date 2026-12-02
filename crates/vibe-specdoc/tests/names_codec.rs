//! The title codec of PROP-079 against its own test vectors and refusals.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-VECTORS");

use std::collections::BTreeSet;

use vibe_specdoc::names::{NameError, decode_title, encode_title};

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
            text.starts_with(
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-"
            ),
            "{text}"
        );
        assert!(text.contains("; fix surface: "), "{text}");
    }
}

/// The eight ids of PROP-079 `#TITLE-CODEC-REFUSED-IDS`, each with its error.
const REFUSED_IDS: [(&str, NameError); 8] = [
    ("Idle-timeout", NameError::BadEscape),
    ("x7", NameError::BadEscape),
    ("-2dabc", NameError::BadFirstCharacter),
    ("Idle-2Dx", NameError::BadEscape),
    ("9abc", NameError::BadFirstCharacter),
    ("a-zz", NameError::BadEscape),
    ("xzz", NameError::BadEscape),
    ("", NameError::Empty),
];

/// The thirteen ids of PROP-079 `#TITLE-CODEC-MORE-REFUSED-IDS`, each with its
/// error.
const MORE_REFUSED_IDS: [(&str, NameError); 13] = [
    ("Idle timeout", NameError::NotCanonical),
    ("a.b", NameError::NotCanonical),
    ("x41bc", NameError::NotCanonical),
    ("a-41", NameError::NotCanonical),
    ("a-20b", NameError::NotCanonical),
    ("a_", NameError::NotCanonical),
    ("Idle__", NameError::NotCanonical),
    ("xd0abc", NameError::InvalidUtf8),
    ("a-ff", NameError::InvalidUtf8),
    ("_abc", NameError::BadFirstCharacter),
    ("x", NameError::BadEscape),
    ("a-", NameError::BadEscape),
    (
        "Idle_timeout-s-Active_session_is_kept",
        NameError::BadEscape,
    ),
];

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-VECTORS")]
fn decode_title_gives_back_the_sixteen_vector_keys() {
    for (key, id) in VECTORS {
        assert_eq!(decode_title(id), Ok(key.to_string()), "id {id}");
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-REFUSED-IDS")]
fn decode_title_refuses_the_eight_listed_ids() {
    for (id, error) in REFUSED_IDS {
        assert_eq!(decode_title(id), Err(error), "id {id:?}");
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-MORE-REFUSED-IDS")]
fn decode_title_refuses_the_thirteen_further_ids() {
    for (id, error) in MORE_REFUSED_IDS {
        assert_eq!(decode_title(id), Err(error), "id {id:?}");
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-OUTPUT-PROPERTIES")]
fn decode_title_round_trips_every_vector_key() {
    let mut ids = BTreeSet::new();
    for (key, _) in VECTORS {
        let id = encode_title(key).unwrap();
        assert_eq!(decode_title(&id), Ok(key.to_string()), "key {key:?}");
        ids.insert(id);
    }
    // Sixteen different keys give sixteen different ids.
    assert_eq!(ids.len(), VECTORS.len());
}
