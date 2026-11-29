use super::*;
/// This home's installations of one package, by parsed version.
pub(super) fn installed_of<'i>(
    index: &'i Index,
    heading: &Heading,
) -> BTreeMap<semver::Version, (&'i String, &'i Installation)> {
    index
        .installations
        .iter()
        .filter(|(_, record)| {
            record.package.group == heading.group && record.package.name == heading.name
        })
        .filter_map(|(key, record)| {
            semver::Version::parse(&record.package.version)
                .ok()
                .map(|version| (version, (key, record)))
        })
        .collect()
}

pub(super) fn row(
    heading: &Heading,
    version: &semver::Version,
    origin: Origin,
    domain: &Domain,
    installed: &BTreeMap<semver::Version, (&String, &Installation)>,
    index: &Index,
    drop: Vec<String>,
) -> wire::Row {
    let found = installed.get(version);
    wire::Row {
        platform_available: domain
            .versions
            .iter()
            .find(|r| &r.version == version)
            .and_then(|r| r.platform_available),
        version: version.to_string(),
        origin: match origin {
            Origin::Template => wire::Origin::Template,
            Origin::Published => wire::Origin::Published,
            Origin::Overrides => wire::Origin::Overrides,
        },
        state: match found {
            None => wire::State::Available,
            Some((key, record)) => state_of(index, heading, key, record),
        },
        channels: domain
            .channels
            .iter()
            .filter(|(_, members)| members.contains(version))
            .map(|(name, _)| name.clone())
            .collect(),
        key: found.map(|(key, _)| (*key).clone()),
        drop,
    }
}

/// One installed version's local state (PROP-075
/// `#VERSIONS-LIST-OUTPUT`). The slot's default outranks every other
/// mark, because it is the one a bare command reaches.
fn state_of(index: &Index, heading: &Heading, key: &str, record: &Installation) -> wire::State {
    let default = heading
        .slot
        .as_deref()
        .and_then(|slot| index.slots.get(slot))
        .and_then(|state| state.default.as_deref());
    if default == Some(key) {
        return wire::State::InstalledDefault;
    }
    if record.lifecycle.hidden {
        return wire::State::InstalledHidden;
    }
    if record.lifecycle.held {
        return wire::State::InstalledHeld;
    }
    wire::State::Installed
}

pub(super) fn template_wire(facts: &TemplateFacts) -> wire::Template {
    wire::Template {
        coordinate: facts.coordinate.clone(),
        revision: facts.revision.clone(),
        version_list_url: facts.version_list_url.clone(),
        fetched_at: facts.fetched_at.clone(),
        snapshot_synced: facts.snapshot_synced.clone(),
    }
}
