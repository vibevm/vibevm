specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#MIRROR-NPM-DROP");
use super::{CachedVersionList, TemplateError, filtered_version_list};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vibe_core::manifest::{Scalar, TemplateSection, VersionSource};
use vibe_template::VersionRecord;

/// SHA-256 values measured after upstream SRI verification, for one npm release.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct NpmVersionDigests {
    /// Root package tarball when selected.
    pub root: Option<String>,
    /// Verified bundle archive digests, keyed by their frozen metadata field.
    pub bundles: BTreeMap<String, String>,
    /// Selected child package tarballs keyed by platform.
    pub platforms: BTreeMap<String, String>,
}
impl NpmVersionDigests {
    /// Supply verified mirror fields to a render without changing the online parser.
    pub fn enrich(&self, record: &mut VersionRecord) {
        if let Some(root) = &self.root {
            for key in ["vibe_sha256", "sha256"] {
                record.meta.insert(key.into(), Scalar::String(root.clone()));
            }
        }
        for (k, v) in &self.bundles {
            record.meta.insert(k.clone(), Scalar::String(v.clone()));
        }
        for (platform, hash) in &self.platforms {
            record
                .meta
                .insert(field(platform), Scalar::String(hash.clone()));
        }
    }
}
fn field(p: &str) -> String {
    format!("sha256_{}", p.replace('-', "_"))
}
fn hash(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
        .map(str::to_owned)
}
/// Read only declared digest fields from a locally primed mirror document.
pub fn frozen_npm_digests(
    source: &VersionSource,
    doc: &Value,
) -> BTreeMap<String, NpmVersionDigests> {
    let VersionSource::Npm {
        platform_packages, ..
    } = source
    else {
        return BTreeMap::new();
    };
    doc["versions"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(v, r)| {
            (
                v.clone(),
                NpmVersionDigests {
                    root: hash(&r["vibe_sha256"]),
                    bundles: r
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(k, _)| {
                            k.as_str() == "bundle_sha256" || k.starts_with("bundle_sha256_")
                        })
                        .filter_map(|(k, v)| Some((k.clone(), hash(v)?)))
                        .collect(),
                    platforms: platform_packages
                        .keys()
                        .filter_map(|k| hash(&r[field(k)]).map(|h| (k.clone(), h)))
                        .collect(),
                },
            )
        })
        .collect()
}

/// Trim a complete upstream response to the versions published in one snapshot.
pub fn filtered_version_list_for_source(
    upstream: &CachedVersionList,
    source: &VersionSource,
    keep: &[semver::Version],
    npm_digests: Option<&BTreeMap<String, NpmVersionDigests>>,
) -> Result<CachedVersionList, TemplateError> {
    let bad = |reason: String| TemplateError::Declaration {
        package: upstream.source_url.clone(),
        reason,
    };
    if !upstream.complete {
        return Err(bad("cannot freeze an incomplete version list".into()));
    }
    let wanted: BTreeSet<_> = keep.iter().collect();
    let section = TemplateSection {
        versions: source.clone(),
        digests: None,
        channels: Vec::new(),
        version_list_ttl: None,
    };
    let accepts = |v: Value| -> Result<bool, TemplateError> {
        let (rows, _) = vibe_template::parse_version_page(&section, Some(&v.to_string()))
            .map_err(|e| bad(e.to_string()))?;
        Ok(rows.iter().any(|r| wanted.contains(&r.version)))
    };
    let parse = |s: &str| serde_json::from_str::<Value>(s).map_err(|e| bad(e.to_string()));
    let mut doc = parse(&upstream.document)?;
    match source {
        VersionSource::Json {
            select,
            version_field,
            strip_prefix,
            ..
        } => {
            return filtered_version_list(
                upstream,
                select,
                version_field,
                strip_prefix.as_deref(),
                keep,
            );
        }
        VersionSource::List { .. } => {
            return Err(bad(
                "inline version lists have no external snapshot document".into(),
            ));
        }
        VersionSource::Npm { .. } => {
            let versions = doc["versions"]
                .as_object_mut()
                .ok_or_else(|| bad("missing npm versions object".into()))?;
            versions.retain(|v, _| semver::Version::parse(v).is_ok_and(|v| wanted.contains(&v)));
            for (v, row) in versions.iter_mut() {
                let obj = row
                    .as_object_mut()
                    .ok_or_else(|| bad(format!("invalid npm version {v}")))?;
                obj.retain(|k, _| {
                    k != "vibe_sha256"
                        && !k.starts_with("sha256_")
                        && k != "bundle_sha256"
                        && !k.starts_with("bundle_sha256_")
                });
                if let Some(d) = npm_digests.and_then(|m| m.get(v)) {
                    if let Some(h) = &d.root {
                        obj.insert("vibe_sha256".into(), json!(h));
                    }
                    for (k, v) in &d.bundles {
                        obj.insert(k.clone(), json!(v));
                    }
                    for (p, h) in &d.platforms {
                        obj.insert(field(p), json!(h));
                    }
                }
            }
            let kept: BTreeSet<_> = versions.keys().cloned().collect();
            if let Some(tags) = doc.get_mut("dist-tags").and_then(Value::as_object_mut) {
                tags.retain(|_, v| v.as_str().is_some_and(|s| kept.contains(s)));
            }
        }
        VersionSource::Pypi { .. } => {
            if let Some(releases) = doc.get_mut("releases").and_then(Value::as_object_mut) {
                let old = std::mem::take(releases);
                for (v, files) in old {
                    if accepts(json!({"releases":{(&v):&files}}))? {
                        releases.insert(v, files);
                    }
                }
            } else {
                let files = doc["files"]
                    .as_array_mut()
                    .ok_or_else(|| bad("missing PyPI files array".into()))?;
                let old = std::mem::take(files);
                for file in old {
                    if accepts(json!({"files":[&file]}))? {
                        files.push(file);
                    }
                }
            }
        }
        VersionSource::GithubReleases { .. } => {
            let mut all = Vec::new();
            for body in upstream.page_documents() {
                let page = parse(body)?;
                for row in page
                    .as_array()
                    .ok_or_else(|| bad("expected GitHub release array".into()))?
                {
                    if accepts(json!([row]))? {
                        all.push(row.clone());
                    }
                }
            }
            doc = Value::Array(all);
        }
    }
    let mut result = CachedVersionList::of(&upstream.source_url, doc.to_string(), 0);
    result.fetched_at.clone_from(&upstream.fetched_at);
    Ok(result)
}
