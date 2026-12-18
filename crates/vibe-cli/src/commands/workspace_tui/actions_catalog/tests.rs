use super::*;
#[test]
fn catalogue_gates() {
    let b = WorkspaceActionBundle::build();
    println!("{} actions", b.registry.len());
    vibe_actions::gate::legibility(&b.registry).unwrap();
    vibe_actions::gate::reachable(&b.registry).unwrap();
    let conflicts = vibe_actions::gate::no_default_same_scope_conflicts(&b.registry, &b.keymap);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    for a in b.registry.iter() {
        for m in [
            a.presentation().name(),
            a.presentation().description(),
            &a.scope().label,
        ] {
            assert!(b.ru.lookup(m.key()).is_some_and(|s| !s.is_empty()));
        }
    }
}
