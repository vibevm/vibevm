#![deny(unsafe_code)]
use serde_json::json;
use std::fs;
use vibe_wt::{
    cache::{Cache, observations::ReviewObservation},
    forge::{
        ci::{Check, Rollup},
        trackers::{Status, Tracker},
        workflow::State,
    },
};
fn review() -> ReviewObservation {
    ReviewObservation {
        number: 1,
        title: "Fix".into(),
        base: "main".into(),
        state: State::Closed,
        checks: Rollup {
            head: "a".repeat(40),
            complete: true,
            checks: vec![Check::Passed],
        },
        excerpt: String::new(),
    }
}
fn row() -> serde_json::Value {
    json!({"identifier":"DEV-42","title":"Fix ../../ parser", "state":{"type":"started"},"url":"https://linear.app/team/issue/DEV-42/fix"})
}
#[test]
fn hydration_expiry_and_corruption_are_local() {
    let d = tempfile::tempdir().unwrap();
    let cache = Cache::new(d.path());
    let issue = Tracker::Linear.parse(&row()).unwrap();
    assert!(cache.record_issue("o/r", 100, &issue));
    assert!(cache.record_review("o/r", "dev", 100, &review()));
    let fresh = Cache::new(d.path());
    assert_eq!(
        fresh
            .review("o/r", "dev", 110, 20)
            .unwrap()
            .0
            .checks
            .state(),
        Check::Passed
    );
    assert!(fresh.review("o/r", "dev", 120, 20).is_none());
    assert!(fresh.review("o/r", "dev", 99, 20).is_none());
    let bucket = fs::read_dir(d.path().join("vwt/cache/v1/pull-request"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let slot = bucket.join("00.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&slot).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::write(slot, b"not json").unwrap();
    assert!(fresh.review("o/r", "dev", 110, 20).is_none());
    assert_eq!(fresh.issue("o/r", "DEV-42", 110), Some(issue));
    assert!(fresh.issue("o/r", "DEV-42", 701).is_none());
    assert!(fresh.record_review("o/r", "dev", 111, &review()));
    assert!(fresh.review("o/r", "dev", 112, 20).is_some());
}
#[test]
fn inaccessible_store_is_disposable() {
    let d = tempfile::tempdir().unwrap();
    let blocker = d.path().join("vwt");
    fs::write(&blocker, b"keep").unwrap();
    let c = Cache::new(d.path());
    assert!(!c.record_review("o/r", "dev", 1, &review()));
    assert!(c.review("o/r", "dev", 1, 20).is_none());
    assert_eq!(fs::read(blocker).unwrap(), b"keep");
}
#[test]
fn linear_search_and_safe_seed() {
    let issue = Tracker::Linear
        .search("parser", &mut |url, body| {
            assert_eq!(url.as_str(), "https://api.linear.app/graphql");
            assert_eq!(
                body.unwrap()["variables"]["filter"]["title"]["containsIgnoreCase"],
                "parser"
            );
            Ok(json!({"data":{"issues":{"nodes":[row()]}}}))
        })
        .unwrap()
        .remove(0);
    assert_eq!(issue.status, Status::Active);
    assert_eq!(issue.seed().unwrap().branch, "issue/DEV-42-fix-parser");
    for url in [
        "https://linear.app.evil/team/issue/DEV-42",
        "https://x@linear.app/team/issue/DEV-42",
        "https://linear.app/team/issue/DEV-41",
    ] {
        let mut bad = row();
        bad["url"] = json!(url);
        assert!(Tracker::Linear.parse(&bad).is_err());
    }
}
#[test]
fn jira_list_and_detail_are_scoped() {
    let tracker = Tracker::Jira("https://site.example");
    let item = json!({"key":"DEV-1","fields":{"summary":"Test","status":{"statusCategory":{"key":"done"}}}});
    let list = tracker
        .list(&mut |_, _| Ok(json!({"issues":[item]})))
        .unwrap();
    let detail = tracker
        .detail("DEV-1", &mut |u, b| {
            assert_eq!(u.path(), "/rest/api/3/issue/DEV-1");
            assert!(b.is_none());
            Ok(item.clone())
        })
        .unwrap();
    assert_eq!(list, [detail.clone()]);
    assert_eq!(detail.status, Status::Done);
    assert_eq!(detail.url, "https://site.example/browse/DEV-1");
    assert!(tracker.detail("../DEV-1", &mut |_, _| panic!()).is_err());
    assert!(Tracker::Jira("http://site.example").parse(&item).is_err());
}

#[cfg(feature = "forge-http")]
#[test]
fn host_route_refusal_stops_transport() {
    use vibe_wt::forge::{ForgeError, HttpTransport, ReqwestTransport};
    let http = ReqwestTransport::routed(|_| Err(ForgeError::Offline));
    let url = "https://example.invalid/".parse().unwrap();
    assert!(matches!(
        http.get(&url, "application/json", None),
        Err(ForgeError::Offline)
    ));
}
