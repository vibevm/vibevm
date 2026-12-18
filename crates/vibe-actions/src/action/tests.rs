use super::*;
use crate::invoke::InvokeOutcome;

fn addr() -> ActionAddr {
    ActionAddr::parse("action://vibe.tree/copy.markdown").unwrap()
}

fn minimal() -> ActionBuilder {
    Action::builder(
        addr(),
        "Copy as Markdown",
        "Copy the selected node as a Markdown link",
    )
}

#[test]
fn builder_produces_a_well_formed_action() {
    let action = minimal()
        .build(|_c, _v| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap();
    assert_eq!(action.addr(), &addr());
    assert_eq!(
        action.presentation().name().default_en(),
        "Copy as Markdown"
    );
    assert_eq!(action.capability(), Capability::Safe); // default
    assert!(action.params().is_empty());
}

#[test]
fn name_key_is_derived_from_the_address() {
    let action = minimal()
        .build(|_c, _v| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap();
    assert_eq!(
        action.presentation().name().key().as_str(),
        "action.vibe.tree/copy.markdown.name"
    );
    assert_eq!(
        action.presentation().description().key().as_str(),
        "action.vibe.tree/copy.markdown.description"
    );
}

// Presence of name/description/invoke is now enforced by the construction
// signature, so the absence tests (MissingName / MissingDescription /
// MissingInvoke) are gone — only the value check (EmptyPresentation) is
// exercised below.

#[test]
fn build_rejects_an_empty_name() {
    let err = Action::builder(addr(), "   ", "desc")
        .build(|_c, _v| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap_err();
    assert!(matches!(
        err,
        ActionBuildError::EmptyPresentation { field: "name", .. }
    ));
}

#[test]
fn build_rejects_an_empty_description() {
    let err = Action::builder(addr(), "Copy", "   ")
        .build(|_c, _v| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap_err();
    assert!(matches!(
        err,
        ActionBuildError::EmptyPresentation {
            field: "description",
            ..
        }
    ));
}

#[test]
fn resolve_produces_an_immutable_snapshot() {
    let action = minimal()
        .build(|_c, _v| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap();
    let cat = Catalogue::new("en");
    let snap = action.resolve(&Ctx::new(), &cat);
    assert_eq!(snap.addr, addr());
    assert_eq!(snap.name.value(), "Copy as Markdown");
    assert_eq!(snap.name.original_en(), "Copy as Markdown");
    assert!(snap.enablement.enabled); // default predicate
}

#[test]
fn capabilities_are_ordered() {
    assert!(Capability::Safe < Capability::Mutating);
    assert!(Capability::Mutating < Capability::Dangerous);
}
