#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{SwitchOptions, branch_exists};
use crate::{
    WtEnv,
    display::DisplayPolicy,
    error::{WtError, WtResult},
    forge::{CliTransport, Forge, ForgeProvider, HttpTransport, Project},
    git::RepoContext,
};

/// Invocation capabilities. A host binding must describe the repository's `origin`;
/// absent a binding, only well-known public HTTPS forge origins are recognized.
/// ```
/// use vibe_wt::ops_switch::SwitchRuntime;
/// let r = SwitchRuntime { offline: true, ..Default::default() };
/// assert!(r.offline);
/// ```
pub struct SwitchRuntime<'a> {
    pub offline: bool,
    pub display: DisplayPolicy,
    pub provider: Option<&'a dyn ForgeProvider>,
    pub http: Option<&'a dyn HttpTransport>,
    pub cli: Option<&'a dyn CliTransport>,
}
impl Default for SwitchRuntime<'_> {
    fn default() -> Self {
        Self {
            offline: false,
            display: DisplayPolicy::Quiet,
            provider: None,
            http: None,
            cli: None,
        }
    }
}
fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "review target".into(),
        reason: reason.into(),
    }
}
pub(crate) fn bound_project(repo: &RepoContext, env: &WtEnv) -> WtResult<Project> {
    let raw = repo
        .git_checked(&repo.git_common_dir, &["remote", "get-url", "origin"])
        .map_err(|_| invalid("configure a trusted forge origin first"))?;
    let web = raw.trim_end_matches('/').trim_end_matches(".git");
    let web = if let Some((host, path)) = web.strip_prefix("git@").and_then(|s| s.split_once(':')) {
        format!("https://{host}/{path}")
    } else {
        web.to_owned()
    };
    let url = url::Url::parse(&web).map_err(|_| invalid("bind this forge instance explicitly"))?;
    let web = if url.scheme() == "ssh" && url.username() == "git" && url.password().is_none() {
        format!(
            "https://{}{}",
            url.host_str().ok_or_else(|| invalid("missing host"))?,
            &url[url::Position::BeforePath..]
        )
    } else {
        web
    };
    let url = url::Url::parse(&web).map_err(|_| invalid("invalid forge origin"))?;
    let authority = &url[url::Position::BeforeHost..url::Position::AfterPort];
    if let Some(project) = crate::forge::registered::remote(env, &web)
        .map_err(|_| invalid("invalid host integration"))?
    {
        return Ok(project);
    }
    for binding in crate::config::load_trusted_user_forges(env)? {
        let host = binding.host.to_ascii_lowercase();
        let b_auth = host.strip_suffix(":443").unwrap_or(&host);
        if b_auth == authority {
            let kind = binding.kind.into_forge();
            let suffix = match kind {
                Forge::GitHub => "/api/v3",
                Forge::GitLab => "/api/v4",
                Forge::Gitea => "/api/v1",
                _ => "",
            };
            let api = binding
                .api_url
                .unwrap_or_else(|| format!("https://{b_auth}{suffix}"));
            return Project::new(kind, &web, &api).map_err(|_| invalid("invalid forge binding"));
        }
    }
    let (kind, api) = match (url.host_str(), url.port()) {
        (Some("github.com"), None) => (Forge::GitHub, "https://api.github.com"),
        (Some("gitlab.com"), None) => (Forge::GitLab, "https://gitlab.com/api/v4"),
        (Some("gitverse.ru"), None) => (Forge::GitVerse, "https://api.gitverse.ru"),
        (Some("codeberg.org"), None) => (Forge::Gitea, "https://codeberg.org/api/v1"),
        (Some("dev.azure.com"), None) => (Forge::Azure, "https://dev.azure.com"),
        _ => {
            return Err(invalid(&format!(
                "unsupported or unbound forge host `{authority}`; add a trusted [[forges]] entry in ~/.config/vwt/config.toml"
            )));
        }
    };
    Project::new(kind, &web, api).map_err(|_| invalid("invalid forge origin"))
}

