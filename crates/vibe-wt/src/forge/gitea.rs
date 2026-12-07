use super::{Project, Route};
pub(super) fn route(p: &Project, n: u32) -> Route {
    let path = format!("repos/{}/pulls/{n}", p.repo);
    (
        Some("tea"),
        vec!["api".into(), "--login".into(), p.host(), format!("/{path}")],
        path,
        "GITEA_TOKEN",
        "application/json",
    )
}
