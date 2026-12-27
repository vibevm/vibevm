#![deny(unsafe_code)]
use super::{Forge, ForgeError as E, Project, https, resolve_forge_token};
use crate::{WtEnv, env::SecretToken, repo_settings::Settings};
use url::Url;

fn endpoint(settings: &Settings, kind: Forge, web: &Url) -> Result<Option<Url>, E> {
    let raw = match kind {
        Forge::Gitea => {
            let Some(v) = settings.get("integrations", "gitea_url") else {
                return Ok(None);
            };
            v.as_str().ok_or(E::Invalid)?
        }
        Forge::Azure => {
            let Some(v) = settings.get("integrations", "azure_devops_auth") else {
                return Ok(None);
            };
            let org = v
                .get("org")
                .and_then(|v| v.as_str())
                .filter(|s| super::segment(s))
                .ok_or(E::Invalid)?;
            if web.path_segments().and_then(|mut s| s.next()) != Some(org) {
                return Ok(None);
            }
            v.get("url").map_or(Ok("https://dev.azure.com"), |v| {
                v.as_str().ok_or(E::Invalid)
            })?
        }
        _ => return Ok(None),
    };
    let mut api = Url::parse(raw).map_err(|_| E::Invalid)?;
    https(&api)?;
    if api.origin() != web.origin() {
        return Ok(None);
    }
    if kind == Forge::Gitea && !api.path().trim_end_matches('/').ends_with("/api/v1") {
        api.set_path(&format!("{}/api/v1", api.path().trim_end_matches('/')));
    }
    Ok(Some(api))
}
pub(crate) fn remote(env: &WtEnv, web: &str) -> Result<Option<Project>, E> {
    let settings = Settings::load(env).map_err(|_| E::Invalid)?;
    let url = Url::parse(web).map_err(|_| E::Invalid)?;
    for kind in [Forge::Gitea, Forge::Azure] {
        if let Some(api) = endpoint(&settings, kind, &url)? {
            return Project::new(kind, web, api.as_str()).map(Some);
        }
    }
    Ok(None)
}
impl Project {
    /// Resolve opaque references only after revalidating the host binding. Vault callers
    /// supply the host lookup; no reference or credential enters subprocess arguments.
    pub fn registered_token<T>(
        &self,
        env: &WtEnv,
        lookup: impl FnOnce(&str) -> Option<T>,
    ) -> Result<Option<T>, E> {
        let settings = Settings::load(env).map_err(|_| E::Invalid)?;
        let value = match self.kind {
            Forge::Gitea => settings.get("integrations", "gitea_token"),
            Forge::Azure => settings.get("integrations", "azure_devops_auth"),
            _ => return Ok(None),
        };
        let Some(value) = value else { return Ok(None) };
        if endpoint(&settings, self.kind, &self.web)?.as_ref() != Some(&self.api) {
            return Err(E::BindingChanged);
        }
        let reference = value
            .get("token_ref")
            .unwrap_or(value)
            .as_str()
            .ok_or(E::Invalid)?;
        let (scheme, key) = reference.split_once(':').ok_or(E::Invalid)?;
        if !matches!(scheme, "env" | "vault") || !super::segment(key) {
            return Err(E::Invalid);
        }
        lookup(reference).map(Some).ok_or(E::Unauthorized)
    }
}
pub(super) fn credential(project: &Project, legacy: &str) -> Result<Option<SecretToken>, E> {
    if !matches!(project.kind, Forge::Azure | Forge::Gitea) {
        return Ok(resolve_forge_token(legacy));
    }
    let env = WtEnv::from_process();
    credential_with(
        project,
        legacy,
        &env,
        SecretToken::registered_env,
        super::auth::vault,
    )
}
fn credential_with(
    project: &Project,
    legacy: &str,
    env: &WtEnv,
    environment: impl Fn(&str) -> Option<SecretToken>,
    vault: impl Fn(&str) -> Option<String>,
) -> Result<Option<SecretToken>, E> {
    if let Some(token) = project.registered_token(env, |reference| {
        let (scheme, key) = reference.split_once(':')?;
        match scheme {
            "env" => environment(key),
            "vault" => vault(key).and_then(SecretToken::validated),
            _ => None,
        }
    })? {
        return Ok(Some(token));
    }
    // Do not leak ambient credentials to an unconfigured remote.
    let settings = Settings::load(env).map_err(|_| E::Invalid)?;
    Ok(
        if endpoint(&settings, project.kind, &project.web)?.as_ref() == Some(&project.api) {
            environment(legacy)
        } else {
            None
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::auth::{self, Account, Method};
    fn host() -> (tempfile::TempDir, WtEnv) {
        let dir = tempfile::tempdir().unwrap();
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(dir.path().into());
        (dir, env)
    }
    fn save(env: &WtEnv, doc: &str) {
        std::fs::write(
            env.vibe_settings.as_ref().unwrap().join("settings.toml"),
            doc,
        )
        .unwrap();
    }
    // SET-REPO-GITHUB-ACCOUNT
    #[test]
    fn forge_account_selection() {
        let (_dir, env) = host();
        let project = auth::remote("https://github.com/a/b", &env).unwrap();
        let accounts = ["first", "second"].map(|n| Account {
            host: "github.com".into(),
            name: n.into(),
            login: n.into(),
            method: Method::Browser,
            scopes: vec![],
            available: true,
        });
        for name in ["first", "second"] {
            save(
                &env,
                &format!(
                    "[agents.repo.github_account]\nhost='github.com'\nrepo='a/b'\nsign_in='{name}'"
                ),
            );
            assert_eq!(
                project
                    .select("local", &auth::bindings(&env).unwrap(), &accounts)
                    .unwrap()
                    .account(),
                name
            );
        }
    }
    // SET-INTEGRATIONS-GITEA-URL / SET-INTEGRATIONS-GITEA-TOKEN
    #[test]
    fn forge_gitea_origin_and_vault() {
        let (_dir, env) = host();
        let web = "https://forge.example/a/b";
        for (host, id) in [
            ("other.example", "first"),
            ("forge.example", "first"),
            ("forge.example", "second"),
        ] {
            save(
                &env,
                &format!(
                    "[agents.integrations]\ngitea_url='https://{host}'\ngitea_token='vault:{id}'"
                ),
            );
            let p = auth::remote(web, &env);
            if host != "forge.example" {
                assert!(p.is_err());
                continue;
            }
            let p = p.unwrap();
            assert_eq!(p.api_url().as_str(), "https://forge.example/api/v1");
            assert_eq!(
                p.registered_token(&env, |r| Some(r == "vault:first"))
                    .unwrap(),
                Some(id == "first")
            );
        }
        save(
            &env,
            "[agents.integrations]\ngitea_url='https://user@forge.example'",
        );
        assert!(auth::remote(web, &env).is_err());
    }
    // SET-INTEGRATIONS-AZURE-DEVOPS-AUTH
    #[test]
    fn forge_azure_org() {
        let (_dir, env) = host();
        for org in ["one", "two"] {
            save(
                &env,
                &format!(
                    "[agents.integrations.azure_devops_auth]\norg='{org}'\ntoken_ref='env:AZURE_DEVOPS_EXT_PAT'"
                ),
            );
            let p = auth::remote("https://dev.azure.com/one/p/_git/repo", &env);
            assert_eq!(p.is_ok(), org == "one");
            if let Ok(p) = p {
                assert_eq!(
                    p.registered_token(&env, |r| Some(r == "env:AZURE_DEVOPS_EXT_PAT"))
                        .unwrap(),
                    Some(true)
                );
            }
        }
    }
}

#[cfg(test)]
mod resolution {
    use super::*;
    #[test]
    fn forge_custom_reference_dispatch_and_missing_store() {
        let d = tempfile::tempdir().unwrap();
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(d.path().into());
        for (reference, expected) in [("env:CUSTOM_PAT", "custom"), ("vault:work", "stored")] {
            std::fs::write(
                d.path().join("settings.toml"),
                format!(
                    r#"[agents.integrations]
gitea_url="https://forge.example"
gitea_token="{reference}""#
                ),
            )
            .unwrap();
            let p = super::super::auth::remote("https://forge.example/a/b", &env).unwrap();
            let token = credential_with(
                &p,
                "GITEA_TOKEN",
                &env,
                |name| {
                    (name == "CUSTOM_PAT")
                        .then(|| "custom".into())
                        .and_then(SecretToken::validated)
                },
                |key| (key == "work").then(|| "stored".into()),
            )
            .unwrap()
            .unwrap();
            assert_eq!(token.expose(), expected);
            assert!(matches!(
                credential_with(&p, "GITEA_TOKEN", &env, |_| None, |_| None),
                Err(E::Unauthorized)
            ));
        }
    }
    #[test]
    fn forge_private_checkout_overrides_host_but_shared_cannot() {
        let d = tempfile::tempdir().unwrap();
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(d.path().into());
        let doc = |name: &str| {
            format!(
                r#"[agents.repo.github_account]
host="github.com"
repo="a/b"
sign_in="{name}""#
            )
        };
        std::fs::write(d.path().join("settings.toml"), doc("global")).unwrap();
        for name in ["one", "two"] {
            let root = d.path().join(name);
            let local = root.join(".vibe");
            std::fs::create_dir_all(&local).unwrap();
            env.repo_root_hint = Some(root);
            std::fs::write(local.join("settings.toml"), doc("shared")).unwrap();
            assert_eq!(
                super::super::auth::bindings(&env).unwrap()[0].sign_in,
                "global"
            );
            std::fs::write(local.join("settings.local.toml"), doc(name)).unwrap();
            assert_eq!(super::super::auth::bindings(&env).unwrap()[0].sign_in, name);
        }
    }
}
