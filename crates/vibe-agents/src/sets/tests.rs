#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#sets");
use super::*;
use crate::*;
fn key(host: &str) -> HostQualifiedId {
    HostQualifiedId {
        host: host.into(),
        id: "same".into(),
    }
}
#[test]
fn permanent_default_and_manual_order() {
    let mut s = SetStore::default();
    assert_eq!(s.sets()[0].title(true), "Закреплённые");
    assert_eq!(s.sets()[0].title(false), "Pinned");
    assert!(s.delete(PINNED).is_err());
    let id = s.create("Group").unwrap();
    s.rename(&id, "Team").unwrap();
    let [a, b, c] = [
        SetMember::Agent(key("a")),
        SetMember::Worktree(key("b")),
        SetMember::Chat(key("c")),
    ];
    for m in [&a, &b, &c, &a] {
        s.add(&id, m.clone()).unwrap()
    }
    s.move_member(&id, 2, 0).unwrap();
    assert_eq!(s.sets()[1].members, [c.clone(), a, b]);
    assert!(s.move_member(&id, 0, 3).is_err());
    s.remove(&id, &c).unwrap();
    assert_eq!(s.sets()[1].members.len(), 2);
    s.delete(&id).unwrap();
    assert_eq!(s.sets().len(), 1)
}
#[test]
fn ambiguous_selector_never_changes_members() {
    let mut s = SetStore::default();
    let before = s.clone();
    let catalog = [
        SetMember::Chat(key("local")),
        SetMember::Chat(key("remote")),
    ];
    assert!(
        SetMember::resolve("same", None, &catalog)
            .and_then(|m| s.add(PINNED, m))
            .is_err()
    );
    assert!(s.add(PINNED, SetMember::Chat(key(""))).is_err());
    assert_eq!(before, s);
    assert_eq!(
        SetMember::resolve("same", Some(&"remote".into()), &catalog).unwrap(),
        catalog[1]
    )
}
#[test]
fn atomic_replace_and_phone_projection() {
    let tmp = tempfile::TempDir::new().unwrap();
    let path = tmp.path().join("sets.json");
    let mut s = SetStore::load(&path).unwrap();
    s.save(&path).unwrap();
    let id = s.create("Team").unwrap();
    s.toggle_collapsed(&id).unwrap();
    s.set_phone_default(Some(PINNED)).unwrap();
    s.set_phone_default(Some(&id)).unwrap();
    s.save(&path).unwrap();
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    assert_eq!(SetStore::load(&path).unwrap(), s);
    let view: PhoneSetView =
        serde_json::from_value(serde_json::to_value(s.phone_view()).unwrap()).unwrap();
    assert_eq!(view.selector, View::OnlySet(id));
    assert!(!view.sets[0].phone_default);
    assert!(view.sets[1].collapsed);
    std::fs::write(&path, "{}").unwrap();
    assert!(SetStore::load(&path).is_err())
}
#[test]
fn overlap_and_optional_duplicate_placement_count_once() {
    let mut e = StatusEngine::default();
    for id in ["one", "two"] {
        e.register(
            PaneOwner {
                id: id.into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: "wt".into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: id.into(),
                structured: false,
                local: true,
            },
            1,
        );
    }
    let mut rows = e.snapshot().rows;
    for r in &mut rows {
        r.attention_state = AttentionState::Asking
    }
    let mut s = SetStore::default();
    let id = s.create("Team").unwrap();
    for set in [PINNED, &id] {
        s.add(set, SetMember::agent(&rows[0])).unwrap()
    }
    for dup in [false, true] {
        s.show_pinned_in_groups = dup;
        let v = s.resolve_visible_groups(&View::All, &rows, |_| true);
        assert_eq!((v.total, v.waiting, v.bands.len()), (2, 2, 2));
        assert_eq!(
            v.groups[&RailGroup::WaitingForYou].len(),
            1 + usize::from(dup)
        )
    }
    let v = s.resolve_visible_groups(&View::OnlySet(id), &rows, |_| true);
    assert_eq!((v.waiting, v.outside_set_summary), (1, 1));
    assert!(v.groups.is_empty())
}
