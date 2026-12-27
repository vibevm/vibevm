#![deny(unsafe_code)]
use super::{Kind, Project};
use std::{cmp::Reverse, collections::HashMap, time::SystemTime};

/// Stable grouping keeps every checkout individually addressable. Never use a remote URL as a display label.
pub(super) fn arrange(
    rows: &mut [Project],
    values: &toml::Table,
    activity: impl Fn(&Project) -> Option<SystemTime>,
) -> usize {
    let get = |key: &str| values.get("workspaces").and_then(|v| v.get(key));
    if get("project_order_by").and_then(|v| v.as_str()) == Some("recent") {
        rows.sort_by_cached_key(|p| Reverse(activity(p)));
    }
    let grouping = get("multi_checkout_grouping").and_then(|v| v.as_str());
    let overrides = get("checkout_group_overrides");
    let mut first = HashMap::new();
    let mut ranks = HashMap::new();
    for (i, p) in rows.iter().enumerate() {
        let mut rank = i;
        if p.kind == Kind::Git
            && let Some(remote) = p.remote.as_deref().filter(|r| !r.is_empty())
            && overrides
                .and_then(|v| {
                    p.root
                        .to_str()
                        .and_then(|path| v.get(format!("{}:{path}", p.host)))
                        .or_else(|| v.get(remote))
                })
                .and_then(|v| v.as_str())
                .or(grouping)
                == Some("repository")
        {
            rank = *first
                .entry((p.host.clone(), p.parent.clone(), remote.to_owned()))
                .or_insert(i);
        }
        ranks.insert(p.id.clone(), rank);
    }
    rows.sort_by_key(|p| ranks[&p.id]);
    values
        .get("hosts")
        .and_then(|v| v.get("default_host"))
        .and_then(|v| v.as_str())
        .and_then(|h| rows.iter().position(|p| p.host == h))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(raw: &str) -> (Vec<String>, usize) {
        let mut rows = vec![];
        for (name, host, remote) in [
            ("a", "local", "r"),
            ("b", "other", "s"),
            ("c", "local", "r"),
        ] {
            let mut p = Project::new(std::path::Path::new(name), Kind::Git, host);
            p.id = name.into();
            p.remote = Some(remote.into());
            rows.push(p);
        }
        let cursor = arrange(&mut rows, &toml::from_str(raw).unwrap(), |p| {
            (p.id == "b").then_some(SystemTime::UNIX_EPOCH)
        });
        (rows.into_iter().map(|p| p.id).collect(), cursor)
    }
    #[test]
    // effect-witness: SET-WORKSPACES-PROJECT-ORDER-BY
    fn order() {
        assert_eq!(
            list("workspaces.project_order_by='manual'").0,
            ["a", "b", "c"]
        );
        assert_eq!(
            list("workspaces.project_order_by='recent'").0,
            ["b", "a", "c"]
        );
    }
    #[test]
    // effect-witness: SET-WORKSPACES-MULTI-CHECKOUT-GROUPING
    fn group() {
        assert_eq!(
            list("workspaces.multi_checkout_grouping='repository'").0,
            ["a", "c", "b"]
        );
        assert_eq!(
            list("workspaces.multi_checkout_grouping='separate'").0,
            ["a", "b", "c"]
        );
    }
    #[test]
    // effect-witness: SET-WORKSPACES-CHECKOUT-GROUP-OVERRIDES
    fn override_group() {
        assert_eq!(
            list("[workspaces.checkout_group_overrides]\nr='repository'\n'local:c'='separate'").0,
            ["a", "b", "c"]
        );
        assert_eq!(
            list("workspaces.checkout_group_overrides.r='repository'").0,
            ["a", "c", "b"]
        );
        assert_eq!(
            list("workspaces.checkout_group_overrides.r='separate'").0,
            ["a", "b", "c"]
        );
    }
    #[test]
    // effect-witness: SET-WORKSPACES-DEFAULT-HOST
    fn host() {
        assert_eq!(list("hosts.default_host='local'").1, 0);
        assert_eq!(list("hosts.default_host='other'").1, 1);
    }
}

#[cfg(test)]
mod prefs_effects_tests;
