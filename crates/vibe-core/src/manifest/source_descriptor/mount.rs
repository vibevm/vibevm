//! The one mount name check of a dialect source row (PROP-079 `#MOUNT-NAME`,
//! PROP-081 `#DIALECT-ROW-FIELD-RULES` rule 7). Every crate that checks a
//! mount name calls [`check_mount_name`]; no second copy of the grammar or of
//! the reserved names exists.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME");

use specmark::spec;

use crate::layout;

/// The mount names a dialect row may not use: directories the specs root
/// already gives a meaning.
pub const RESERVED_MOUNT_NAMES: [&str; 7] = [
    "boot", "changes", "common", "modules", "flows", "skills", "examples",
];

/// Why a mount name is refused. The grammar is checked before the reserved names.
///
/// ```
/// use vibe_core::manifest::{MountNameError, check_mount_name};
/// assert_eq!(check_mount_name("Boot"), Err(MountNameError::Grammar));
/// assert_eq!(check_mount_name("boot"), Err(MountNameError::Reserved));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME")]
pub enum MountNameError {
    /// The name breaks `[a-z][a-z0-9-]*`.
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: write the mount as a lowercase ASCII letter followed by lowercase ASCII letters, digits and `-`"
    )]
    Grammar,
    /// The name is one of [`RESERVED_MOUNT_NAMES`].
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: choose a mount other than boot, changes, common, modules, flows, skills and examples"
    )]
    Reserved,
}

/// Check a mount name: `[a-z][a-z0-9-]*` and none of [`RESERVED_MOUNT_NAMES`].
///
/// ```
/// use vibe_core::manifest::{MountNameError, check_mount_name};
/// assert_eq!(check_mount_name("openspec"), Ok(()));
/// assert_eq!(check_mount_name("Open_Spec"), Err(MountNameError::Grammar));
/// assert_eq!(check_mount_name("common"), Err(MountNameError::Reserved));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME")]
pub fn check_mount_name(mount: &str) -> Result<(), MountNameError> {
    if !is_lower_word(mount) {
        return Err(MountNameError::Grammar);
    }
    if RESERVED_MOUNT_NAMES.contains(&mount) {
        return Err(MountNameError::Reserved);
    }
    Ok(())
}

/// The mount directory of a dialect row, `<specs root>/<mount>`, `/`-separated.
///
/// ```
/// assert_eq!(vibe_core::manifest::mount_directory("openspec"), "vibevm/vibespecs/openspec");
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE")]
pub fn mount_directory(mount: &str) -> String {
    crate::machine_json_path(&layout::current_specs_root().join(mount))
}

/// `[a-z][a-z0-9-]*`, the word grammar a dialect name and a mount name share.
pub(super) fn is_lower_word(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Private mirror directory for a validated canonical checkout key.
pub fn target_mirror_directory(checkout_key: &str, mount: &str) -> String {
    assert!(
        checkout_key.len() == 16
            && checkout_key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid checkout key"
    );
    assert!(check_mount_name(mount).is_ok(), "invalid mount");
    format!(".vibe/mirrors/{checkout_key}/{mount}")
}
