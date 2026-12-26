#![deny(unsafe_code)]
//! Read-only checkout observations. Call on a background thread, never from paint.
use super::{
    Forge, ForgeError as E,
    auth::{self, Identity},
    ci::{Check, Detail, Rollup},
    circuit::{Client, Credentials, Method},
    gitlab,
    workflow::State,
};
use crate::{
    cache::{Cache, now, observations::ReviewObservation as Review},
    family::{FamilyStore, PullRequestObservation, record_cached_pr_observation},
};
use serde_json::Value;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

// Resolve effective Git URLs and trusted bindings afresh, including worktree overrides.
// Scope cached observations to the config revision and both sides of a fork.
fn target(
    repo: &crate::git::RepoContext,
    root: &Path,
    env: &crate::WtEnv,
) -> Result<(super::Project, String, String), E> {
    let config = repo.git_common_dir.join("config");
    let mut stamp = DefaultHasher::new();
    std::fs::metadata(&config)
        .and_then(|m| m.modified())
        .map_err(|_| E::Unavailable)?
        .hash(&mut stamp);
    std::fs::read(config)
        .map_err(|_| E::Unavailable)?
        .hash(&mut stamp);
    let read = |name| {
        repo.git_checked(root, &["remote", "get-url", name])
            .ok()
            .and_then(|raw| auth::remote(&raw, env).ok())
            .filter(|p| matches!(p.kind(), Forge::GitHub | Forge::GitLab))
    };
    let origin = read("origin");
    let (project, origin) = match read("upstream") {
        Some(p) => (p, origin),
        None => (origin.ok_or(E::NotFound)?, None),
    };
    let source = origin
        .as_ref()
        .filter(|o| {
            o.kind() == project.kind()
                && o.host() == project.host()
                && o.api_url() == project.api_url()
        })
        .unwrap_or(&project)
        .slug()
        .to_owned();
    (project.host(), project.slug(), project.api_url(), &source).hash(&mut stamp);
    Ok((project, source, format!("{:x}", stamp.finish())))
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub repository: String,
    pub branch: String,
    pub head: String,
    pub mr: bool,
    pub cached_age: Option<u64>,
    pub review: Review,
    pub details: Vec<Detail>,
}
// The workspace has no named sign-in store. A binding must not silently
// inherit ambient credentials, even when it differs only in case.
fn workspace_identity(
    project: &super::Project,
    env: &crate::WtEnv,
    token: bool,
) -> Result<Identity, E> {
    let bindings = auth::bindings(env)?;
    let repository = format!("{}/{}", project.host(), project.slug());
    if bindings
        .iter()
        .any(|b| b.repo.eq_ignore_ascii_case(&repository))
    {
        return Err(E::ChooseAccount);
    }
    let account = auth::Account {
        host: project.host(),
        name: if token { "environment" } else { "anonymous" }.into(),
        login: String::new(),
        method: auth::Method::Token,
        scopes: vec![],
        available: true,
    };
    project.select("workspace", &bindings, &[account])
}

