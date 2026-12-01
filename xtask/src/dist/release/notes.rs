//! Release notes from the changelog at the selected commit.
use std::path::Path;

use anyhow::{Context, Result, bail};
use semver::Version;
use vibe_publish::release_manifest::DISTRIBUTION_AGGREGATE_MANIFEST_FILENAME;

const GITHUB_RELEASE_BODY_MAX_CHARS: usize = 125_000;

pub(super) fn read_changelog(repo_root: &Path, commit: &str) -> Result<String> {
    String::from_utf8(crate::dist::snapshot::read_commit_file(
        repo_root,
        commit,
        "CHANGELOG.md",
    )?)
    .context("CHANGELOG.md at the release commit is not UTF-8")
}

pub(super) fn release_body(version: &Version, changelog: &str) -> Result<String> {
    let Some(section) = crate::dist::changelog::section(changelog, &version.to_string()) else {
        bail!(
            "dist prepare: CHANGELOG.md has no `## [{version}]` section; date the [Unreleased] section as {version} before preparing"
        );
    };
    let footer = format!(
        "\n\nMutable vibevm {version} distribution. Verify downloads through `{DISTRIBUTION_AGGREGATE_MANIFEST_FILENAME}`."
    );
    let footer_len = footer.chars().count();
    if section.chars().count() + footer_len <= GITHUB_RELEASE_BODY_MAX_CHARS {
        return Ok(format!("{section}{footer}"));
    }
    let link = format!(
        "\n\n… truncated; full notes: https://github.com/vibevm/vibevm/blob/v{version}/CHANGELOG.md"
    );
    let keep = GITHUB_RELEASE_BODY_MAX_CHARS
        .checked_sub(footer_len + link.chars().count())
        .context("release version leaves no room for the notes link and verification notice")?;
    let prefix: String = section.chars().take(keep).collect();
    Ok(format!("{prefix}{link}{footer}"))
}
