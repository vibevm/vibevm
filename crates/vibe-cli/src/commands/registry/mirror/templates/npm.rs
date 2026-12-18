use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use std::io::Read;
use vibe_core::progress::{
    Progress,
    transfer::{self, Destination, Purpose, TransferRecord},
};
use vibe_core::{
    manifest::VersionSource,
    remap::{Artifact, ArtifactKind},
};
use vibe_registry::templates::{CachedVersionList, local_file};

type Hashes = BTreeMap<String, NpmVersionDigests>;
pub(super) fn previous(
    template: &ActiveTemplate,
    old: Option<&CachedVersionList>,
) -> Result<Hashes> {
    match old {
        Some(c) if matches!(template.section.versions, VersionSource::Npm { .. }) => {
            Ok(snapshot::frozen_npm_digests(
                &template.section.versions,
                &serde_json::from_str(&c.document)?,
            ))
        }
        _ => Ok(Hashes::new()),
    }
}
pub(super) fn merge(hashes: &mut Hashes, v: &semver::Version, d: NpmVersionDigests) -> Result<()> {
    let old = hashes.entry(v.to_string()).or_default();
    if let Some(h) = d.root {
        if old.root.as_ref().is_some_and(|prev| prev != &h) {
            bail!("digest_mismatch: frozen npm root changed for {v}");
        }
        old.root = Some(h);
    }
    for (k, h) in d.bundles {
        if old
            .bundles
            .insert(k.clone(), h.clone())
            .is_some_and(|v| v != h)
        {
            bail!("digest_mismatch: frozen npm bundle {k} changed for {v}");
        }
    }
    for (k, h) in d.platforms {
        if old
            .platforms
            .insert(k.clone(), h.clone())
            .is_some_and(|prev| prev != h)
        {
            bail!("digest_mismatch: frozen npm child {k} changed for {v}");
        }
    }
    Ok(())
}
pub(super) fn verify_sri_sha512(bytes: &[u8], integrity: &str) -> Result<String> {
    let actual = Sha512::digest(bytes);
    let mut matched = false;
    for encoded in integrity
        .split_ascii_whitespace()
        .filter_map(|s| s.strip_prefix("sha512-"))
    {
        let digest = STANDARD
            .decode(encoded)
            .context("malformed npm sha512 SRI")?;
        if digest.len() != 64 {
            bail!("malformed npm sha512 SRI length");
        }
        matched |= actual[..] == digest;
    }
    if !matched {
        bail!("digest_mismatch: missing or mismatched npm sha512 SRI");
    }
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
pub(super) type Transport<'a> = (
    &'a vibe_package_source::OperationHttpClient,
    bool,
    &'a Progress,
);

pub(super) struct Reader<'a> {
    client: &'a vibe_package_source::OperationHttpClient,
    offline: bool,
    progress: &'a Progress,
    coordinate: String,
}
impl Reader<'_> {
    pub(super) fn get(&self, url: &str, kind: ArtifactKind) -> Result<Vec<u8>> {
        let parsed = reqwest::Url::parse(url)?;
        if parsed.scheme() != "https"
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            bail!("npm source must be credential-free HTTPS");
        }
        let chosen = vibe_core::remap::active().choose_url(
            &Artifact::new(kind)
                .with_url(url)
                .with_package(&self.coordinate),
        )?;
        if let Some(path) = local_file(&chosen, url) {
            return Ok(std::fs::read(path)?);
        }
        if self.offline {
            bail!("offline: npm mirror needs uncached input");
        }
        let response = self
            .client
            .get_anonymous(&chosen, self.progress.cancellation())?;
        if !response.status().is_success() {
            bail!("npm fetch failed: HTTP {}", response.status());
        }
        read_body(
            self.progress,
            &self.coordinate,
            url,
            &chosen,
            response.content_length(),
            response,
        )
    }
    fn stage(&self, dist: &Value, expected: &str, scratch: &Path) -> Result<String> {
        let url = dist["tarball"]
            .as_str()
            .context("missing npm dist.tarball")?;
        if expected != url {
            bail!("npm tarball URL does not match selected input: {expected}");
        }
        let sri = dist["integrity"]
            .as_str()
            .context("missing npm dist.integrity (sha512 SRI required)")?;
        let bytes = self.get(url, ArtifactKind::AppInput)?;
        let hash = verify_sri_sha512(&bytes, sri)?;
        let dir = scratch.join("npm-verified");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(&hash), bytes)?;
        Ok(hash)
    }
}

