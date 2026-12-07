//! Full validation of a parsed [`SiteProfile`], split from `site_profile.rs`
//! to keep the root module well within the 600-line budget.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-019#site-profile");

use std::collections::BTreeSet;

use crate::manifest::{EffectiveSourcePolicy, SourcePolicyDecl};

use super::{SiteProfile, SiteProfileError, home_paths};

impl SiteProfile {
    pub(super) fn validate(&self, origin: &str) -> Result<(), SiteProfileError> {
        let invalid = |key: String, reason: &str, fix: &str| SiteProfileError::Invalid {
            origin: origin.to_owned(),
            key,
            reason: reason.to_owned(),
            fix: fix.to_owned(),
        };
        if self
            .name
            .as_deref()
            .is_some_and(|name| name.trim().is_empty())
        {
            return Err(invalid(
                "name".into(),
                "it is empty",
                "give the profile a name or drop the key",
            ));
        }
        let mut names = BTreeSet::new();
        for (index, registry) in self.registries.iter().enumerate() {
            let key = format!("registry[{index}]");
            if registry.name.trim().is_empty() {
                return Err(invalid(
                    format!("{key}.name"),
                    "it is empty",
                    "name every registry",
                ));
            }
            if !names.insert(registry.name.as_str()) {
                return Err(invalid(
                    format!("{key}.name"),
                    &format!("`{}` is declared twice", registry.name),
                    "give each `[[registry]]` a distinct name",
                ));
            }
            if registry.url.trim().is_empty() {
                return Err(invalid(
                    format!("{key}.url"),
                    "it is empty",
                    "give the registry's url",
                ));
            }
            registry.checked_type().map_err(|error| {
                invalid(
                    format!("{key}.type"),
                    &error.to_string(),
                    "match the type to the url, or drop `type` to infer it",
                )
            })?;
        }
        for (index, mirror) in self.mirrors.iter().enumerate() {
            if mirror.of.trim().is_empty() || mirror.url.trim().is_empty() {
                return Err(invalid(
                    format!("mirror[{index}]"),
                    "`of` and `url` must both be set",
                    "name the registry (`of`, or `*`) and the mirror url",
                ));
            }
        }
        for (index, row) in self.overrides.iter().enumerate() {
            if row.pkgref.trim().is_empty() || row.source_url.trim().is_empty() {
                return Err(invalid(
                    format!("override[{index}]"),
                    "`pkgref` and `source_url` must both be set",
                    "name the package and its source",
                ));
            }
        }
        let empty = SourcePolicyDecl::default();
        EffectiveSourcePolicy::merge(&self.source_policy, &empty, &empty).map_err(|error| {
            invalid(
                "source_policy".into(),
                &error.to_string(),
                "use `github`, `gitverse` or `host:<name>`, each once",
            )
        })?;
        self.remap_rows(origin)?;
        home_paths::check(self).map_err(|(key, reason, fix)| invalid(key.into(), &reason, fix))?;
        for (key, value) in [
            ("self.url", self.self_source.url.as_deref()),
            ("self.api", self.self_source.api.as_deref()),
        ] {
            if value.is_some_and(|value| value.trim().is_empty()) {
                return Err(invalid(
                    key.into(),
                    "it is empty",
                    "give a value or drop the key",
                ));
            }
        }
        if let Some((key, reason, fix)) = self.proxy.problem() {
            return Err(invalid(key.into(), &reason, fix));
        }
        if let Some((key, reason, fix)) = self.tls.problem() {
            return Err(invalid(key.into(), &reason, fix));
        }
        for (key, written) in [
            ("trust.trusted_groups", &self.trust.trusted_groups),
            ("trust.untrusted_groups", &self.trust.untrusted_groups),
        ] {
            for (index, entry) in written.iter().enumerate() {
                crate::trust::GroupPattern::parse(entry).map_err(|error| {
                    invalid(
                        format!("{key}[{index}]"),
                        &error.to_string(),
                        "name a group (`org.example`) or a subtree (`org.example.*`)",
                    )
                })?;
            }
        }
        self.ai.validate(origin)
    }
}
