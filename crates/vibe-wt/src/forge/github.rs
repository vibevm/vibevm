use super::{Project, Route};
pub(super) fn route(p: &Project, n: u32) -> Route {
    let path = format!("repos/{}/pulls/{n}", p.repo);
    (
        Some("gh"),
        vec!["api".into(), "--hostname".into(), p.host(), path.clone()],
        path,
        "GITHUB_TOKEN",
        "application/vnd.github+json",
    )
}
