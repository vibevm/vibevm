#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::sync::Mutex;
use vibe_wt::{
    WtEnv,
    env::SecretToken,
    forge::{
        auth::*,
        ci::*,
        circuit::{Bucket, Circuit, Client, Credentials, Method as Verb, Request, Response},
        workflow::*,
        *,
    },
};
const HEAD: &str = "1234567890123456789012345678901234567890";
fn project(host: &str) -> Project {
    remote(&format!("git@{host}:team/app.git"), &WtEnv::empty()).unwrap()
}
fn account(p: &Project, name: &str) -> Account {
    Account {
        host: p.host(),
        login: name.into(),
        name: name.into(),
        method: Method::File,
        available: true,
        scopes: vec!["repo".into()],
    }
}
fn identity(p: &Project) -> Identity {
    p.select("local", &[], &[account(p, "Work@org")]).unwrap()
}
struct Fake {
    queue: Mutex<std::collections::VecDeque<Response>>,
    calls: Mutex<Vec<(Verb, String, Option<String>, Vec<u8>)>>,
}
impl HttpTransport for Fake {
    fn get(&self, _: &url::Url, _: &str, _: Option<&SecretToken>) -> Result<Reply, ForgeError> {
        panic!("unexpected legacy read")
    }
    fn execute(&self, r: Request) -> Result<Response, ForgeError> {
        self.calls.lock().unwrap().push((
            r.method,
            r.url.to_string(),
            r.etag.map(String::from),
            r.body.into(),
        ));
        self.queue
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(ForgeError::Unavailable)
    }
}
struct Live(Identity);
impl Credentials for Live {
    fn resolve(&self, id: &Identity) -> Result<&str, ForgeError> {
        self.0.verify(id)?;
        Ok("fixture-only-secret")
    }
}
fn ok(v: Value) -> Response {
    Response {
        status: 200,
        body: v.to_string().into_bytes(),
        ..Default::default()
    }
}
fn run(host: &str, rows: Vec<Response>, test: impl FnOnce(&mut Client<'_>, &Fake)) {
    let p = project(host);
    let id = identity(&p);
    let f = Fake {
        queue: Mutex::new(rows.into()),
        calls: Mutex::default(),
    };
    let live = Live(id.clone());
    let mut c = Client {
        project: &p,
        identity: &id,
        credentials: Some(&live),
        http: &f,
        circuit: &mut Circuit::default(),
        now: 100,
    };
    test(&mut c, &f)
}
#[test]
fn binding_is_exact() {
    let p = project("github.com");
    let accounts = [account(&p, "Work"), account(&p, "work")];
    assert_eq!(
        p.select("local", &[], &accounts),
        Err(ForgeError::ChooseAccount)
    );
    let binding = Binding {
        repo: " GitHub.COM /team/app".into(),
        sign_in: "work".into(),
    };
    let id = p.select("local", &[binding], &accounts).unwrap();
    assert_eq!(id.account(), "work");
    assert_eq!(id.verify(&identity(&p)), Err(ForgeError::BindingChanged));
    assert!(
        project("gitlab.com")
            .select("local", &[], &accounts)
            .is_err()
    )
}
#[test]
fn diagnose_scopes() {
    let a = account(&project("github.com"), "x");
    let d = diagnose(
        Some(&a),
        &[Method::File],
        &["repo", "read:org", "project"],
        true,
        true,
    );
    assert_eq!(d.missing, ["project", "read:org"]);
    assert_eq!(
        diagnose(None, &[], &[], true, false).access,
        Access::CliReadOnly
    );
    assert_eq!(diagnose(None, &[], &[], true, true).access, Access::SignIn)
}
#[test]
fn origins() {
    let env = WtEnv::empty();
    for raw in [
        "git@github.com:/team/app.git",
        "teleport://github.com/team/app",
        "git+ssh://git@github.com:22/team/app.git",
    ] {
        assert_eq!(remote(raw, &env).unwrap().slug(), "team/app")
    }
    for raw in [
        "http://github.com/team/app",
        "https://github.com.evil/team/app",
        "https://github.com/a/../team/app",
        "C:/team/app",
        "git@github.com:team/a/b",
    ] {
        assert!(remote(raw, &env).is_err())
    }
    let p = repository(
        "git@github.com:a/b",
        Some("git@altssh.gitlab.com:g/sub/app"),
        None,
        &env,
    )
    .unwrap();
    assert_eq!(p.slug(), "g/sub/app");
    assert!(
        p.source_url(HEAD, Some("a b/c"))
            .unwrap()
            .as_str()
            .ends_with("a%20b/c")
    )
}
#[test]
fn transient_reads_retry_then_revalidate() {
    let mut first = ok(json!([1]));
    first.etag = Some("abc".into());
    first.remaining = Some(88);
    run(
        "github.com",
        vec![
            Response {
                status: 500,
                ..Default::default()
            },
            Response {
                status: 429,
                ..Default::default()
            },
            first,
            Response {
                status: 304,
                ..Default::default()
            },
        ],
        |c, f| {
            for _ in 0..2 {
                assert_eq!(c.json(Verb::Get, "issues", None).unwrap(), json!([1]))
            }
            assert_eq!(f.calls.lock().unwrap()[3].2.as_deref(), Some("abc"));
            assert_eq!(c.circuit.remaining(c.identity, Bucket::Core), Some(88))
        },
    )
}
#[test]
fn scope_and_probe() {
    run(
        "github.com",
        vec![
            Response {
                status: 429,
                retry_after: Some(60),
                ..Default::default()
            },
            ok(json!({"resources":{"search":{"remaining":0,"reset":124}}})),
            ok(json!(1)),
        ],
        |c, f| {
            for _ in 0..2 {
                assert_eq!(
                    c.json(Verb::Get, "search/issues", None),
                    Err(ForgeError::RateLimited)
                )
            }
            assert_eq!(c.circuit.wait(c.identity, Bucket::Search, 100), 24);
            let other = c
                .project
                .select("local", &[], &[account(c.project, "work@org")])
                .unwrap();
            assert_eq!(c.circuit.wait(&other, Bucket::Search, 100), 0);
            assert!(c.json(Verb::Get, "issues", None).is_ok());
            assert_eq!(f.calls.lock().unwrap().len(), 3)
        },
    )
}
#[test]
fn secondary_not_primary() {
    run(
        "github.com",
        vec![Response {
            status: 403,
            retry_after: Some(10),
            ..Default::default()
        }],
        |c, _| {
            assert_eq!(
                c.json(Verb::Get, "issues", None),
                Err(ForgeError::RateLimited)
            );
            assert_eq!(c.circuit.wait(c.identity, Bucket::Core, 100), 0)
        },
    )
}
#[test]
fn no_write_retry_or_redirect() {
    run(
        "gitlab.com",
        vec![
            Response {
                status: 503,
                ..Default::default()
            },
            Response {
                status: 307,
                ..Default::default()
            },
        ],
        |c, f| {
            assert!(c.json(Verb::Post, "../issues", None).is_err());
            assert!(c.json(Verb::Post, "issues", None).is_err());
            assert!(c.json(Verb::Get, "issues", None).is_err());
            assert_eq!(f.calls.lock().unwrap().len(), 2)
        },
    )
}
#[test]
fn secret_echo_refused() {
    run(
        "gitlab.com",
        vec![ok(json!("fixture-only-secret"))],
        |c, _| assert_eq!(c.json(Verb::Get, "issues", None), Err(ForgeError::Invalid)),
    )
}
#[test]
fn incomplete_pages() {
    run(
        "gitlab.com",
        vec![
            ok(json!([1])),
            Response {
                status: 403,
                ..Default::default()
            },
        ],
        |c, _| assert_eq!(c.pages("issues", 1), Err(ForgeError::Incomplete)),
    )
}
#[test]
fn safe_markup() {
    let p = project("github.com");
    let doc = markdown::render(
        "> [!NOTE]\n> Hello\n<script/foo> #2 team/lib#3 `#4` #1/2 #316..#320 &#39; [x](javascript:bad) ![alt](https://img.test/a)",
        &p,
        false,
    );
    assert!(doc.html.contains("<aside>"));
    assert!(!doc.html.contains("<script"));
    assert!(!doc.html.contains("javascript:"));
    assert_eq!(doc.html.matches("/issues/").count(), 2);
    assert!(doc.html.contains("[image: alt]"));
    for bad in [
        "data:text/html,x",
        "file:///x",
        "blob:https://example.org",
        "vbscript:x",
    ] {
        assert!(!markdown::safe_url(bad))
    }
}
#[test]
fn fences() {
    let p = project("gitlab.com");
    for (end, count) in [("```", 0), ("~~~\n", 0), ("```\n", 1), ("``` x\n", 0)] {
        let doc = markdown::render(&format!("```html\n#3\n{end}"), &p, true);
        assert_eq!(doc.closed_fences, count);
        assert!(!doc.html.contains("href="))
    }
}
fn roll(checks: Vec<Check>) -> Rollup {
    Rollup {
        head: HEAD.into(),
        checks,
        complete: true,
    }
}
#[test]
fn checked_merge() {
    for check in [Check::Failed, Check::Queued, Check::Running, Check::Unknown] {
        assert!(roll(vec![check]).gate(HEAD, HEAD, false).is_err())
    }
    let mut r = roll(vec![]);
    assert_eq!(r.summary(false), "No CI checks");
    assert!(r.gate(HEAD, HEAD, false).is_ok());
    assert!(
        r.gate(HEAD, "fedcba98", false)
            .unwrap_err()
            .contains("head changed")
    );
    r.complete = false;
    assert!(r.gate(HEAD, HEAD, true).is_err());
    let r = roll(vec![Check::Passed, Check::OptionalFailure]);
    assert!(r.gate(HEAD, HEAD, false).is_ok());
    assert!(r.summary(false).contains("1 optional failed"))
}
#[test]
fn priorities() {
    let mut s = Status {
        branch: "agent/x",
        remote: "origin",
        base: "main",
        upstream: true,
        ahead: 1,
        base_ref: "refs/heads/main",
        ..Default::default()
    };
    let n = s.next(false);
    assert_eq!(n.line, "Next: push branch agent/x to origin");
    assert!(!n.menu.contains(&Action::Rebase));
    s.conflicts = true;
    s.staged = true;
    assert_eq!(s.next(true).action, Some(Action::Resolve));
    s.conflicts = false;
    s.staged = false;
    s.ahead = 0;
    s.state = State::Ready;
    s.review = 12;
    s.head = HEAD;
    assert!(s.next(true).action.is_none());
    let checks = roll(vec![]);
    s.checks = Some(&checks);
    assert_eq!(s.next(true).line, "Дальше: слить #12 в main")
}
#[test]
fn grant_is_not_merge_consent() {
    let mut g = Gate::default();
    assert_eq!(
        g.decide("a", "r", Class::Action, Some('2')),
        Decision::Allow
    );
    assert_eq!(
        g.decide("a", "r", Class::Rewrite, Some('2')),
        Decision::Ask { always: false }
    );
    assert_eq!(
        g.decide("a", "r", Class::Rewrite, Some('\n')),
        Decision::Deny
    );
    g.revoke("a", "r");
    assert_eq!(
        g.decide("a", "r", Class::Action, None),
        Decision::Ask { always: true }
    )
}
#[test]
fn ordered_retarget() {
    let plan = stack("main", &[(12, "a", "main"), (13, "b", "a")]).unwrap();
    assert_eq!(plan[1], Step::Retarget(13, "main".into()));
    assert!(stack("main", &[(12, "a", "other")]).is_err());
    assert!(preflight("a", "a", "title", false).is_err());
    assert_eq!(recover("[remote rejected]"), Recovery::Protected)
}
#[cfg(unix)]
#[test]
fn reject_symlink() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("PULL_REQUEST_TEMPLATE.md");
    std::fs::write(root.path().join(".env"), "hidden").unwrap();
    std::os::unix::fs::symlink(".env", path).unwrap();
    assert!(template(root.path(), "PULL_REQUEST_TEMPLATE.md").is_err());
    assert!(template(root.path(), ".env").is_err())
}
#[test]
fn fix_handoff() {
    assert!(fix(false, None, "", "", "", "", None).is_none());
    let item = fix(
        true,
        Some("a"),
        "Fix",
        "build",
        "failed",
        "https://ci.test/1",
        Some(b"\x1b[31merror\x1b[0m"),
    )
    .unwrap();
    assert_eq!(item.recipient.as_deref(), Some("a"));
    assert!(item.message.ends_with("\nerror"));
    assert!(!item.message.contains('\x1b'))
}
#[test]
fn draft_cleanup() {
    let patch = drafts::patch(
        &[(".env", "hidden"), ("file", "+password=hidden\n+safe")],
        false,
    );
    assert!(!patch.contains("hidden"));
    assert!(patch.contains("safe"));
    assert_eq!(
        drafts::clean(
            "<think>private</think>\n```\nTitle: Fix\nCo-authored-by: none\n```",
            false
        )
        .0,
        "Fix"
    )
}
#[test]
fn model_fallback() {
    let d = drafts::Drafts {
        target: "configured".into(),
        model: "gone".into(),
        prompts: [("pr".into(), "{{branch}} {{other}}".into())].into(),
        ..Default::default()
    };
    let m = drafts::Model {
        name: "default",
        default: true,
        runnable: true,
        efforts: &[],
    };
    let choice = d
        .prepare(&["configured"], &[m], 1, "pr", &[("branch", "topic")])
        .unwrap();
    assert!(choice.fallback);
    assert_eq!(choice.prompt, "topic {{other}}")
}
#[test]
fn fork_cache() {
    let rows = json!([{"head":{"ref":"x","repo":{"full_name":"bob/app"}},"state":"open","number":3},{"head":{"ref":"x","repo":{"full_name":"sam/app"}},"state":"open","number":4}]);
    for host in ["gitverse.ru", "codeberg.org"] {
        run(host, vec![ok(rows.clone())], |c, f| {
            let mut scan = gitea::Scan::default();
            for (source, num) in [("bob/app", 3), ("sam/app", 4)] {
                assert_eq!(
                    scan.discover(c, "refs/heads/x", source, false)
                        .unwrap()
                        .unwrap()["number"],
                    num
                )
            }
            assert_eq!(f.calls.lock().unwrap().len(), 1)
        })
    }
}
#[test]
fn status_only() {
    assert_eq!(
        gitverse::combined(HEAD, &json!({"state":"pending","statuses":[]})).state(),
        Check::Neutral
    );
    assert_eq!(
        gitea::combined(
            HEAD,
            &json!({"total_count":2,"statuses":[{"status":"success"}]})
        )
        .state(),
        Check::Unknown
    )
}
#[test]
fn linked_source() {
    let mr = json!({"iid":1,"state":"opened","source_branch":"x","source_project_id":3,"target_project_id":5});
    run("gitlab.com", vec![ok(json!([mr])), ok(mr)], |c, f| {
        let w = gitlab::Checkout {
            branch: "refs/heads/x",
            head: HEAD,
            default_branch: "main",
            source: 3,
            target: 5,
            rebase_equivalent: false,
        };
        assert_eq!(gitlab::discover(c, &w).unwrap().unwrap()["project_id"], 5);
        assert!(f.calls.lock().unwrap()[0].1.contains("team%2Fapp"))
    })
}
#[test]
fn strict_mr_merge() {
    let row = json!({"iid":7,"sha":HEAD,"state":"opened","detailed_merge_status":"mergeable"});
    run(
        "gitlab.com",
        vec![ok(row.clone()), ok(row), ok(json!({}))],
        |c, f| {
            assert!(
                gitlab::merge(c, 7, HEAD, &roll(vec![Check::Queued]), gitlab::Merge::Merge)
                    .is_err()
            );
            gitlab::merge(c, 7, HEAD, &roll(vec![]), gitlab::Merge::Squash).unwrap();
            let calls = f.calls.lock().unwrap();
            assert_eq!(calls[2].0, Verb::Put);
            assert_eq!(
                serde_json::from_slice::<Value>(&calls[2].3).unwrap()["sha"],
                HEAD
            )
        },
    )
}
#[test]
fn child_jobs() {
    run(
        "gitlab.com",
        vec![
            ok(json!([])),
            ok(
                json!([{"name":"deploy","downstream_pipeline":{"id":4,"web_url":"https://gitlab.com/sub/group/app/-/pipelines/4"}}]),
            ),
            ok(json!([{"id":2,"name":"deploy","status":"failed","allow_failure":true}])),
        ],
        |c, _| {
            let g =
                gitlab::pipeline::graph(c, &json!({"id":1,"sha":HEAD,"status":"success"}), HEAD)
                    .unwrap();
            assert_eq!(g.jobs.len(), 1);
            assert_eq!(g.jobs[0].project.as_deref(), Some("sub/group/app"));
            assert_eq!(g.jobs[0].check, Check::OptionalFailure)
        },
    )
}