/// Local-only proposal. Neither a background refresh nor this preview writes refs or submits reviews.
pub struct Proposal {
    pub form: super::preferences::Composer,
    pub commit_recipe: Result<Option<super::drafts::Prepared>, super::drafts::Error>,
    pub recipe: Result<Option<super::drafts::Prepared>, super::drafts::Error>,
    pub on_success: super::preferences::Destination,
    pub base: String,
    pub update: Option<Vec<String>>,
    pub sync: crate::repo_settings::SyncAction,
}
impl Proposal {
    pub fn summary(&self, ru: bool) -> String {
        let label = |yes| match (ru, yes) {
            (true, true) => "да",
            (true, false) => "нет",
            (false, true) => "yes",
            _ => "no",
        };
        let sync = match self.sync {
            crate::repo_settings::SyncAction::Skip => label(false),
            crate::repo_settings::SyncAction::Prompt => {
                if ru {
                    "спросить"
                } else {
                    "ask"
                }
            }
            crate::repo_settings::SyncAction::FastForwardOnly => "ff-only",
        };
        let draft = label(self.form.draft);
        let template = label(!self.form.body.is_empty());
        let recipe = label(matches!(self.recipe, Ok(Some(_))));
        let open = label(self.on_success == super::preferences::Destination::Review);
        let update = label(self.update.is_some());
        let mut summary = if ru {
            format!(
                "Просмотр · черновик: {draft} · шаблон: {template} · ИИ: {recipe} · открыть: {open}\nОбновить {}: {update} · синхронизация: {sync}",
                self.base
            )
        } else {
            format!(
                "Preview · draft: {draft} · template: {template} · AI: {recipe} · open after create: {open}\nUpdate {}: {update} · fork sync: {sync}",
                self.base
            )
        };
        for (kind, draft, review) in [
            ("PR", &self.recipe, true),
            (
                if ru { "Коммит" } else { "Commit" },
                &self.commit_recipe,
                false,
            ),
        ] {
            if let Ok(Some(draft)) = draft {
                // Show a local prompt excerpt, never insert it into the editable form.
                let (title, _) = super::drafts::clean(&draft.prompt, review);
                let line = format!("{kind} [{}]: {title}", draft.model);
                summary.push_str("\n");
                summary.extend(line.chars().filter(|c| !c.is_control()).take(120));
            }
        }
        summary
    }
}
pub fn proposal(
    root: &Path,
    prefs: &super::preferences::GitPreferences,
    review_base: Option<&str>,
) -> Result<Proposal, E> {
    let repo = crate::git::RepoContext::discover(root).map_err(|_| E::NotFound)?;
    let env = crate::WtEnv::from_process();
    let (project, source, _) = target(&repo, root, &env)?;
    let fork = source != project.slug();
    let git = |args: &[&str]| repo.git_checked(root, args).ok();
    let branch = git(&["symbolic-ref", "--short", "HEAD"]).ok_or(E::NotFound)?;
    let base = match review_base {
        Some(b) => b.to_owned(),
        None => {
            repo.default_branch_with_offline(true)
                .map_err(|_| E::NotFound)?
                .branch
        }
    };
    crate::git::validate_branch_name(&base).map_err(|_| E::Invalid)?;
    let oid =
        |reference: String| git(&["rev-parse", "--verify", &format!("{reference}^{{commit}}")]);
    let remote = if git(&["remote", "get-url", "upstream"])
        .and_then(|u| auth::remote(&u, &env).ok())
        .is_some_and(|p| p.api_url() == project.api_url() && p.slug() == project.slug())
    {
        "upstream"
    } else {
        "origin"
    };
    let new = oid(format!("refs/remotes/{remote}/{base}"));
    let ancestor = |old: &str, new: &str| {
        old != new && git(&["merge-base", "--is-ancestor", old, new]).is_some()
    };
    let update = oid(format!("refs/heads/{base}"))
        .zip(new.as_ref())
        .and_then(|(old, new)| {
            let checked = repo
                .list_worktrees()
                .ok()?
                .iter()
                .any(|w| w.branch.as_deref() == Some(&base));
            prefs.base_update(&base, &old, new, ancestor(&old, new), checked)
        });
    let clean = fork
        && oid(format!("refs/remotes/origin/{base}"))
            .zip(new)
            .is_some_and(|(old, new)| ancestor(&old, &new))
        && git(&["status", "--porcelain"]).is_some_and(|s| s.is_empty());
    let sync = crate::repo_settings::Settings::for_checkout(&env, &repo.repo_root)
        .map_err(|_| E::Invalid)?
        .fork_sync(fork, clean);
    let mut form = super::preferences::Composer::default();
    let template = if project.kind() == Forge::GitLab {
        ".gitlab/merge_request_templates/Default.md"
    } else {
        ".github/pull_request_template.md"
    };
    prefs.open(&mut form, true, Some((&repo.repo_root, template)), || None);
    let recipe = prefs.preview_recipe(&repo, root, &branch, &base, true);
    let commit_recipe = prefs.preview_recipe(&repo, root, &branch, &base, false);
    Ok(Proposal {
        form,
        recipe,
        commit_recipe,
        on_success: prefs.after_submit(true),
        base,
        update,
        sync,
    })
}
struct Token(crate::env::SecretToken);
impl Credentials for Token {
    fn resolve(&self, _: &Identity) -> Result<&str, E> {
        Ok(self.0.expose())
    }
}
/// Emit a cached seed first, then replace it with a live result (including absence).
pub fn refresh(
    root: &Path,
    offline: bool,
    http: &dyn super::HttpTransport,
    mut emit: impl FnMut(Option<Snapshot>),
) -> Result<(), E> {
    let repo = crate::git::RepoContext::discover(root).map_err(|_| E::NotFound)?;
    let git = |args: &[&str]| repo.git_checked(root, args).map_err(|_| E::NotFound);
    let branch = git(&["symbolic-ref", "--short", "HEAD"])?;
    let head = git(&["rev-parse", "HEAD"])?;
    let mut env = crate::WtEnv::from_process();
    env.repo_root_hint = Some(repo.repo_root.clone());
    let (project, source, stamp) = match target(&repo, root, &env) {
        Ok(t) => t,
        Err(e) => {
            emit(None);
            return Err(e);
        }
    };
    let mr = match project.kind() {
        Forge::GitLab => true,
        Forge::GitHub => false,
        _ => return Err(E::Unavailable),
    };
    let repository = format!("{}/{}", project.host(), project.slug());
    let snapshot = |review, cached_age, details| Snapshot {
        details,
        repository: repository.clone(),
        branch: branch.clone(),
        head: head.clone(),
        mr,
        cached_age,
        review,
    };
    let cache = Cache::new(&repo.git_common_dir);
    let cache_key = format!("{repository}@{stamp}");
    if let Some((review, age)) = cache.review(&cache_key, &branch, now(), 600) {
        emit(Some(snapshot(review, Some(age), vec![])))
    } else {
        emit(None);
    }
    if offline || env.offline {
        return Ok(());
    }
    // Never forward public-host environment credentials to a custom API or account binding.
    let token = match (project.host().as_str(), project.api_url().as_str()) {
        ("github.com", "https://api.github.com/") => super::resolve_forge_token("GITHUB_TOKEN"),
        ("gitlab.com", "https://gitlab.com/api/v4") => super::resolve_forge_token("GITLAB_TOKEN"),
        _ => None,
    }
    .map(Token);
    let identity = workspace_identity(&project, &env, token.is_some())?;
    let mut client = Client {
        project: &project,
        identity: &identity,
        credentials: token.as_ref().map(|t| t as &dyn Credentials),
        http,
        circuit: &mut Default::default(),
        now: now(),
    };
    let mut details = vec![];
    let review = if mr {
        lab(&mut client, &branch, &head, &source, &mut details)?
    } else {
        hub(
            &mut client,
            &branch,
            &head,
            &source,
            &mut details,
            &super::preferences::GitPreferences::for_checkout(&env, &repo.repo_root)
                .map_err(|_| E::Invalid)?,
        )?
    };
    if !matches!(target(&repo,root,&env), Ok((_,_,s)) if s==stamp)
        || git(&["rev-parse", "HEAD"])? != head
        || git(&["symbolic-ref", "--short", "HEAD"])? != branch
    {
        emit(None);
        return Err(E::Conflict);
    }
    emit(review.clone().map(|r| snapshot(r, None, details)));
    if let Some(r) = review {
        let t = now();
        cache.record_review(&cache_key, &branch, t, &r);
        let _ = record_cached_pr_observation(
            &FamilyStore::new(&repo.git_common_dir),
            &branch,
            PullRequestObservation {
                number: r.number,
                observed_at_ms: t * 1000,
                head_oid: r.checks.head,
                base_ref: r.base,
                last_error: None,
                state: match r.state {
                    State::Closed => "closed",
                    State::Merged => "merged",
                    _ => "open",
                }
                .into(),
            },
        );
    }
    Ok(())
}
fn text(v: &Value) -> Result<String, E> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or(E::Incomplete)
}
fn number(v: &Value) -> Result<u64, E> {
    v.as_u64().filter(|n| *n > 0).ok_or(E::Incomplete)
}
fn lab(
    c: &mut Client<'_>,
    branch: &str,
    head: &str,
    source: &str,
    details: &mut Vec<Detail>,
) -> Result<Option<Review>, E> {
    let p = c.json(
        Method::Get,
        &format!("projects/{}", c.project.slug().replace('/', "%2F")),
        None,
    )?;
    let id = number(&p["id"])?;
    let source_id = if source == c.project.slug() {
        id
    } else {
        number(
            &c.json(
                Method::Get,
                &format!("projects/{}", source.replace('/', "%2F")),
                None,
            )?["id"],
        )?
    };
    let Some(m) = gitlab::discover(
        c,
        &gitlab::Checkout {
            branch,
            head,
            default_branch: &text(&p["default_branch"])?,
            source: source_id,
            target: id,
            rebase_equivalent: false,
        },
    )?
    else {
        return Ok(None);
    };
    let sha = text(&m["sha"])?;
    if !super::oid(&sha) {
        return Err(E::Invalid);
    }
    let graph = gitlab::pipeline::graph(c, &m["head_pipeline"], &sha).ok();
    if let Some(g) = &graph {
        details.clone_from(&g.details);
    }
    let excerpt = graph
        .as_ref()
        .and_then(|g| g.jobs.iter().find(|j| j.check == Check::Failed))
        .map(|j| j.name.clone())
        .unwrap_or_default();
    Ok(Some(Review {
        number: number(&m["iid"])?,
        title: text(&m["title"])?,
        base: text(&m["target_branch"])?,
        state: gitlab::state(&m),
        checks: graph.map(|g| g.rollup).unwrap_or(Rollup {
            head: sha,
            ..Default::default()
        }),
        excerpt,
    }))
}
fn hub(
    c: &mut Client<'_>,
    branch: &str,
    local: &str,
    source: &str,
    details: &mut Vec<Detail>,
    prefs: &super::preferences::GitPreferences,
) -> Result<Option<Review>, E> {
    let slug = c.project.slug();
    let root = format!("repos/{slug}");
    let owner = source.split_once('/').ok_or(E::Invalid)?.0;
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("head", &format!("{owner}:{branch}"))
        .finish();
    let list = c.json(
        Method::Get,
        &format!("{root}/pulls?state=all&sort=updated&direction=desc&{query}"),
        None,
    )?;
    let matches = |p: &Value| {
        p["head"]["ref"] == branch
            && p["head"]["repo"]["full_name"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(source))
    };
    let rows = list.as_array().ok_or(E::Incomplete)?;
    let Some(row) = rows
        .iter()
        .find(|p| matches(p) && p["state"] == "open")
        .or_else(|| {
            rows.iter()
                .find(|p| matches(p) && p["head"]["sha"] == local)
        })
    else {
        return Ok(None);
    };
    let n = number(&row["number"])?;
    let p = c.json(Method::Get, &format!("{root}/pulls/{n}"), None)?;
    let sha = text(&p["head"]["sha"])?;
    if !matches(&p) || p["number"] != n || !super::oid(&sha) {
        return Err(E::Conflict);
    }
    let mut checks = Rollup {
        head: sha.clone(),
        ..Default::default()
    };

    let commit = format!("{root}/commits/{sha}");
    let mut read = || -> Result<(), E> {
        for endpoint in ["check-runs", "status"] {
            let v = c.json(
                Method::Get,
                &format!("{commit}/{endpoint}?per_page=100"),
                None,
            )?;
            super::ci::github_page(&v, endpoint == "status", &mut checks, details)?;
        }
        Ok(())
    };
    checks.complete = read().is_ok();
    let mut excerpt = details
        .iter()
        .find(|d| d.state == Check::Failed)
        .map(|d| d.name.clone())
        .unwrap_or_default();
    let state = if p["merged"] == true {
        State::Merged
    } else if p["state"] == "closed" {
        State::Closed
    } else if p["state"] != "open" || p["draft"] != false {
        State::Blocked
    } else if p["mergeable"] == false {
        State::Conflicting
    } else if checks.state() == Check::Failed {
        State::ChecksFailing
    } else if p["mergeable_state"] == "clean" && p["mergeable"] == true {
        State::Ready
    } else {
        State::Blocked
    };
    if excerpt.is_empty()
        && let Some(requested) = p["requested_reviewers"].as_array()
    {
        let authors = requested
            .iter()
            .filter_map(|v| Some((v["login"].as_str()?, v["type"] == "Bot")))
            .collect::<Vec<_>>();
        let reviewers = prefs.reviewers(&authors);
        if !reviewers.is_empty() {
            excerpt = format!("Review requested: {}", reviewers.join(", "));
        }
    }
    Ok(Some(Review {
        number: n,
        title: text(&p["title"])?,
        base: text(&p["base"]["ref"])?,
        state,
        checks,
        excerpt,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forge_checkout_bot_authors_replace_lower_layers() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir(root.join(".vibe")).unwrap();
        let mut env = crate::WtEnv::empty();
        env.vibe_settings = Some(root.into());
        let authors = [("global", false), ("shared", false), ("private", false)];
        for (file, bot) in [
            ("settings.toml", "global"),
            (".vibe/settings.toml", "shared"),
            (".vibe/settings.local.toml", "private"),
        ] {
            std::fs::write(
                root.join(file),
                format!("[agents.git]\npr_bot_author_overrides=[\"{bot}\"]"),
            )
            .unwrap();
            let prefs =
                super::super::preferences::GitPreferences::for_checkout(&env, root).unwrap();
            let reviewers = prefs.reviewers(&authors);
            assert_eq!(reviewers.len(), 2);
            assert!(!reviewers.contains(&bot));
        }
    }
    #[test]
    fn forge_target_tracks_config_and_fork() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let git = |args: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        let repo = crate::git::RepoContext::discover(root).unwrap();
        let mut env = crate::WtEnv::empty();
        env.vibe_settings = Some(root.into());
        let resolve = || target(&repo, root, &env).unwrap();
        git(&["remote", "add", "origin", "git@github.com:me/r.git"]);
        let (p, _, before) = resolve();
        assert_eq!(p.slug(), "me/r");
        git(&["config", "test.change", "1"]);
        assert_ne!(before, resolve().2);
        for (url, expected) in [
            ("https://unknown.example/org/r", "me/r"),
            ("https://codeberg.org/org/r", "me/r"),
            ("http://github.com/org/r", "me/r"),
            ("https://github.com/org/r", "org/r"),
            ("https://github.com/new/r", "new/r"),
        ] {
            git(&["config", "remote.upstream.url", url]);
            let (p, source, _) = resolve();
            assert_eq!(p.slug(), expected);
            assert_eq!(source, "me/r");
        }
        git(&["config", "--unset", "remote.upstream.url"]);
        git(&["config", "remote.origin.url", "http://github.com/me/r"]);
        assert!(target(&repo, root, &env).is_err());
    }
}
