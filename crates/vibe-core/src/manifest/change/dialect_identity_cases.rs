//! The delta identity of a dialect change (PROP-082 OPENSPEC-DELTA-IDENTITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY");

use super::*;

/// The raw text of the MODIFIED block of the opening example of PROP-082
/// (lines 3 to 15 of its delta spec, LF, no trailing whitespace).
const SHORTEN_BLOCK: &str = concat!(
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 10 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 10 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 10 minutes\n",
    "- **THEN** the session is closed",
);
const REMEMBER_BLOCK: &str = "### Requirement: Remember me\nThe system SHALL remember a user for 30 days.\n#### Scenario: Returning user\n- remembered";
const DOC: &str = "spec://org.acme/auth/openspec/session";

fn op(id: &str, class: OperationClass, target: &str, base: BasePin) -> Operation {
    Operation {
        id: id.to_string(),
        class,
        target: format!("{DOC}#{target}"),
        parent: None,
        base,
        to_key: None,
        reason: None,
        heir: None,
        payload: None,
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY"
)]
fn dialect_identity_frames_the_edition_values() {
    let a = BasePin::Digest(format!("sha256:{}", "a".repeat(64)));
    let b = BasePin::Digest(format!("sha256:{}", "b".repeat(64)));
    let replace = op(
        "op-replace-617b4267f15a",
        OperationClass::Replace,
        "Idle_timeout",
        a.clone(),
    );
    assert_eq!(
        dialect_delta_identity(
            "shorten-idle-timeout",
            "org.acme/auth",
            ".",
            &[DialectPayload {
                operation: &replace,
                payload: SHORTEN_BLOCK.as_bytes()
            }]
        ),
        "sha256:6e7229e823a3ee52ed346abac9d534bcd7dcd34161cfb961d078f169fa6fcc22"
    );
    let mut unpinned = replace.clone();
    unpinned.base = BasePin::Unpinned;
    assert_eq!(
        dialect_delta_identity(
            "shorten-idle-timeout",
            "org.acme/auth",
            ".",
            &[DialectPayload {
                operation: &unpinned,
                payload: SHORTEN_BLOCK.as_bytes()
            }]
        ),
        "sha256:4ebe56e63a1e17a02ccf53c5da9d4b721d3258ce0cd27ce6adf1fa4cec3fa067"
    );
    let mut rename = op(
        "op-rename-617b4267f15a",
        OperationClass::Rename,
        "Idle_timeout",
        a,
    );
    rename.to_key = Some("Session timeout".to_string());
    let mut add = op(
        "op-add-a141df1ee0b8",
        OperationClass::Add,
        "Remember_me",
        BasePin::Absent,
    );
    add.parent = Some(format!("{DOC}#Requirements"));
    let mut remove = op(
        "op-remove-1234aabb2b39",
        OperationClass::Remove,
        "Legacy_grace",
        b,
    );
    remove.reason = Some("Replaced by the idle timeout.".to_string());
    let items = [
        DialectPayload {
            operation: &remove,
            payload: b"",
        },
        DialectPayload {
            operation: &rename,
            payload: b"",
        },
        DialectPayload {
            operation: &add,
            payload: REMEMBER_BLOCK.as_bytes(),
        },
    ];
    let expected = "sha256:ac55abc7cc7b3be9a1f49ae5f47e615c5de9cc85c959553198599fcc8271b0b6";
    assert_eq!(
        dialect_delta_identity("rework", "org.acme/auth", ".", &items),
        expected
    );
    let reversed = [items[2], items[1], items[0]];
    assert_eq!(
        dialect_delta_identity("rework", "org.acme/auth", ".", &reversed),
        expected
    );
    assert_eq!(
        dialect_delta_identity(
            "chg-0123456789abcdef0123456789abcdef",
            "org.fixture/alpha",
            ".",
            &[]
        ),
        "sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70"
    );
}