pub(super) fn measure(
    template: &ActiveTemplate,
    row: &TemplateSelection,
    v: &semver::Version,
    upstream: Option<&CachedVersionList>,
    scratch: &Path,
    transport: Transport<'_>,
) -> Result<Option<NpmVersionDigests>> {
    let VersionSource::Npm {
        registry,
        package,
        platform_packages,
        ..
    } = &template.section.versions
    else {
        return Ok(None);
    };
    let registry = registry
        .as_deref()
        .unwrap_or("https://registry.npmjs.org")
        .trim_end_matches('/');
    if !template.template_toml.contains(registry)
        && ![
            "{meta.vibe_sha256}",
            "{meta.sha256",
            "{meta.tarball}",
            "{meta.bundle_sha256",
        ]
        .iter()
        .any(|s| template.template_toml.contains(s))
    {
        return Ok(None);
    }
    let doc: Value =
        serde_json::from_str(&upstream.context("missing npm version document")?.document)?;
    let version = v.to_string();
    let root = &doc["versions"][&version];
    let reader = Reader {
        client: transport.0,
        offline: transport.1,
        progress: transport.2,
        coordinate: row.package(),
    };
    let mut hashes = NpmVersionDigests::default();
    let mut used = false;
    let raw = template.template_toml.parse::<toml::Table>()?;
    for option in raw
        .get("installer_options")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let field = |k: &str| option.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let (platform, arch, id) = (field("platform"), field("arch"), field("id"));
        let selected = if row.installers.is_empty() {
            (row.platforms.is_empty() || row.platforms.iter().any(|p| p == platform))
                && (row.archs.is_empty() || row.archs.iter().any(|p| p == arch))
        } else {
            row.installers.iter().any(|i| i == id)
        };
        let key = format!("{platform}-{arch}");
        let child_key = format!("{{meta.sha256_{}}}", key.replace('-', "_"));
        for (source, digest) in inputs(option) {
            let field = format!("bundle_sha256_{}", key.replace('-', "_"));
            if digest == format!("{{meta.{field}}}") || digest == "{meta.bundle_sha256}" {
                if !selected || !row.payloads {
                    continue;
                }
                let binding = option
                    .get("npm_runtime")
                    .context("npm bundle requires runtime binding")?;
                if binding.get("bundle").and_then(|b| b.as_bool()) != Some(true) {
                    bail!("expected bundle=true");
                }
                let range = binding
                    .get("node_range")
                    .and_then(|v| v.as_str())
                    .context("missing node_range")?;
                let hash = super::npm_bundle::build(
                    &reader,
                    registry,
                    package,
                    v,
                    root,
                    (platform, arch),
                    range,
                    scratch,
                )?;
                let key = if digest == "{meta.bundle_sha256}" {
                    "bundle_sha256".into()
                } else {
                    field
                };
                if hashes
                    .bundles
                    .insert(key, hash.clone())
                    .is_some_and(|old| old != hash)
                {
                    bail!("conflicting npm bundle target hashes");
                }
                used = true;
                continue;
            }
            let url = source
                .replace("{version}", &version)
                .replace("{version_raw}", &version);
            let url = if url == "{meta.tarball}" {
                root["dist"]["tarball"]
                    .as_str()
                    .context("missing root npm tarball")?
            } else {
                &url
            };
            let root_hash = matches!(digest, "{meta.vibe_sha256}" | "{meta.sha256}");
            let child_hash = digest == child_key;
            if !(root_hash
                || child_hash
                || (selected && row.payloads && url.starts_with(&format!("{registry}/"))))
            {
                continue;
            }
            if root_hash || (!child_hash && root["dist"]["tarball"] == url) {
                let h = reader.stage(&root["dist"], url, scratch)?;
                check_literal(digest, &h)?;
                hashes.root = Some(h);
            } else {
                let child = platform_packages
                    .get(&key)
                    .context("npm artifact has no declared platform package")?;
                let spec = root["optionalDependencies"]
                    .get(child)
                    .or_else(|| root["dependencies"].get(child))
                    .and_then(Value::as_str)
                    .context("missing npm platform dependency")?;
                let child_version = semver::Version::parse(spec.trim_start_matches('='))
                    .context("npm platform dependency must resolve to an exact version")?;
                let meta: Value = serde_json::from_slice(&reader.get(
                    &format!("{registry}/{}/{child_version}", child.replace('/', "%2F")),
                    ArtifactKind::TemplateIndex,
                )?)?;
                if meta["name"] != *child || meta["version"] != child_version.to_string() {
                    bail!("unexpected npm child identity or version");
                }
                let h = reader.stage(&meta["dist"], url, scratch)?;
                check_literal(digest, &h)?;
                hashes.platforms.insert(key.clone(), h);
            }
            used = true;
        }
    }
    Ok(used.then_some(hashes))
}
fn check_literal(declared: &str, h: &str) -> Result<()> {
    if !declared.starts_with('{') && !declared.eq_ignore_ascii_case(h) {
        bail!("digest_mismatch: selected npm input disagrees with verified SHA-256");
    }
    Ok(())
}
fn inputs(t: &toml::Value) -> Vec<(&str, &str)> {
    fn collect<'a>(v: &'a toml::Value, out: &mut Vec<(&'a str, &'a str)>) {
        match v {
            toml::Value::Table(t) => {
                if let Some((url, d)) = t
                    .get("source")
                    .or_else(|| t.get("url"))
                    .and_then(|v| v.as_str())
                    .zip(t.get("sha256").and_then(|v| v.as_str()))
                {
                    out.push((url, d));
                }
                for v in t.values() {
                    collect(v, out);
                }
            }
            toml::Value::Array(a) => {
                for v in a {
                    collect(v, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    collect(t, &mut out);
    out
}

fn read_body(
    progress: &Progress,
    coordinate: &str,
    declared: &str,
    chosen: &str,
    total: Option<u64>,
    body: impl Read,
) -> Result<Vec<u8>> {
    let mut record = TransferRecord::http(Purpose::PackageSource, chosen, Destination::Work)
        .package(coordinate)
        .total(total);
    if chosen != declared {
        record = record.remapped_from(declared);
    }
    let task = progress.task_transferring(format!("npm  {coordinate}"), record.clone());
    let mut reader = transfer::begin(record, Some(&task)).reader(body);
    let mut bytes = Vec::new();
    if let Err(error) = reader.read_to_end(&mut bytes) {
        reader.fail("npm response read failed");
        return Err(error.into());
    }
    reader.finish();
    Ok(bytes)
}

#[test]
fn npm_body_counts_bytes_and_redacts_both_urls() {
    use transfer::{Outcome, Precision, TransferJournal, Transfers};
    let home = tempfile::tempdir().unwrap();
    let journal = TransferJournal::new(home.path());
    let progress = Progress::default().with_transfers(Some(Transfers::new(
        Some(journal.clone()),
        None,
        "registry mirror",
    )));
    let body = b"tarball";
    let bytes = read_body(
        &progress,
        "org.example/demo",
        "https://registry.example/demo.tgz?key=secret#frag",
        "https://user:pass@mirror.example/demo.tgz?token=secret#frag",
        None,
        &body[..],
    )
    .unwrap();
    assert_eq!(bytes, body);
    let entry = &journal.history()[0];
    assert_eq!(entry.outcome, Some(Outcome::Finished));
    assert_eq!(entry.record.precision, Precision::Counted);
    assert_eq!(entry.record.package.as_deref(), Some("org.example/demo"));
    assert_eq!(entry.record.url, "https://mirror.example/demo.tgz");
    assert_eq!(
        entry.record.remapped_from.as_deref(),
        Some("https://registry.example/demo.tgz")
    );
    assert_eq!(entry.bytes, body.len() as u64);
    assert_eq!(
        entry.series.iter().map(|bucket| bucket.bytes).sum::<u64>(),
        entry.bytes
    );
}
