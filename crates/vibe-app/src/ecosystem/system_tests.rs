//! Platform adapters (PROP-075 `#PLATFORM-ADAPTER`): what the extras
//! listing and the run record say about an adapter's scope, its
//! privileged verbs and its further verbs. Nothing here runs a child.

use vibe_wire::generated::application_extras as wire;

use super::extras::{ExtrasPolicy, UserExtras};
use super::listing::describe;
use super::tests::{adapter, package};

/// A platform adapter whose `install` and `remove` need administrator rights.
const SYSTEM: &str = r#"
[[application.ecosystem]]
id = "os"
name = "system packages"
scope = "system"
elevated = ["install", "remove"]

[application.ecosystem.install]
id = "install"
title = "Install"
kind = "recipe"
script = "eco/install.sh"

[application.ecosystem.remove]
id = "remove"
title = "Remove"
kind = "recipe"
script = "eco/remove.sh"
"#;

const POLICY: ExtrasPolicy = ExtrasPolicy {
    no_recommends: false,
    no_extras: false,
};

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
fn the_extras_listing_names_a_system_adapters_scope_and_elevated_verbs() {
    let system = package(SYSTEM);
    let row = describe(
        &system,
        &system.application.ecosystem[0],
        &[],
        &UserExtras::default(),
        POLICY,
    );
    assert_eq!(row.scope, Some(wire::Scope::System));
    assert_eq!(row.elevated, vec![wire::Verb::Install, wire::Verb::Remove]);
    // A runtime adapter's row carries neither member.
    let plain = package(&adapter("npm", ""));
    let row = describe(
        &plain,
        &plain.application.ecosystem[0],
        &[],
        &UserExtras::default(),
        POLICY,
    );
    assert!(row.scope.is_none());
    assert!(row.elevated.is_empty());
}
