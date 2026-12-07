use super::{Project, Route};
pub(super) fn route(p: &Project, n: u32) -> Route {
    let org = p.repo.split('/').next().unwrap_or_default();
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
        String::new(),
        "",
        "application/json",
    )
}
