specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{SwitchOptions, branch_exists};
use crate::{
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
fn public_project(repo: &RepoContext) -> WtResult<Project> {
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
    let (kind, api) = match (url.host_str(), url.port()) {
        (Some("github.com"), None) => (Forge::GitHub, "https://api.github.com"),
        (Some("gitlab.com"), None) => (Forge::GitLab, "https://gitlab.com/api/v4"),
        (Some("gitverse.ru"), None) => (Forge::GitVerse, "https://api.gitverse.ru"),
        (Some("codeberg.org"), None) => (Forge::Gitea, "https://codeberg.org/api/v1"),
        (Some("dev.azure.com"), None) => (Forge::Azure, "https://dev.azure.com"),
        _ => return Err(invalid("bind this forge instance explicitly")),
    };
    Project::new(kind, &web, api).map_err(|_| invalid("invalid forge origin"))
}

pub(super) fn is_review(s: &str) -> bool {
    ["pr:", "mr:", "https://", "http://"]
        .iter()
        .any(|prefix| s.starts_with(prefix))
}

pub(super) fn resolve(
    repo: &RepoContext,
    opts: &SwitchOptions,
    rt: &SwitchRuntime<'_>,
) -> WtResult<SwitchOptions> {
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
    let owned;
    let provider = if let Some(p) = rt.provider {
        p
    } else {
        owned = public_project(repo)?;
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
            repo.git_checked(&repo.git_common_dir, &["update-ref", dst, &oid])?;
            verified = Some(oid);
            break;
        }
        Ok(())
    })();
    let cleanup = repo.git_checked(&repo.git_common_dir, &["update-ref", "-d", &tmp]);
    result?;
    cleanup?;
    let oid = verified.ok_or_else(|| invalid("no advertised review ref could be fetched"))?;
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
    Ok(SwitchOptions {
        target,
        create: !exists,
        base: Some(oid),
        ..opts.clone()
    })
}
