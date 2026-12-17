//! Editor syntax highlighting.

#![deny(unsafe_code)]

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
