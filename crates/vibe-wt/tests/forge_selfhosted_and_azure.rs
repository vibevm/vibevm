#![deny(unsafe_code)]
use std::process::Command;
use vibe_wt::env::resolve_forge_token;

#[test]
fn github_gh_token_fallback_and_redirect_secret_redaction_subprocess() {
    if let Some(mut cmd) = child("VWT_TEST_GH_CHILD") {
        cmd.env("GH_TOKEN", "SYNTH_GH_TOKEN_77");
        assert!(cmd.status().unwrap().success());
        cmd.env("GITHUB_TOKEN", "primary");
        assert!(cmd.status().unwrap().success());
        return;
    }
    let token = resolve_forge_token("GITHUB_TOKEN").expect("missing GitHub token");
    if std::env::var_os("GITHUB_TOKEN").is_some() {
        assert!(token.expose() == "primary");
        return;
    }
    assert!(token.expose() == "SYNTH_GH_TOKEN_77");
    let p = Project::new(Forge::GitHub, "https://github.com/x/y", "https://api.test").unwrap();
    let http = Fake::default();
    let err = p.resolve(1, false, None, Some(&http)).unwrap_err();
    assert_eq!(err, ForgeError::Invalid);
    assert_eq!(http.calls(), 2);
}
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use url::Url;
use vibe_wt::{WtEnv, env::SecretToken, forge::*, ops_switch::*};
fn child(key: &str) -> Option<Command> {
    if std::env::var_os(key).is_some() {
        return None;
    }
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", std::thread::current().name().unwrap()]);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env(key, "1");
    Some(cmd)
}
const WEB: &str = "https://dev.azure.com/acme/proj/_git/app";
#[derive(Default)]
struct Fake(AtomicUsize, String);
impl Fake {
    fn calls(&self) -> usize {
        self.0.load(Relaxed)
    }
}
impl HttpTransport for Fake {
    fn get(&self, _: &Url, _: &str, _: Option<&SecretToken>) -> Response {
        unreachable!()
    }
    fn get_with_auth(&self, u: &Url, _: &str, auth: Option<ForgeAuth<'_>>) -> Response {
        let call = self.0.fetch_add(1, Relaxed);
        if self.1.is_empty() {
            if call == 0 {
                assert!(
                    matches!(auth,Some(ForgeAuth::Bearer(t)) if t.expose()=="SYNTH_GH_TOKEN_77")
                );
                return Ok(Reply {
                    status: 302,
                    location: Some("https://other.example/".into()),
                    body: vec![],
                });
            }
            assert!(auth.is_none());
            return Ok(ok(
                serde_json::json!({"head":{"ref":"main","sha":"a".repeat(40)},"echo":"SYNTH_GH_TOKEN_77"}),
            ));
        }

        assert!(matches!(auth,Some(ForgeAuth::BasicEmptyUser(t)) if t.expose()=="SYNTH_AZ_PAT_42"));
        assert_eq!(
            u.as_str(),
            "https://dev.azure.com/acme/proj/_apis/git/repositories/app/pullRequests/42?api-version=7.1"
        );
        Ok(ok(
            serde_json::json!({"repository":{"webUrl":format!("{WEB}.git/")},"lastMergeSourceCommit":{"commitId":self.1},"sourceRefName":"refs/heads/topic/azure"}),
        ))
    }
}
type Response = Result<Reply, ForgeError>;
fn ok(v: serde_json::Value) -> Reply {
    Reply {
        status: 200,
        location: None,
        body: v.to_string().into_bytes(),
    }
}
fn git(dir: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    let out = git.current_dir(dir).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn repo(origin: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for cmd in [
        "init -q -b main",
        "config user.name Test",
        "config user.email t@example.invalid",
        "commit --allow-empty -qm base",
        "update-ref refs/remotes/origin/main HEAD",
        "symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/main",
    ] {
        git(d.path(), &cmd.split_whitespace().collect::<Vec<_>>());
    }
    git(d.path(), &["remote", "add", "origin", origin]);
    d
}
#[test]
fn azure_rest_basic_pat_and_local_branch_fallback_checkout() {
    if let Some(mut cmd) = child("VWT_TEST_AZ_CHILD") {
        let host = tempfile::tempdir().unwrap();
        std::fs::write(host.path().join("settings.toml"),"[agents.integrations.azure_devops_auth]\norg='acme'\ntoken_ref='env:AZURE_DEVOPS_EXT_PAT'").unwrap();
        cmd.env("VIBE_SETTINGS", host.path())
            .env("AZURE_DEVOPS_EXT_PAT", "SYNTH_AZ_PAT_42");
        assert!(cmd.status().unwrap().success());
        return;
    }
    let d = repo(".");
    let r = d.path();
    git(r, &["branch", "topic/azure"]);
    let p = Project::new(Forge::Azure, WEB, "https://dev.azure.com").unwrap();
    let http = Fake(Default::default(), git(r, &["rev-parse", "HEAD"]));
    let mut rt = SwitchRuntime::default();
    rt.provider = Some(&p);
    rt.http = Some(&http);
    let mut opts = SwitchOptions::default();
    opts.target = "pr:42".into();
    let destination = tempfile::tempdir().unwrap();
    opts.path = Some(destination.path().join("review"));
    let report = run_switch_with_options(r, &WtEnv::empty(), &opts, &rt).unwrap();
    assert_eq!(report.branch.as_deref(), Some("pr/42"));
    assert_eq!(git(r, &["rev-parse", "refs/remotes/origin/pr/42"]), http.1);
}
#[test]
fn public_switch_rejects_repo_only_forges_without_calling_http() {
    let d = repo("https://git.corp.example/team/service.git");
    let binding = "[[forges]]\nhost='git.corp.example'\nkind='github'";
    std::fs::write(d.path().join(".vwt.toml"), binding).unwrap();
    let http = Fake::default();
    let mut rt = SwitchRuntime::default();
    rt.http = Some(&http);
    let mut opts = SwitchOptions::default();
    opts.target = "pr:1".into();
    let err = run_switch_with_options(d.path(), &WtEnv::empty(), &opts, &rt).unwrap_err();
    assert!(err.to_string().contains("git.corp.example"));
    assert_eq!(http.calls(), 0);
}
