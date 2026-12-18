use crate::{Action, ActionAddr, BindingPolicy, Registry, RegistryError, gate};

/// Registration authority limited to one package and its subgroups.
pub struct ExtensionActionRegistrar<'a> {
    registry: &'a mut Registry,
    prefix: String,
}
impl Registry {
    pub fn for_extension(
        &mut self,
        pkg_group: &str,
        pkg_name: &str,
    ) -> Result<ExtensionActionRegistrar<'_>, RegistryError> {
        ActionAddr::new(pkg_group, pkg_name)?;
        Ok(ExtensionActionRegistrar {
            registry: self,
            prefix: format!("ext.{pkg_group}.{pkg_name}"),
        })
    }
}
impl ExtensionActionRegistrar<'_> {
    pub fn register(&mut self, action: Action) -> Result<(), RegistryError> {
        let addr = action.addr();
        if !addr
            .group()
            .strip_prefix(&self.prefix)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('.'))
        {
            return Err(RegistryError::NamespaceViolation {
                addr: addr.clone(),
                expected_prefix: self.prefix.clone(),
            });
        }
        if action.policy() == BindingPolicy::Protected {
            return Err(RegistryError::ProtectedExtensionAction { addr: addr.clone() });
        }
        let p = action.presentation();
        for (field, msg) in [("name", p.name()), ("description", p.description())] {
            if let Some(reason) = gate::illegible_reason(msg.default_en()) {
                return Err(RegistryError::IllegibleExtensionAction {
                    addr: addr.clone(),
                    reason: format!("{field} is {reason}"),
                });
            }
        }
        self.registry.register(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionScope, InvokeOutcome};
    fn action(
        group: &str,
        name: &'static str,
        desc: &'static str,
        policy: BindingPolicy,
    ) -> Action {
        Action::builder(ActionAddr::new(group, "sync").unwrap(), name, desc)
            .policy(policy)
            .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
            .unwrap()
    }
    #[test]
    fn defaults_and_custom_scope() {
        let default = Action::builder(
            ActionAddr::new("ext.com.acme.jira", "sync").unwrap(),
            "Sync",
            "Sync issues",
        )
        .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap();
        assert_eq!(default.policy(), BindingPolicy::Rebindable);
        assert_eq!(default.scope(), &ActionScope::everywhere());
        assert!(default.scope().is_global && !default.scope().accepts_text_input);
        let label = default.scope().label.clone();
        let screen = ActionScope::screen("board", label.clone());
        assert!(!screen.is_global && !screen.accepts_text_input);
        let input = ActionScope::text_input("filter", label);
        assert!(!input.is_global && input.accepts_text_input);
        let open = Action::builder(
            ActionAddr::new("ext.com.acme.jira.board", "open").unwrap(),
            "Open",
            "Open board",
        )
        .scope(input.clone())
        .policy(BindingPolicy::ReadOnly)
        .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
        .unwrap();
        assert_eq!(open.scope(), &input);
        assert_eq!(open.policy(), BindingPolicy::ReadOnly);
        let mut reg = Registry::new();
        let mut ext = reg.for_extension("com.acme", "jira").unwrap();
        ext.register(default).unwrap();
        ext.register(open).unwrap();
        assert!(matches!(
            ext.register(action(
                "ext.com.acme.jira",
                "Sync",
                "Sync issues",
                BindingPolicy::Rebindable
            )),
            Err(RegistryError::Collision { .. })
        ));
        assert_eq!(reg.len(), 2);
    }
    #[test]
    fn denies_foreign_protected_and_placeholder_actions() {
        let mut reg = Registry::new();
        for (group, name) in [
            ("", "jira"),
            ("com", ""),
            ("Com", "jira"),
            ("com..acme", "jira"),
            ("com", "Jira"),
        ] {
            assert!(reg.for_extension(group, name).is_err());
        }
        let mut ext = reg.for_extension("com.acme", "jira").unwrap();
        for group in [
            "core",
            "vibe",
            "vibe.files",
            "ext.com.acme.jirax",
            "ext.com.acme.other",
        ] {
            assert!(matches!(
                ext.register(action(
                    group,
                    "Sync",
                    "Sync issues",
                    BindingPolicy::Rebindable
                )),
                Err(RegistryError::NamespaceViolation { .. })
            ));
        }
        let group = "ext.com.acme.jira";
        assert!(matches!(
            ext.register(action(
                group,
                "Sync",
                "Sync issues",
                BindingPolicy::Protected
            )),
            Err(RegistryError::ProtectedExtensionAction { .. })
        ));
        for (name, desc) in [("TODO", "Sync issues"), ("Sync", "FIXME later")] {
            assert!(matches!(
                ext.register(action(group, name, desc, BindingPolicy::Rebindable)),
                Err(RegistryError::IllegibleExtensionAction { .. })
            ));
        }
        assert!(reg.is_empty());
    }
}
