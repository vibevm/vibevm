use super::*;
use vibe_registry::GitError;

enum TagAnswer {
    Tags(Vec<String>),
    Unreachable,
}

struct FakeGit {
    expected_url: &'static str,
    answer: TagAnswer,
}

impl GitBackend for FakeGit {
    fn bootstrap(
        &self,
        _url: &str,
        _refname: &str,
        _dest: &Path,
    ) -> std::result::Result<(), GitError> {
        Ok(())
    }

    fn update(&self, _dest: &Path, _refname: &str) -> std::result::Result<(), GitError> {
        Ok(())
    }

    fn list_tags(&self, url: &str) -> std::result::Result<Vec<String>, GitError> {
        assert_eq!(url, self.expected_url);
        match &self.answer {
            TagAnswer::Tags(tags) => Ok(tags.clone()),
            TagAnswer::Unreachable => Err(GitError::NetworkUnreachable { url: url.into() }),
        }
    }

    fn fetch_file_at_ref(
        &self,
        url: &str,
        refname: &str,
        path: &str,
    ) -> std::result::Result<Vec<u8>, GitError> {
        Err(GitError::FileNotFoundInRef {
            url: url.into(),
            refname: refname.into(),
            path: path.into(),
        })
    }
}

fn tags(answer: TagAnswer) -> FakeGit {
    FakeGit {
        expected_url: "https://github.com/example/tool.git",
        answer,
    }
}

#[test]
fn github_purl_is_the_only_candidate_and_owns_current_version() {
    assert!(parse_github_upstream("pkg:cargo/tool@1.0.0").is_none());
    let parsed = parse_github_upstream("pkg:github/example/tool@v1.2.3")
        .unwrap()
        .unwrap();
    assert_eq!(parsed.repository, "https://github.com/example/tool.git");
    assert_eq!(parsed.current, semver::Version::new(1, 2, 3));

    for invalid in [
        "pkg:github/example/tool",
        "pkg:github/example/extra/tool@1.0.0",
        "pkg:github/example/tool@main",
        "pkg:github/example/to%2Fol@1.0.0",
    ] {
        assert!(
            parse_github_upstream(invalid).unwrap().is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn upstream_probe_uses_highest_stable_semver_tag() {
    let git = tags(TagAnswer::Tags(vec![
        "junk".into(),
        "v1.3.0-rc.1".into(),
        "1.2.4".into(),
        "v2.0.0".into(),
    ]));
    let probe = probe_github_upstream(&git, "pkg:github/example/tool@1.2.3").unwrap();
    assert_eq!(probe.current.as_deref(), Some("1.2.3"));
    assert_eq!(probe.latest.as_deref(), Some("2.0.0"));
    assert_eq!(probe.status, "update available");
    assert!(probe.detail.is_none());
}

#[test]
fn unreachable_upstream_is_unknown_not_up_to_date() {
    let git = tags(TagAnswer::Unreachable);
    let probe = probe_github_upstream(&git, "pkg:github/example/tool@1.2.3").unwrap();
    assert_eq!(probe.status, "unknown");
    assert!(probe.latest.is_none());
    assert!(probe.detail.as_deref().unwrap().contains("unable to reach"));
}

#[test]
fn package_and_upstream_statuses_are_distinct_in_json() {
    let entry = OutdatedEntry {
        group: "org.example".into(),
        name: "bridge".into(),
        installed: "1.0.0".into(),
        latest: Some("1.0.0".into()),
        status: "up to date",
        upstream: Some(UpstreamEntry {
            purl: "pkg:github/example/tool@1.2.3".into(),
            repository: Some("https://github.com/example/tool.git".into()),
            current: Some("1.2.3".into()),
            latest: Some("2.0.0".into()),
            status: "update available",
            detail: None,
        }),
    };
    let value = serde_json::to_value(entry).unwrap();
    assert_eq!(value["status"], "up to date");
    assert_eq!(value["upstream"]["status"], "update available");
}
