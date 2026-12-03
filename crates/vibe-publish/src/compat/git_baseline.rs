//! Select a predecessor by tag name and materialize only its advertised object.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use super::process::{run_git_controlled, run_remote_controlled};
use crate::{
    PublishError,
    compat::{Release, inventory},
};
use anyhow::{Context, Result, ensure};
use semver::Version;
use vibe_core::cancellation::CancellationToken;

pub(crate) fn git_baseline(
    url: &str,
    prefix: &str,
    candidate: &Release,
    token: &CancellationToken,
) -> Result<Option<Release>, PublishError> {
    select(url, prefix, candidate, token).map_err(|_| PublishError::AnchorBaselineUnavailable)
}

fn select(
    url: &str,
    prefix: &str,
    candidate: &Release,
    token: &CancellationToken,
) -> Result<Option<Release>> {
    let tmp = tempfile::tempdir()?;
    let cwd = tmp.path();
    let remote = |args: &[&str]| run_remote_controlled(cwd, args, url, token);
    let git = |args: &[&str]| run_git_controlled(cwd, args, token);
    let tags = remote(&["ls-remote", "--refs", "--tags", "--", url])?;
    let mut best = None;
    for row in std::str::from_utf8(&tags.stdout)?.lines() {
        let (oid, reference) = row.split_once('\t').context("incomplete tag record")?;
        ensure!(
            matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid object id"
        );
        let name = reference
            .strip_prefix("refs/tags/")
            .context("invalid tag ref")?;
        if let Some(version) = name
            .strip_prefix(prefix)
            .and_then(|v| Version::parse(v).ok())
            && version.cmp_precedence(&candidate.version).is_lt()
            && best.as_ref().is_none_or(|(v, _, _)| &version > v)
        {
            best = Some((version, reference, oid));
        }
    }
    let Some((version, reference, oid)) = best else {
        return Ok(None);
    };
    let format = if oid.len() == 64 { "sha256" } else { "sha1" };
    git(&["init", &format!("--object-format={format}")])?;
    let private = "refs/vibe/previous";
    remote(&[
        "fetch",
        "--depth=1",
        "--no-tags",
        "--no-write-fetch-head",
        "--",
        url,
        &format!("{reference}:{private}"),
    ])?;
    let fetched = git(&["rev-parse", "--verify", private])?;
    ensure!(
        std::str::from_utf8(&fetched.stdout)?.trim() == oid,
        "tag moved"
    );
    git(&[
        "checkout",
        "--detach",
        &format!("{private}^{{commit}}"),
        "--",
    ])?;
    let files = git(&["ls-files", "--stage", "-z"])?;
    ensure!(
        !files
            .stdout
            .split(|b| *b == 0)
            .any(|p| p.starts_with(b"160000 ")),
        "incomplete release with gitlinks"
    );
    let release = inventory(cwd)?;
    ensure!(
        release.version == version && release.coordinate == candidate.coordinate,
        "release identity mismatch"
    );
    Ok(Some(release))
}
