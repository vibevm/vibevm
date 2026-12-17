//! Editor syntax highlighting.

#![deny(unsafe_code)]

mod builtins;
mod language;
mod protocol;
mod provider;
mod registry;
mod session;
mod worker;

#[allow(unused_imports)]
pub(crate) use self::{
    language::{LanguageChoice, LanguageDescriptorV1, LanguageId, RegistrationHandle},
    protocol::{SyntaxCacheView, TokenRun},
    provider::SyntaxDecorationProvider,
    registry::LanguageRegistry,
    session::SyntaxSession,
};

#[allow(dead_code)]
pub(crate) const THIRD_PARTY_SYNTAX_NOTICES: &str =
    include_str!("../../../../../../../THIRD-PARTY-SYNTAX-NOTICES.txt");

#[cfg(test)]
mod tests {
    use super::THIRD_PARTY_SYNTAX_NOTICES;

    #[test]
    fn includes_typescript_license() {
        assert!(THIRD_PARTY_SYNTAX_NOTICES.contains("tree-sitter-typescript"));
        assert!(THIRD_PARTY_SYNTAX_NOTICES.contains("Max Brunsfeld"));
    }
}

#[cfg(test)]
mod w1_engine_tests;

#[cfg(test)]
mod w1c_perf_fix_tests;
