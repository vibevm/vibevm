use crate::{MessageKey, Msg};

pub const EXTENSION_DEFAULT_WEIGHT: u32 = 0;
pub const BUILTIN_DEFAULT_WEIGHT: u32 = 10;
pub const USER_OVERRIDE_WEIGHT: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActionScope {
    pub id: &'static str,
    pub label: Msg,
    pub is_global: bool,
    pub accepts_text_input: bool,
}
impl ActionScope {
    pub fn everywhere() -> Self {
        Self::global(
            "everywhere",
            Msg::new(MessageKey::new("scope.everywhere"), "Everywhere"),
        )
    }
    pub fn global(id: &'static str, label: Msg) -> Self {
        Self {
            is_global: true,
            ..Self::screen(id, label)
        }
    }
    pub fn screen(id: &'static str, label: Msg) -> Self {
        Self {
            id,
            label,
            is_global: false,
            accepts_text_input: false,
        }
    }
    pub fn text_input(id: &'static str, label: Msg) -> Self {
        Self {
            accepts_text_input: true,
            ..Self::screen(id, label)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BindingPolicy {
    #[default]
    Rebindable,
    Protected,
    ReadOnly,
}
