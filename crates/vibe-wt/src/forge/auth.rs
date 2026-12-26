#![deny(unsafe_code)]
//! User-owned identity metadata. No secret is part of a binding or diagnosis.
use super::{Forge, ForgeError as E, Project, segment};
use crate::{WtEnv, config::load_trusted_user_forges};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Browser,
    Token,
    File,
}
#[derive(Debug, Clone)]
pub struct Account {
    pub host: String,
    pub name: String,
    pub login: String,
    pub method: Method,
    pub scopes: Vec<String>,
    pub available: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Access {
    SignedIn,
    CliReadOnly,
    MissingScopes,
    SignIn,
}
pub struct Diagnosis<'a> {
    pub access: Access,
    pub login: Option<&'a str>,
    pub method: Option<Method>,
    pub missing: Vec<String>,
    pub offered: &'a [Method],
    pub guidance: &'static str,
}
pub fn diagnose<'a>(
    account: Option<&'a Account>,
    offered: &'a [Method],
    required: &[&str],
    cli_available: bool,
    write: bool,
) -> Diagnosis<'a> {
    let mut missing = Vec::new();
    let access = match account {
        Some(a) if a.available && offered.contains(&a.method) => {
            missing = required
                .iter()
                .filter(|s| !a.scopes.iter().any(|g| g == **s))
                .map(|s| s.to_string())
                .collect();
            missing.sort();
            missing.dedup();
            if missing.is_empty() {
                Access::SignedIn
            } else {
                Access::MissingScopes
            }
        }
        None if cli_available && !write => Access::CliReadOnly,
        _ => Access::SignIn,
    };
    let guidance = match access {
        Access::SignedIn => "",
        Access::MissingScopes => "Grant missing scopes · Integrations",
        Access::CliReadOnly => "Read only · Sign in for changes",
        Access::SignIn => "Sign in · Integrations",
    };
    Diagnosis {
        access,
        login: account.map(|a| a.login.as_str()),
        method: account.map(|a| a.method),
        missing,
        offered,
        guidance,
    }
}
pub fn host(raw: &str) -> Result<String, E> {
    let h = raw.trim().to_ascii_lowercase();
    let name = h.split(':').next().unwrap_or_default();
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        || h.split_once(':').is_some_and(|(_, p)| {
            !p.bytes().all(|c| c.is_ascii_digit()) || p.parse::<u16>().unwrap_or(0) == 0
        })
    {
        return Err(E::Invalid);
    }
    Ok(h.trim_end_matches(":443").to_owned())
}
#[derive(serde::Deserialize, Debug, Clone)]
pub struct Binding {
    pub repo: String,
    pub sign_in: String,
}
#[derive(Default, serde::Deserialize)]
struct User {
    #[serde(default)]
    forge_repos: Vec<Binding>,
}
type Vault = dyn Fn(&str) -> Option<String> + Send + Sync;
static VAULT: std::sync::OnceLock<Box<Vault>> = std::sync::OnceLock::new();
/// Install the host secret store once, before dispatching forge requests.
pub fn install_vault(
    lookup: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> Result<(), E> {
    VAULT.set(Box::new(lookup)).map_err(|_| E::Invalid)
}
pub(super) fn vault(key: &str) -> Option<String> {
    VAULT.get()?(key)
}

fn private_account(env: &WtEnv) -> Result<Option<toml::Value>, E> {
    let cwd = std::env::current_dir().map_err(|_| E::Invalid)?;
    let root = env
        .repo_root_hint
        .as_deref()
        .or_else(|| cwd.ancestors().find(|p| p.join(".git").exists()));
    let Some(root) = root else { return Ok(None) };
    let dir = root.join(".vibe");
    if dir.is_symlink() {
        return Err(E::Invalid);
    }
    let Some(text) =
        crate::recipe::storage::read(&dir.join("settings.local.toml"), 4 * 1024 * 1024)
            .map_err(|_| E::Invalid)?
    else {
        return Ok(None);
    };
    let doc: toml::Table = toml::from_str(&text).map_err(|_| E::Invalid)?;
    Ok(doc
        .get("agents")
        .and_then(|a| a.get("repo")?.get("github_account"))
        .cloned())
}
pub fn bindings(env: &WtEnv) -> Result<Vec<Binding>, E> {
    let settings = crate::repo_settings::Settings::load(env).map_err(|_| E::Invalid)?;
    let mut rows = legacy_bindings(env)?;
    let local = private_account(env)?;
    for v in settings
        .repo("github_account")
        .into_iter()
        .chain(local.as_ref())
    {
        let mut binding: Binding = v.clone().try_into().map_err(|_| E::Invalid)?;
        if let Some(authority) = v.get("host").and_then(|v| v.as_str()) {
            binding.repo = format!("{}/{}", host(authority)?, binding.repo);
        }
        rows.retain(|b| !b.repo.eq_ignore_ascii_case(&binding.repo));
        rows.push(binding);
    }
    Ok(rows)
}
fn legacy_bindings(env: &WtEnv) -> Result<Vec<Binding>, E> {
    let Some(path) = env.user_config_path() else {
        return Ok(vec![]);
    };
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(toml::from_str::<User>(&raw)
            .map_err(|_| E::Invalid)?
            .forge_repos),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        _ => Err(E::Invalid),
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub(crate) runtime: String,
    pub(crate) host: String,
    pub(crate) repo: String,
    pub(crate) api: String,
    pub(crate) account: String,
}
impl Identity {
    pub fn account(&self) -> &str {
        &self.account
    }
    pub fn verify(&self, current: &Self) -> Result<(), E> {
        if self == current {
            Ok(())
        } else {
            Err(E::BindingChanged)
        }
    }
}
impl Project {
    pub fn slug(&self) -> &str {
        &self.repo
    }
    pub fn kind(&self) -> Forge {
        self.kind
    }
    pub fn api_url(&self) -> &Url {
        &self.api
    }
    pub fn select(
        &self,
        runtime: &str,
        bindings: &[Binding],
        accounts: &[Account],
    ) -> Result<Identity, E> {
        let h = self.host();
        let mut chosen = None;
        for b in bindings {
            let (authority, repo) = b.repo.split_once('/').ok_or(E::Invalid)?;
            if b.sign_in.trim().is_empty() || !repo.contains('/') || !repo.split('/').all(segment) {
                return Err(E::Invalid);
            }
            if host(authority)? == h && repo == self.repo && chosen.replace(&b.sign_in).is_some() {
                return Err(E::Invalid);
            }
        }
        let mut matches = accounts
            .iter()
            .filter(|a| host(&a.host).as_ref() == Ok(&h) && chosen.is_none_or(|n| n == &a.name));
        let a = matches.next().ok_or(E::Unauthorized)?;
        if matches.next().is_some() {
            return Err(E::ChooseAccount);
        }
        if !a.available || a.name.trim().is_empty() || runtime.trim().is_empty() {
            return Err(E::Unauthorized);
        }
        Ok(Identity {
            runtime: runtime.into(),
            host: h,
            repo: self.repo.clone(),
            api: self.api.to_string(),
            account: a.name.clone(),
        })
    }
    pub fn source_url(&self, sha: &str, file: Option<&str>) -> Result<Url, E> {
        if !(7..=64).contains(&sha.len()) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(E::Invalid);
        }
        let mut url = self.web.clone();
        let mut path = url.path_segments_mut().map_err(|_| E::Invalid)?;
        path.pop_if_empty();
        if self.kind == Forge::GitLab {
            path.push("-");
        }
        path.push(if file.is_some() { "blob" } else { "commit" })
            .push(sha);
        if let Some(file) = file {
            for s in file.split('/') {
                if matches!(s, "" | "." | "..") || s.contains('\\') {
                    return Err(E::Invalid);
                }
                path.push(s);
            }
        }
        drop(path);
        Ok(url)
    }
}
/// Only trusted user bindings may supply an enterprise API origin.
pub fn remote(raw: &str, env: &WtEnv) -> Result<Project, E> {
    if raw.contains(['\\', '?', '#', '%']) || raw.split('/').any(|p| matches!(p, "." | "..")) {
        return Err(E::Invalid);
    }
    let (mut h, path) = if raw.contains("://") {
        let u = Url::parse(raw).map_err(|_| E::Invalid)?;
        if u.password().is_some() {
            return Err(E::Invalid);
        }
        let h = match u.scheme() {
            "ssh" | "git+ssh" | "git" | "teleport" => u.host_str().ok_or(E::Invalid)?,
            "https" if u.username().is_empty() => {
                &u[url::Position::BeforeHost..url::Position::AfterPort]
            }
            _ => return Err(E::Invalid),
        };
        (host(h)?, u.path().to_owned())
    } else {
        let (user, hp) = raw.split_once('@').ok_or(E::Invalid)?;
        if !segment(user) {
            return Err(E::Invalid);
        }
        let (h, p) = hp.split_once(':').ok_or(E::Invalid)?;
        (host(h)?, p.to_owned())
    };
    if h == "altssh.gitlab.com" {
        h = "gitlab.com".into()
    }
    let path = path.trim_matches('/');
    let repo = path.strip_suffix(".git").unwrap_or(path);
    if !repo.split('/').all(segment) {
        return Err(E::Invalid);
    }
    let web = format!("https://{h}/{repo}");
    if let Some(project) = super::registered::remote(env, &web)? {
        return Ok(project);
    }
    for b in load_trusted_user_forges(env).map_err(|_| E::Invalid)? {
        if host(&b.host)? == h {
            let kind = b.kind.into_forge();
            let suffix = match kind {
                Forge::GitHub => "/api/v3",
                Forge::GitLab => "/api/v4",
                Forge::Gitea => "/api/v1",
                _ => "",
            };
            return Project::new(
                kind,
                &web,
                &b.api_url.unwrap_or_else(|| format!("https://{h}{suffix}")),
            );
        }
    }
    let (kind, api) = match h.as_str() {
        "github.com" => (Forge::GitHub, "https://api.github.com"),
        "gitlab.com" => (Forge::GitLab, "https://gitlab.com/api/v4"),
        "codeberg.org" => (Forge::Gitea, "https://codeberg.org/api/v1"),
        "gitverse.ru" => (Forge::GitVerse, "https://api.gitverse.ru"),
        _ => return Err(E::Unavailable),
    };
    Project::new(kind, &web, api)
}
pub fn repository(
    origin: &str,
    upstream: Option<&str>,
    issues_from: Option<&str>,
    env: &WtEnv,
) -> Result<Project, E> {
    match issues_from {
        Some("origin") => remote(origin, env),
        Some("upstream") => remote(upstream.ok_or(E::NotFound)?, env),
        Some(_) => Err(E::Invalid),
        None => upstream
            .and_then(|u| remote(u, env).ok())
            .map_or_else(|| remote(origin, env), Ok),
    }
}

