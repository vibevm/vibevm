use super::*;
/// The human listing: one block per package, the rows newest first, and
/// the slot's trailer.
pub(super) fn print(
    listing: &wire::ApplicationVersions,
    ctx: &output::Context,
    in_drop: bool,
    drops: &[PathBuf],
    policy: vibe_core::version_select::VersionSelect,
) {
    if ctx.is_quiet() {
        let total: u64 = listing
            .packages
            .iter()
            .map(|pkg| u64::from(pkg.total))
            .sum();
        let unit = if total == 1 { "version" } else { "versions" };
        println!(
            "{}: {total}{} {unit} · default {} · versions select {}",
            listing.target,
            if listing.packages.iter().any(|p| p.partial) {
                "+ (partial)"
            } else {
                ""
            },
            listing.default.as_deref().unwrap_or("none"),
            policy.as_str(),
        );
        return;
    }
    use output::language::{Cell, List, Meta, Role, Row, paint, rule};
    let mut blocks = Vec::new();
    for package in &listing.packages {
        let suffix = if in_drop { " in the drop" } else { "" };
        let count = if package.partial {
            format!("{}+ · partial · newest first", package.total)
        } else if package.total == 0 {
            "0".to_owned()
        } else {
            format!("{} · newest first", package.total)
        };
        let mut block = rule(
            &format!("versions of {}{suffix}", package.package),
            Some(&count),
        );
        let rows = package
            .versions
            .iter()
            .map(|row| {
                let origin = match row.origin {
                    wire::Origin::Template => "template",
                    wire::Origin::Published => "published",
                    wire::Origin::Overrides => "overrides",
                };
                let states = state_label(&row.state)
                    .into_iter()
                    .chain((!row.drop.is_empty()).then_some("in drop"))
                    .map(|s| Meta::State(s.to_owned()))
                    .chain((row.platform_available == Some(false)).then(|| {
                        Meta::State(format!(
                            "no artifact for {}/{}",
                            std::env::consts::OS,
                            std::env::consts::ARCH
                        ))
                    }))
                    .collect();
                Row::new(vec![
                    Cell::text(&row.version),
                    Cell::text(origin),
                    Cell::text(row.channels.join(", ")),
                ])
                .meta(states)
            })
            .collect::<Vec<_>>();
        if !rows.is_empty() {
            block.push_str("\n\n");
            block.push_str(&List::new(rows).render());
        }
        if in_drop && package.total == 0 {
            let locations = drops
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            block.push_str(&format!(
                "\n\n  (the drop {locations} holds no payload of this package for {}/{})",
                std::env::consts::OS,
                std::env::consts::ARCH
            ));
        }
        if package.partial {
            block.push_str(&format!(
                "\n  partial result: {}",
                package
                    .partial_reason
                    .as_deref()
                    .unwrap_or("incomplete cache")
            ));
        }
        if package.has_more {
            block.push_str("\n  use --all or a higher --limit to continue");
        } else if package.more > 0 {
            block.push_str(&format!(
                "\n  {}",
                paint(
                    Role::Dim,
                    &format!("({} more; --all shows every one)", package.more)
                )
            ));
        }
        for notice in &package.notices {
            ctx.diagnostic(notice);
        }
        blocks.push(block);
    }
    blocks.push(paint(Role::Dim, &trailer(listing, policy)));
    ctx.block(&blocks.join("\n\n"));
}

fn state_label(state: &wire::State) -> Option<&'static str> {
    match state {
        wire::State::Available => None,
        wire::State::Installed => Some("installed"),
        wire::State::InstalledDefault => Some("installed (default)"),
        wire::State::InstalledHidden => Some("installed (hidden)"),
        wire::State::InstalledHeld => Some("installed (held)"),
    }
}

/// The trailer: the slot, the default, the mirror's sync time — and the
/// version-selection policy, which is the fact that turns this listing
/// from "what exists" into "what an install here would pick".
///
/// Under `drop-only` the rows are **not** filtered. A listing's job is to
/// show the domain, and `--in-drop` is the flag that narrows it; hiding
/// the unselectable rows would also hide the version an operator has to
/// carry into the drop, which is the one thing the policy's own refusal
/// goes out of its way to name. The trailer says which rows are
/// selectable instead.
fn trailer(
    listing: &wire::ApplicationVersions,
    policy: vibe_core::version_select::VersionSelect,
) -> String {
    let mut parts = Vec::new();
    match &listing.slot {
        Some(slot) => parts.push(format!("slot {slot}")),
        None => parts.push(format!("package {}", listing.target)),
    }
    parts.push(format!(
        "default {}",
        listing.default.as_deref().unwrap_or("none")
    ));
    if listing.off {
        parts.push(
            "the slot is off: its commands fall through to the system program, and \
             `vibe app use <slot> --default` turns it on"
                .to_owned(),
        );
    }
    if let Some(synced) = &listing.snapshot_synced {
        parts.push(format!("mirror snapshot synced {synced}"));
    }
    parts.push(match policy {
        vibe_core::version_select::VersionSelect::Newest => "versions select newest".to_owned(),
        vibe_core::version_select::VersionSelect::PreferDrop => {
            "versions select prefer-drop: a requirement picks the newest `in drop` row it \
             matches, else the newest"
                .to_owned()
        }
        vibe_core::version_select::VersionSelect::DropOnly => {
            "versions select drop-only: only an `in drop` or installed row is selectable".to_owned()
        }
    });
    parts.join(" · ")
}
