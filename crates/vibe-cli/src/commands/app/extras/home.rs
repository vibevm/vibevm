//! List the runtime package managers in the default version of each installed slot.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#SLOT-EXTRAS");

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;
use vibe_app::{ExtrasPolicy, Index, SettingsRoot};
use vibe_wire::generated::{application_extras as extras, application_packages as packages};

use crate::{cli::ExtrasTargetArgs, output};

pub(super) const PACKAGES_PROTOCOL: &str = "vibe-app-packages/1";

pub(super) fn list(
    ctx: &output::Context,
    settings: &SettingsRoot,
    target: &ExtrasTargetArgs,
    embedded_root: Option<&Path>,
    offline: bool,
) -> Result<Option<i32>> {
    let index = Index::load(settings)?;
    let slots: BTreeSet<_> = index
        .installations
        .values()
        .map(|row| row.slot.clone())
        .collect();
    let operation = super::Operation::new(ctx, settings, target, embedded_root, offline)?;
    let document = operation.around(settings, offline, |cx| {
        let mut document = packages::ApplicationPackages {
            protocol: PACKAGES_PROTOCOL.into(),
            managers: Vec::new(),
            notices: Vec::new(),
        };
        for slot in slots {
            match vibe_app::extras_listing(
                cx,
                &slot,
                None,
                target.ecosystem.as_deref(),
                true,
                ExtrasPolicy::default(),
            ) {
                Ok(listing) => {
                    for row in listing.ecosystems {
                        if row.scope == Some(extras::Scope::System) {
                            continue;
                        }
                        let unobserved = if row.verbs.contains(&extras::Verb::List) {
                            row.observed_failed
                        } else {
                            Some(format!("the adapter `{}` declares no `list` verb", row.id))
                        };
                        document.managers.push(packages::Manager {
                            kind: packages::Kind::Runtime,
                            slot: listing.slot.clone(),
                            key: listing.key.clone(),
                            version: listing.version.clone(),
                            ecosystem: row.id,
                            name: row.name,
                            verbs: row.verbs.into_iter().map(verb).collect(),
                            items: row.observed,
                            unobserved,
                        });
                    }
                }
                Err(error)
                    if matches!(
                        error.code(),
                        "no_ecosystem" | "not_installed" | "unknown_ecosystem"
                    ) => {}
                Err(error) => document.notices.push(format!("slot `{slot}`: {error}")),
            }
        }
        Ok(document)
    })?;
    if ctx.is_json() {
        ctx.emit_json(&document)?;
    } else {
        for m in &document.managers {
            ctx.summary(&format!(
                "  {} {} · {} ({})",
                m.slot, m.version, m.name, m.ecosystem
            ));
            if let Some(reason) = &m.unobserved {
                ctx.summary(&format!("    not observed: {reason}"));
            } else if m.items.is_empty() {
                ctx.summary("    installed none");
            } else {
                ctx.summary(&format!("    installed {}", m.items.join(" ")));
            }
        }
        for notice in &document.notices {
            ctx.summary(&format!("  note: {notice}"));
        }
        let count = document
            .managers
            .iter()
            .map(|m| &m.slot)
            .collect::<BTreeSet<_>>()
            .len();
        ctx.trailer(&format!(
            "vibe app extras list: {} ecosystem(s) across {count} slot(s)",
            document.managers.len()
        ));
    }
    Ok(None)
}

fn verb(v: extras::Verb) -> packages::Verb {
    match v {
        extras::Verb::Install => packages::Verb::Install,
        extras::Verb::List => packages::Verb::List,
        extras::Verb::Remove => packages::Verb::Remove,
        extras::Verb::SelfUpgrade => packages::Verb::SelfUpgrade,
        extras::Verb::Upgrade => packages::Verb::Upgrade,
        extras::Verb::Detect => packages::Verb::Detect,
    }
}
