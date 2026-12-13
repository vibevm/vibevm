use super::{Project, Route};
pub(super) fn route(p: &Project, n: u32) -> Route {
    let parts: Vec<_> = p.repo.split('/').collect();
    let (org, project, repo) = (parts[0], parts[1], parts[3]);
    (
        Some("az"),
        [
            "repos",
            "pr",
            "show",
            "--id",
            &n.to_string(),
            "--organization",
            &format!("{}/{org}", p.web.origin().ascii_serialization()),
            "--output",
            "json",
            "--only-show-errors",
        ]
        .map(str::to_owned)
        .into(),
        format!("{org}/{project}/_apis/git/repositories/{repo}/pullRequests/{n}?api-version=7.1"),
        "AZURE_DEVOPS_EXT_PAT",
        "application/json",
    )
}
