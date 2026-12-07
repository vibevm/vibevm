use super::{Project, Route};
pub(super) fn route(p: &Project, n: u32) -> Route {
    let path = format!("projects/{}/merge_requests/{n}", p.repo.replace('/', "%2F"));
    (
        Some("glab"),
        vec!["api".into(), "--hostname".into(), p.host(), path.clone()],
        path,
        "GITLAB_TOKEN",
        "application/json",
    )
}
