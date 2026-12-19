#![deny(unsafe_code)]
use super::remote_modal::format_remote_error;

#[test]
fn step0_api_surface_witness() {
    let _fmt: fn(&str, &str, &vibe_wt::WtError) -> (String, String, String) = format_remote_error;
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::Tier;
use UiLang::En;
use history_ops::Rewrite;
use tests_screen::{git, key, loaded, repo, snapshot, wait};
use vibe_wt::replay_core::*;

fn view(s: &LogScreenState) -> String {
    snapshot(s, 120, 36, En, Tier::T3)
}
fn check(s: &LogScreenState, labels: &[&str]) {
    let text = view(s);
    for label in labels {
        assert!(text.contains(label), "missing {label}: {text}");
    }
    assert!(!text.contains("Replay onto"));
}
fn prepare(s: &mut LogScreenState, req: Request) {
    s.enqueue(req);
    wait(s, |s| matches!(s.overlay, Some(Overlay::HistoryDanger(_))));
}
#[test]
fn sibling_refusal_modal_shows_wt_place_close_only_and_hides_mode_and_undo() {
    let tmp = repo();
    let other = tempfile::tempdir().unwrap();
    let p = other.path();
    git(
        tmp.path(),
        &["worktree", "add", "--force", p.to_str().unwrap(), "main"],
    );
    let mut s = loaded(p);
    let target = git(p, &["rev-parse", "HEAD~"]);
    for k in [K::Enter, K::Esc] {
        prepare(
            &mut s,
            Request::InspectRewriteSafety(Rewrite::Reset(target.clone())),
        );
        assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Close ]"));
        assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Close ]"));
        check(
            &s,
            &[
                "Cannot reset branch",
                "main is also open in wt0 — resetting it here would change that worktree.",
                "Do it in wt0, or switch wt0 to another branch.",
                "[ Close ]",
                "Enter: close · Esc: close",
            ],
        );
        for bad in [
            "Mixed",
            "DANGER ZONE",
            "[ Cancel ]",
            "[ Reset branch ]",
            "Ctrl+Z",
        ] {
            assert!(!view(&s).contains(bad));
        }
        let ru = snapshot(&s, 120, 36, UiLang::Ru, Tier::T3);
        assert!(!snapshot(&s, 120, 36, UiLang::Ru, Tier::T3).contains("> [ Закрыть ]"));
        assert!(snapshot(&s, 120, 36, UiLang::Ru, Tier::T0).contains("> [ Закрыть ]"));
        assert!(ru.contains("[ Закрыть ]") && ru.contains("Enter: закрыть · Esc: закрыть"));
        key(&mut s, K::Right);
        key(&mut s, k);
        assert!(!s.captures());
    }
    assert_ne!(git(p, &["rev-parse", "HEAD"]), target);
}
#[test]
fn remote_error_diagnostics_cover_causes_and_v_opens_redacted_details() {
    let secret = "https://user:pass@example.org/private?query#fragment";
    for (reason, expected) in [
        ("Connection timed out", "server unreachable or timed out"),
        (
            "terminal prompts disabled",
            "ssh-agent or credential helper",
        ),
        ("repository not found", "repository not found"),
        ("[rejected] non-fast-forward", "Pull first, then push"),
        ("stale info", "Fetch and review again"),
        ("offline", "--offline"),
        ("remote-cancelled", "operation cancelled"),
        ("reviewed branch or commit changed", "review again"),
        (
            "timed out; result uncertain",
            "reconcile with vwt fetch before retrying",
        ),
    ] {
        let err = vibe_wt::WtError::MergePrecondition {
            reason: format!("{reason}: {secret} ../hidden.git"),
        };
        let (en, ru, raw) = format_remote_error("Push", secret, &err);
        assert!(
            en.contains(expected) && en.contains("F2: actions · v: details"),
            "{en}"
        );
        for bad in ["user:pass", "query", "fragment", "hidden", "private"] {
            assert!(!format!("{en}{ru}{raw}").contains(bad));
        }
    }
    let tmp = repo();
    git(tmp.path(), &["remote", "add", "origin", "../hidden.git"]);
    let mut s = loaded(tmp.path());
    s.history(modals::History::Fetch, false);
    wait(&mut s, |s| !s.remote_busy);
    check(&s, &["Fetch from origin failed:", "v: details"]);
    let raw = s.last_remote_error_output.clone().unwrap();
    assert!(raw.contains("fatal:") && !raw.contains("hidden"), "{raw}");
    key(&mut s, K::Char('v'));
    assert!(matches!(&s.overlay,Some(Overlay::GitOutput(text,0)) if text==&raw));
    check(&s, &["fatal:"]);
    key(&mut s, K::Esc);
    s.invalidate_remote();
    s.accept(
        0,
        Reply::Remote {
            op_id: 0,
            root: tmp.path().into(),
            result: RemoteReply::Error("old".into(), "old".into(), raw),
        },
    );
    assert!(s.last_remote_error_output.is_none());
}
fn review(s: &mut LogScreenState, plan: &RebasePlan) {
    s.overlay = Some(Overlay::RebaseEditor(rebase_modal::RebaseEditorModal::new(
        plan.onto_oid.clone(),
        "main".into(),
        plan.steps.clone(),
        vec![],
    )));
    s.handle(&tests_screen::event(K::Char('s'), M::CONTROL), false, En);
    wait(s, |s| matches!(s.overlay, Some(Overlay::HistoryDanger(_))));
}
fn plan(p: &Path) -> RebasePlan {
    for msg in ["second", "third"] {
        std::fs::write(p.join(msg), msg).unwrap();
        git(p, &["add", msg]);
        git(p, &["commit", "-qm", msg]);
    }
    let steps = [
        ("HEAD~2", RebaseAction::Pick),
        ("HEAD~", RebaseAction::Drop),
        ("HEAD", RebaseAction::Pick),
    ]
    .into_iter()
    .map(|(rev, action)| RebaseStep {
        oid: git(p, &["rev-parse", rev]),
        action,
        new_message: None,
    })
    .collect();
    RebasePlan {
        onto_oid: git(p, &["rev-parse", "HEAD~3"]),
        steps,
        allow_pushed: false,
    }
}
#[test]
fn drop_squash_rebase_and_abort_confirmations_show_human_subjects_not_replay_onto() {
    let tmp = repo();
    let p = tmp.path();
    let mut plan = plan(p);
    let mut s = loaded(p);
    let ids = plan.steps.iter().map(|x| x.oid.clone()).collect::<Vec<_>>();
    let second = short(&ids[1]);
    let third = short(&ids[2]);
    prepare(
        &mut s,
        Request::InspectRewriteSafety(Rewrite::DropSelected(vec![ids[1].clone()])),
    );
    check(&s, &[&format!("Drop {second} second from main?")]);
    key(&mut s, K::Esc);
    prepare(
        &mut s,
        Request::WithMessage(Rewrite::Squash(ids[1..].to_vec()), "combined".into()),
    );
    check(
        &s,
        &[
            "Squash 2 commits into one?",
            &format!("  {second} second"),
            &format!("  {third} third"),
            "Message: combined",
        ],
    );
    key(&mut s, K::Esc);
    review(&mut s, &plan);
    check(
        &s,
        &[
            "Rebase main: 3 commits → 2",
            "  tip",
            "  third",
            &format!("Dropped: {second} second"),
        ],
    );
    key(&mut s, K::Esc);
    plan.steps[0].action = RebaseAction::Edit;
    start_interactive_rebase(p, &plan).unwrap();
    let mut s = loaded(p);
    s.history(modals::History::Abort, false);
    wait(&mut s, |s| s.captures());
    check(
        &s,
        &[
            "Abort interactive rebase on main?",
            &format!("Returns main to {third} third and discards in-progress rebase changes."),
            "Not reversible with Ctrl+Z (your original branch commit is preserved).",
        ],
    );
    assert_eq!(
        s.overlay.as_ref().unwrap().bar(En),
        "Left/Right: choose · Enter: confirm · Esc: cancel"
    );
}
#[test]
fn recovery_f2_preselects_recover_and_completed_rebase_strip() {
    let tmp = repo();
    let p = tmp.path();
    let mut plan = plan(p);
    let mut s = loaded(p);
    review(&mut s, &plan);
    key(&mut s, K::Right);
    key(&mut s, K::Enter);
    wait(&mut s, |s| !s.streaming && s.notice.is_some());
    check(&s, &["Rebased main: 3 commits → 2 · Ctrl+Z: undo"]);
    plan.steps.truncate(1);
    plan.steps[0].oid = git(p, &["rev-parse", "HEAD"]);
    plan.steps[0].action = RebaseAction::Edit;
    plan.onto_oid = git(p, &["rev-parse", "HEAD~"]);
    start_interactive_rebase(p, &plan).unwrap();
    let mut s = loaded(p);
    s.rebase_state.as_mut().unwrap().phase = RebasePhase::Finalizing;
    check(
        &s,
        &["Rebase was interrupted while finishing", "F2: recover"],
    );
    key(&mut s, K::F(2));
    assert!(matches!(s.overlay, Some(Overlay::Menu(0))));
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains(">Recover rebase"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains(">Recover rebase"));
    check(&s, &["  Recover rebase"]);
}
#[test]
fn push_default_focus_force_lost_commits_menu_f3_and_120_badges() {
    let tmp = repo();
    let p = tmp.path();
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-b", "main"]);
    git(
        p,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    git(p, &["push", "-u", "origin", "main"]);
    let old = git(p, &["rev-parse", "HEAD"]);
    git(p, &["commit", "--allow-empty", "-m", "outbound"]);
    let mut s = loaded(p);
    s.history(modals::History::Push, false);
    wait(&mut s, |s| !s.remote_busy);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Push ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Push ]"));
    check(&s, &["[ Push ]"]);
    key(&mut s, K::Esc);
    git(p, &["reset", "--soft", "HEAD~2"]);
    git(p, &["commit", "-m", "rewritten"]);
    s.history(modals::History::Push, false);
    wait(&mut s, |s| !s.remote_busy);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Cancel ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Cancel ]"));
    check(
        &s,
        &[
            "[ Cancel ]",
            &format!("1 commit on origin will be lost: {} tip", short(&old)),
        ],
    );
    assert!(!view(&s).contains("Expected remote commit:"));
    key(&mut s, K::Esc);
    key(&mut s, K::F(2));
    let menu = view(&s);
    assert!(
        !menu
            .lines()
            .find(|row| row.contains("Compare 2 selected commits"))
            .unwrap()
            .contains("F3")
    );
    assert!(
        menu.lines()
            .find(|row| row.contains("View commit diff"))
            .unwrap()
            .contains("F3")
    );
    git(p, &["checkout", "-qb", "feat/metrics"]);
    git(
        p,
        &[
            "commit",
            "--allow-empty",
            "-m",
            "long subject to reserve space in the table",
        ],
    );
    git(p, &["tag", "metrics"]);
    let mut s = loaded(p);
    let oid = s.commits[0].oid.clone();
    assert!(
        view(&s)
            .lines()
            .nth(4)
            .unwrap()
            .contains("[feat/metrics wt0]"),
        "{}",
        view(&s)
    );
    for r in s.refs.as_mut().unwrap().by_oid.get_mut(&oid).unwrap() {
        r.place_badge = None;
    }
    assert!(
        view(&s).lines().nth(4).unwrap().contains("[feat/metrics]"),
        "{}",
        view(&s)
    );
}
