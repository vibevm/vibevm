#![deny(unsafe_code)]
use super::*;
use vibe_wt::{
    WtEnv,
    forge::{Forge, auth},
    git::RepoContext,
};

pub(super) fn seed(kind: &str, key: &str, title: &str) -> String {
    let slug = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    let mut branch = format!("{kind}/{}", key.to_ascii_lowercase());
    for c in std::iter::once('-').chain(slug.chars()) {
        if branch.len() + c.len_utf8() > 120 {
            break;
        }
        branch.push(c);
    }
    branch.trim_end_matches('-').into()
}

impl Row {
    pub(super) fn caption(&self) -> String {
        match &self.forge {
            Some(item) => format!(
                "{}:{} {}",
                if self.tracker.pr { "pr" } else { "task" },
                item.key,
                self.task.title
            ),
            None => format!("#{} {}", self.task.item, self.task.title),
        }
    }
    // Never use a path supplied by a forge. Bind the branch to the current
    // repository's origin and select only a registered local checkout.
    pub(super) fn attached(&self, root: &Path) -> Option<PathBuf> {
        let item = self.forge.as_ref()?;
        let repo = RepoContext::discover(root).ok()?;
        let project = auth::bound(&repo, &WtEnv::from_process(), Some("origin")).ok()?;
        let source = match project.kind() {
            Forge::GitHub => "github",
            Forge::GitLab => "gitlab",
            Forge::GitVerse => "gitverse",
            Forge::Gitea => "gitea",
            Forge::Azure => "azure",
        };
        let identity = format!("{}/{}", project.host(), project.slug());
        if !(self.source == source
            || matches!(
                (source, self.source.as_str()),
                ("azure", "azure-devops") | ("gitea", "forgejo")
            ))
            || (self.tracker.repo != identity && self.tracker.repo != project.slug())
        {
            return None;
        }
        let inventory = repo
            .git_checked(root, &["worktree", "list", "--porcelain", "-z"])
            .ok()?;
        let mut path = None;
        for field in inventory.split('\0') {
            if let Some(dir) = field.strip_prefix("worktree ") {
                path = Some(PathBuf::from(dir));
            }
            if let Some(branch) = field.strip_prefix("branch refs/heads/")
                && (branch == self.branch
                    || branch == item.head
                    || branch == self.branch.split('-').next().unwrap_or_default()
                        && !item.key.contains('-'))
            {
                return path.filter(|p| p.is_absolute());
            }
        }
        None
    }
}

pub(super) fn jump(app: &mut WorkspaceApp, path: PathBuf) -> Control<AppEvent> {
    if path.is_dir() {
        if let Some(agent) = app.roster.snapshot.rows.iter().find(|r| {
            !r.ended && r.owner.local && Path::new(&r.owner.workspace.worktree_id) == path
        }) {
            return app.focus_agent(agent.owner.id.clone(), false);
        }
        if app.navigate(
            Screen::Files,
            NavIntent::OpenFiles {
                left: path,
                right: None,
            },
        ) {
            app.roster.tasks_active = false;
            return Control::Changed;
        }
    }
    app.roster.tasks.notice = app
        .lang
        .tr(
            "Cannot open attached worktree",
            "Не удалось открыть связанное дерево",
        )
        .into();
    Control::Changed
}
