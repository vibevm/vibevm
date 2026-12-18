#![deny(unsafe_code)]

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) struct LanguageId(String);

impl LanguageId {
    pub(crate) fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LanguageChoice {
    #[default]
    Auto,
    Plain,
    Use(LanguageId),
}

#[derive(Clone, Debug)]
pub(crate) struct LanguageDescriptorV1 {
    pub(crate) id: LanguageId,
    pub(crate) display_name: String,
    pub(crate) aliases: Vec<String>,
    pub(crate) exact_names: Vec<String>,
    pub(crate) suffixes: Vec<String>,
    pub(crate) shebangs: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RegistrationHandle(pub(super) u64);