#[test]
fn final_attention_once() {
    let mut w = Watch::default();
    let r = roll(vec![Check::Failed]);
    let send = |w: &mut Watch| w.outcome("review", "owner", "run", &r, Some(b"failure"));
    let event = send(&mut w).unwrap();
    assert!(event.notify);
    assert_eq!(event.kind.key(), "ci");
    assert!(send(&mut w).is_none())
}
#[test]
fn stopped_stack() {
    let steps = stack("main", &[(1, "a", "main"), (2, "b", "a")]).unwrap();
    let mut calls = 0;
    assert!(
        run_stack(
            &steps,
            |_| Ok((HEAD.into(), HEAD.into(), roll(vec![Check::Failed]))),
            |_, _| {
                calls += 1;
                Ok(())
            }
        )
        .is_err()
    );
    assert_eq!(calls, 0)
}
#[test]
fn stale_completed_hidden() {
    let mr = json!({"iid":1,"state":"merged","source_branch":"x","source_project_id":3,"target_project_id":5});
    run(
        "gitlab.com",
        vec![ok(json!([mr])), ok(mr), ok(json!([]))],
        |c, _| {
            let w = gitlab::Checkout {
                branch: "x",
                head: HEAD,
                default_branch: "main",
                source: 3,
                target: 5,
                rebase_equivalent: false,
            };
            assert!(gitlab::discover(c, &w).unwrap().is_none())
        },
    )
}
