//! Platform adapters (PROP-075 `#PLATFORM-ADAPTER`): what the extras
//! listing and the run record say about an adapter's scope, its
//! privileged verbs and its further verbs. Nothing here runs a child.

use vibe_core::manifest::{EcosystemVerb, Manifest};
use vibe_wire::generated::application_extras as wire;

use super::Target;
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

/// A platform adapter with the two further verbs: `upgrade` is a recipe,
/// `detect` a shell command.
const VERBS: &str = r#"
[[application.ecosystem]]
id = "os"
name = "system packages"
scope = "system"

[application.ecosystem.install]
id = "install"
title = "Install"
kind = "recipe"
script = "eco/install.sh"

[application.ecosystem.upgrade]
id = "upgrade"
title = "Upgrade"
kind = "recipe"
script = "eco/upgrade.sh"

[application.ecosystem.detect]
id = "detect"
title = "Detect"
kind = "shell"
command = "exit 0"
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
fn upgrade_and_detect_are_declared_listed_and_retried() {
    let system = package(VERBS);
    let declared = &system.application.ecosystem[0];
    assert_eq!(
        declared.declared_verbs(),
        [
            EcosystemVerb::Install,
            EcosystemVerb::Upgrade,
            EcosystemVerb::Detect
        ]
    );
    let row = describe(&system, declared, &[], &UserExtras::default(), POLICY);
    assert_eq!(
        row.verbs,
        vec![wire::Verb::Install, wire::Verb::Upgrade, wire::Verb::Detect]
    );
    assert_eq!(
        super::wire_verb(EcosystemVerb::Detect),
        vibe_wire::generated::application_ecosystem::Verb::Detect
    );
    // `upgrade` takes the items as argv, so a `shell` spelling is refused.
    // `Manifest::parse_str` runs `validate`, so the refusal is its error.
    let shell = VERBS.replace(
        "kind = \"recipe\"\nscript = \"eco/upgrade.sh\"",
        "kind = \"shell\"\ncommand = \"exit 0\"",
    );
    let text = format!(
        "[package]\ngroup = \"org.example\"\nname = \"runtime\"\nkind = \"app\"\nversion = \"2.0.0\"\n\n[application]\nid = \"runtime\"\n{shell}"
    );
    let message = Manifest::parse_str(&text).unwrap_err().to_string();
    assert!(
        message.contains("application.ecosystem[0].upgrade.kind"),
        "{message}"
    );
    assert!(!EcosystemVerb::Upgrade.skips_empty_list());
    assert!(EcosystemVerb::Remove.skips_empty_list());
    let aim = |verb| Target {
        slot: "runtime",
        version: None,
        ecosystem: None,
        verb,
        elevate: false,
        given: false,
    };
    assert_eq!(
        aim(EcosystemVerb::Upgrade).retry("os", &["tool-a".to_owned()]),
        "vibe app extras upgrade runtime --ecosystem os tool-a"
    );
    assert_eq!(
        aim(EcosystemVerb::Detect).retry("os", &[]),
        "vibe app extras detect runtime --ecosystem os"
    );
}