pub(crate) fn is_review(s: &str) -> bool {
    ["pr:", "mr:", "https://", "http://"]
        .iter()
        .any(|prefix| s.starts_with(prefix))
}

struct TempRefGuard<'a>(&'a RepoContext, String);
impl Drop for TempRefGuard<'_> {
    fn drop(&mut self) {
        let _ = self
            .0
            .git_checked(&self.0.git_common_dir, &["update-ref", "-d", &self.1]);
    }
}
pub(super) struct VerifiedReview<'a> {
    pub options: SwitchOptions,
    pub number: u32,
    pub oid: String,
    dst: String,
    guard: TempRefGuard<'a>,
}
impl VerifiedReview<'_> {
    pub(super) fn publish_tracking_ref(&self) -> WtResult<()> {
        let repo = self.guard.0;
        repo.git_checked(&repo.git_common_dir, &["update-ref", &self.dst, &self.oid])?;
        Ok(())
    }
}
pub(super) fn fetch_verified_review<'a>(
    repo: &'a RepoContext,
    env: &WtEnv,
    opts: &SwitchOptions,
    rt: &SwitchRuntime<'_>,
) -> WtResult<VerifiedReview<'a>> {
    if rt.offline {
        return Err(invalid(
            "review lookup requires network; omit --offline or switch to an existing local branch",
        ));
    }
    if opts.base.is_some() {
        return Err(invalid(
            "omit --base: the verified review head supplies the base",
        ));
    }
    if rt.http.is_none() {
        return Err(invalid("vibe-net transport unavailable for review lookup"));
    }
    let owned;
    let provider = if let Some(p) = rt.provider {
        p
    } else {
        owned = bound_project(repo, env)?;
        &owned
    };
    let n = provider.parse(opts.target.trim()).ok_or_else(|| {
        invalid("use a positive review number or an exact URL for the bound project")
    })?;
    let review = provider.resolve(n, false, rt.cli, rt.http).map_err(|e| {
        invalid(&format!(
            "forge resolution failed ({e:?}); verify project binding and provider access"
        ))
    })?;
    let plan = review
        .fetch_plan("origin")
        .map_err(|_| invalid("invalid fetch plan"))?;
    // Fetch into a unique, private ref. Neither FETCH_HEAD nor a shared tracking
    // ref is a stable per-invocation source for verification or checkout.
    let scratch = tempfile::Builder::new()
        .prefix("vwt-review-")
        .tempdir_in(&repo.git_common_dir)
        .map_err(|e| WtError::io(&repo.git_common_dir, e))?;
    let id = scratch
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("cannot allocate temporary ref"))?;
    let tmp = format!("refs/vwt/fetch/{id}");
    let guard = TempRefGuard(repo, tmp.clone());
    let mut verified = None;
    let result = (|| {
        for (src, spec) in plan {
            let (source_ref, dst) = spec
                .split_once(':')
                .ok_or_else(|| invalid("invalid review refspec"))?;
            let remote_ref = format!("{source_ref}:{tmp}");
            let out = crate::git::run_git_with_timeout(
                &repo.git_common_dir,
                &[
                    "-c",
                    "fetch.writeCommitGraph=false",
                    "fetch",
                    "--no-write-fetch-head",
                    "--no-tags",
                    "--no-recurse-submodules",
                    "--refmap=",
                    "--",
                    &src,
                    &remote_ref,
                ],
                std::time::Duration::from_secs(60),
                &[("LC_ALL", std::ffi::OsStr::new("C"))],
                None,
            )
            .map_err(|_| invalid("fetch failed or timed out"))?;
            if !out.success {
                if String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .any(|l| l == format!("fatal: couldn't find remote ref {source_ref}"))
                {
                    continue;
                }
                return Err(invalid("fetch failed; verify repository access"));
            }
            let oid = repo.git_checked(
                &repo.git_common_dir,
                &["rev-parse", "--verify", &format!("{tmp}^{{commit}}")],
            )?;
            if !review.matches_oid(&oid) {
                return Err(invalid("review head changed; retry before checkout"));
            }

            verified = Some((oid, dst.to_owned()));
            break;
        }
        Ok(())
    })();

    result?;

    let (oid, dst) =
        verified.ok_or_else(|| invalid("no advertised review ref could be fetched"))?;
    let target = format!("pr/{n}");
    let exists = branch_exists(repo, &target)?;
    if exists
        && repo.git_checked(
            &repo.git_common_dir,
            &["rev-parse", "--verify", &format!("refs/heads/{target}")],
        )? != oid
    {
        return Err(invalid(
            "local review branch differs from verified head; rename it before retrying",
        ));
    }
    let out = SwitchOptions {
        target,
        create: !exists,
        base: Some(oid.clone()),
        ..opts.clone()
    };
    Ok(VerifiedReview {
        options: out,
        number: n,
        oid,
        dst,
        guard,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ResolvedConfig;
    use crate::env::SecretToken;
    use crate::forge::{ForgeError, Reply};
    use std::{fs, process::Command};
    const BIND: &str = r#"[[forges]]
host = "git.corp.example"
kind = "gitlab""#;
    const HTTPS: &str = "https://git.corp.example/platform/core.git";
    fn fixture(origin: &str) -> (tempfile::TempDir, RepoContext, WtEnv) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        let mut git = Command::new("git");
        assert!(
            git.args(["init", "-q"])
                .arg(&root)
                .status()
                .unwrap()
                .success()
        );
        let repo = RepoContext::discover(&root).unwrap();
        repo.git_checked(&root, &["remote", "add", "origin", origin])
            .unwrap();
        let mut env = WtEnv::empty();
        let path = d.path().join("config.toml");
        fs::write(&path, BIND).unwrap();
        env.config_path = Some(path);
        (d, repo, env)
    }
    struct GitLab;
    impl HttpTransport for GitLab {
        fn get(&self, u: &url::Url, _: &str, t: Option<&SecretToken>) -> Result<Reply, ForgeError> {
            assert_eq!(
                u.as_str(),
                "https://git.corp.example/api/v4/projects/platform%2Fcore/merge_requests/9"
            );
            assert!(t.unwrap().expose() == "SYNTH_GL_TOKEN_9");
            let body =
                br#"{"sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","source_branch":"main"}"#;
            Ok(Reply {
                status: 200,
                location: None,
                body: body.to_vec(),
            })
        }
    }
    #[test]
    fn bound_project_resolves_trusted_user_gitlab_and_strips_ssh_port() {
        if std::env::var_os("VWT_TEST_GL_CHILD").is_none() {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact","ops_switch::review::tests::bound_project_resolves_trusted_user_gitlab_and_strips_ssh_port"]);
            cmd.env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("VWT_TEST_GL_CHILD", "1")
                .env("GITLAB_TOKEN", "SYNTH_GL_TOKEN_9");
            assert!(cmd.status().unwrap().success());
            return;
        }
        for origin in [HTTPS, "ssh://git@git.corp.example:2222/platform/core.git"] {
            let (_d, r, e) = fixture(origin);
            let p = bound_project(&r, &e).unwrap();
            p.resolve(p.parse("mr:9").unwrap(), false, None, Some(&GitLab))
                .unwrap();
        }
    }
    #[test]
    fn bound_project_ignores_repo_forges_and_malformed_repo_layers_load() {
        let (_d, r, _) = fixture(HTTPS);
        let root = &r.repo_root;
        fs::write(root.join(".vwt.toml"), BIND).unwrap();
        fs::write(root.join(".vwt.local.toml"), "forges = 123").unwrap();
        let e = WtEnv::empty();
        ResolvedConfig::load(&r, Some(root), &e, &Default::default()).unwrap();
        let error = bound_project(&r, &e).err().unwrap().to_string();
        assert!(error.contains("unbound forge host `git.corp.example`"));
    }
    #[test]
    fn bound_project_rejects_unmatched_https_port() {
        let (_d, r, e) = fixture("https://git.corp.example:8443/platform/core.git");
        let error = bound_project(&r, &e).err().unwrap().to_string();
        assert!(error.contains("unsupported or unbound forge host `git.corp.example:8443`"));
    }
}
