//! Child ids of PROP-079 §5: the composite form and its unambiguous joiner.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID");

use vibe_specdoc::names::{CHILD_JOINER, NameError, child_id, decode_title};

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID")]
fn child_id_joins_the_parent_and_the_encoded_child_key() {
    assert_eq!(CHILD_JOINER, "-s-");
    assert_eq!(
        child_id("Idle_timeout", "Active session is kept"),
        Ok("Idle_timeout-s-Active_session_is_kept".to_string())
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID")]
fn child_ids_nest_at_every_depth() {
    let scenario = child_id("Idle_timeout", "Active session is kept").unwrap();
    assert_eq!(
        child_id(&scenario, "Step 1"),
        Ok("Idle_timeout-s-Active_session_is_kept-s-Step_1".to_string())
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-ID-REASON")]
fn the_same_child_key_under_two_parents_gets_two_ids() {
    let login = child_id("Login", "Happy path").unwrap();
    let logout = child_id("Logout", "Happy path").unwrap();
    assert_eq!(login, "Login-s-Happy_path");
    assert_eq!(logout, "Logout-s-Happy_path");
    assert_ne!(login, logout);
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID")]
fn child_id_returns_the_refusal_of_the_child_key() {
    assert_eq!(child_id("Idle_timeout", ""), Err(NameError::Empty));
    assert_eq!(
        child_id("Idle_timeout", " padded"),
        Err(NameError::SurroundingWhitespace)
    );
    assert_eq!(
        child_id("Idle_timeout", "a\tb"),
        Err(NameError::ControlCharacter)
    );
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-ID-JOINER-IS-UNAMBIGUOUS"
)]
fn a_composite_id_splits_at_the_joiner_into_decodable_parts() {
    let id = "Idle_timeout-s-Active_session_is_kept-s-Step_1";
    let keys: Vec<String> = id
        .split(CHILD_JOINER)
        .map(|part| decode_title(part).unwrap())
        .collect();
    assert_eq!(keys, ["Idle timeout", "Active session is kept", "Step 1"]);
    assert_eq!(decode_title(id), Err(NameError::BadEscape));

    // A child key that itself holds `-s-` is escaped, so it still splits once.
    let tricky = child_id("Parent", "a-s-b").unwrap();
    assert_eq!(tricky, "Parent-s-a-2ds-2db");
    let parts: Vec<&str> = tricky.split(CHILD_JOINER).collect();
    assert_eq!(parts, ["Parent", "a-2ds-2db"]);
    assert_eq!(decode_title(parts[1]), Ok("a-s-b".to_string()));
}
