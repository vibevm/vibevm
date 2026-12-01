//! The consent gate of an adapter's privileged verbs (PROP-075
//! `#PLATFORM-ADAPTER`). Nothing here runs a child.

use vibe_core::manifest::EcosystemVerb;

use super::Target;
use super::elevation::refuse_unconsented;
use super::tests::package;

/// A platform adapter whose `install` and `upgrade` need administrator rights.
const SYSTEM: &str = r#"
[[application.ecosystem]]
id = "os"
name = "system packages"
scope = "system"
elevated = ["install", "upgrade"]

[application.ecosystem.install]
id = "install"
title = "Install"
kind = "recipe"
script = "eco/install.sh"

[application.ecosystem.list]
id = "list"
title = "List"
kind = "recipe"
script = "eco/list.sh"

[application.ecosystem.upgrade]
id = "upgrade"
title = "Upgrade"
kind = "recipe"
script = "eco/upgrade.sh"
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
fn an_elevated_verb_is_refused_before_anything_runs_unless_consented() {
    let adapters = package(SYSTEM).application.ecosystem.clone();
    let items = vec!["tool-a".to_owned()];
    let given = [items.clone()];
    let empty = [Vec::new()];
    let install = Target {
        slot: "runtime",
        version: None,
        ecosystem: None,
        verb: EcosystemVerb::Install,
        elevate: false,
        given: true,
    };
    let error = refuse_unconsented(&install, &adapters, &given).unwrap_err();
    assert_eq!(error.code(), "ecosystem_elevation_required");
    let message = error.to_string();
    assert!(
        message.contains("`vibe app extras install runtime --ecosystem os tool-a --elevate`"),
        "{message}"
    );
    // An install with nothing to install does not run, so it needs no consent.
    assert!(refuse_unconsented(&install, &adapters, &empty).is_ok());
    // An empty upgrade still runs: it upgrades everything.
    let upgrade = Target {
        verb: EcosystemVerb::Upgrade,
        ..install
    };
    assert_eq!(
        refuse_unconsented(&upgrade, &adapters, &empty)
            .unwrap_err()
            .code(),
        "ecosystem_elevation_required"
    );
    let list = Target {
        verb: EcosystemVerb::List,
        ..install
    };
    assert!(refuse_unconsented(&list, &adapters, &empty).is_ok());
    let consented = Target {
        elevate: true,
        ..install
    };
    assert!(refuse_unconsented(&consented, &adapters, &given).is_ok());
    assert_eq!(
        consented.retry("os", &items),
        "vibe app extras install runtime --ecosystem os tool-a --elevate"
    );
}
