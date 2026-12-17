#![deny(unsafe_code)]

use super::LanguageId;
use crate::commands::tree::tui::theme::SyntaxToken;
use tree_sitter::{Language, Query, QueryError};

pub(super) fn grammar(id: &LanguageId) -> Option<Language> {
    Some(
        match id.as_str() {
            "builtin.rust" => tree_sitter_rust::LANGUAGE,
            "builtin.typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            "builtin.tsx" => tree_sitter_typescript::LANGUAGE_TSX,
            "builtin.go" => tree_sitter_go::LANGUAGE,
            "builtin.javascript" => tree_sitter_javascript::LANGUAGE,
            _ => return None,
        }
        .into(),
    )
}

pub(super) fn query(id: &LanguageId, language: &Language) -> Result<Query, QueryError> {
    use tree_sitter_javascript::{HIGHLIGHT_QUERY as JS, JSX_HIGHLIGHT_QUERY as JSX};
    use tree_sitter_typescript::HIGHLIGHTS_QUERY as TS;
    let parts: &[&str] = match id.as_str() {
        "builtin.rust" => &[
            tree_sitter_rust::HIGHLIGHTS_QUERY,
            r#"((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]*$"))"#,
            "(char_literal) @string\n(boolean_literal) @constant.builtin\n[(integer_literal) (float_literal)] @number",
        ],
        "builtin.typescript" => &[TS, JS],
        "builtin.tsx" => &[TS, JSX, JS],
        "builtin.go" => &[tree_sitter_go::HIGHLIGHTS_QUERY],
        _ => &[JSX, JS],
    };
    Query::new(language, &parts.join("\n"))
}

pub(super) fn token(name: &str) -> Option<SyntaxToken> {
    use SyntaxToken::*;
    if name == "function.method" {
        return Some(Method);
    }
    Some(match name.split('.').next()? {
        "function" => Function,
        "type" | "constructor" => Type,
        "variable" | "property" | "label" => Variable,
        "constant" => Constant,
        "keyword" => Keyword,
        "string" => String,
        "escape" => Escape,
        "comment" => Comment,
        "number" => Number,
        "attribute" => Attribute,
        "operator" => Operator,
        "punctuation" => Punctuation,
        "tag" => Tag,
        _ => return None,
    })
}

#[test]
fn all_core_queries_compile() {
    for (id, _) in super::LanguageRegistry::builtin_core().list_languages() {
        query(&id, &grammar(&id).unwrap()).unwrap_or_else(|e| panic!("{id:?}: {e:?}"));
    }
}