pub fn bound(
    repo: &crate::git::RepoContext,
    env: &WtEnv,
    issues_from: Option<&str>,
) -> Result<Project, E> {
    if !matches!(issues_from, None | Some("origin" | "upstream")) {
        return Err(E::Invalid);
    }
    let resolve = |name: &str| {
        repo.git_checked(&repo.git_common_dir, &["remote", "get-url", name])
            .map_err(|_| E::NotFound)
    };
    if issues_from != Some("origin")
        && let Ok(raw) = resolve("upstream")
    {
        let project = remote(&raw, env);
        if project.is_ok() || issues_from.is_some() {
            return project;
        }
    }
    if issues_from == Some("upstream") {
        return Err(E::NotFound);
    }
    crate::ops_switch::review::bound_project(repo, env)
        .or_else(|_| remote(&resolve("origin")?, env))
}

/// Bind a callback into the host secret store to a fresh user-layer selection.
pub struct BoundToken<'a> {
    pub project: &'a Project,
    pub env: &'a WtEnv,
    pub accounts: &'a [Account],
    pub runtime: &'a str,
    pub lookup: &'a (dyn Fn(&Identity) -> Result<&'a str, E> + Sync),
}
impl super::circuit::Credentials for BoundToken<'_> {
    fn resolve(&self, id: &Identity) -> Result<&str, E> {
        let selected = self
            .project
            .select(self.runtime, &bindings(self.env)?, self.accounts)?;
        id.verify(&selected)?;
        (self.lookup)(id)
    }
}
