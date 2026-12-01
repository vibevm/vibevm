//! `scope = "system"` and `elevated` on `[[application.ecosystem]]`
//! (PROP-075 `#PLATFORM-ADAPTER`).

use super::Manifest;
use crate::manifest::{EcosystemScope, EcosystemVerb};

/// An `app` package with one `[[installer_options]]` in the steps form.
const PACKAGE: &str = r#"
[package]
name = "demo"
group = "org.vibevm"
kind = "app"
version = "1.1.0"

[application]
id = "demo"

[[installer_options]]
id = "linux"
name = "Linux"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"
result = "owned"

[[installer_options.steps]]
id = "place"
title = "Place it"
kind = "copy"
from = "payload"
"#;

/// One platform adapter: `install` and `list`, with `install` elevated.
const SYSTEM: &str = r#"
[[application.ecosystem]]
id = "os"
name = "system packages"
scope = "system"
elevated = ["install"]

[application.ecosystem.install]
id = "install"
title = "Install items"
kind = "recipe"
script = "eco/install.sh"

[application.ecosystem.list]
id = "list"
title = "List items"
kind = "recipe"
script = "eco/list.sh"
"#;

/// The refusal of a document, from parsing or from validation.
fn refusal(text: &str) -> String {
    match Manifest::parse_str(text) {
        Err(error) => error.to_string(),
        Ok(manifest) => manifest
            .validate()
            .expect_err("the document must be refused")
            .to_string(),
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
fn a_system_adapter_declares_scope_and_elevated_verbs_and_refuses_what_cannot_hold() {
    let manifest = Manifest::parse_str(&format!("{PACKAGE}{SYSTEM}")).unwrap();
    manifest.validate().unwrap();
    let application = manifest.application.as_ref().unwrap();
    let row = &application.ecosystem[0];
    assert_eq!(row.scope, EcosystemScope::System);
    assert!(row.needs_elevation(EcosystemVerb::Install));
    assert!(!row.needs_elevation(EcosystemVerb::List));
    // The machine's packages do not travel between versions.
    assert!(application.migration_entries().is_empty());
    assert_eq!(
        Manifest::parse_str(&toml::to_string(&manifest).unwrap()).unwrap(),
        manifest
    );

    let undeclared = SYSTEM.replace(r#"elevated = ["install"]"#, r#"elevated = ["remove"]"#);
    let message = refusal(&format!("{PACKAGE}{undeclared}"));
    assert!(
        message.contains("application.ecosystem[0].elevated") && message.contains("`remove`"),
        "{message}"
    );

    let recommends = format!(
        "{PACKAGE}{SYSTEM}\n[[application.ecosystem.recommends]]\necosystem = \"os\"\nid = \"tool-a\"\nitem = \"tool-a\"\n"
    );
    let message = refusal(&recommends);
    assert!(
        message.contains("application.ecosystem[0].recommends")
            && message.contains(r#"scope = "system""#),
        "{message}"
    );

    let plain = SYSTEM.replace("scope = \"system\"\nelevated = [\"install\"]\n", "");
    let manifest = Manifest::parse_str(&format!("{PACKAGE}{plain}")).unwrap();
    manifest.validate().unwrap();
    let application = manifest.application.as_ref().unwrap();
    assert_eq!(application.ecosystem[0].scope, EcosystemScope::Version);
    assert!(application.ecosystem[0].elevated.is_empty());
    assert_eq!(application.migration_entries().len(), 1);
}
