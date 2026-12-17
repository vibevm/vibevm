#![deny(unsafe_code)]

use super::LanguageId;
use crate::commands::tree::tui::theme::SyntaxToken;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};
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

pub(super) fn query(id: &LanguageId, language: &Language) -> Result<Arc<Query>, QueryError> {
    use tree_sitter_javascript::{HIGHLIGHT_QUERY as JS, JSX_HIGHLIGHT_QUERY as JSX};
    use tree_sitter_typescript::HIGHLIGHTS_QUERY as TS;
    static QUERIES: OnceLock<Mutex<HashMap<String, Arc<Query>>>> = OnceLock::new();
    let mut queries = QUERIES.get_or_init(Mutex::default).lock().unwrap();
    if let Some(query) = queries.get(id.as_str()) {
        return Ok(query.clone());
    }
    let parts: &[&str] = match id.as_str() {
        "builtin.rust" => &[
            tree_sitter_rust::HIGHLIGHTS_QUERY,
            // The identifier node also covers scoped names and call targets.
            r#"((identifier) @type (#match? @type "^[A-Z]"))"#,
            r#"((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))"#,
            r#"["=" "==" "!=" "<" "<=" ">" ">=" "&&" "||" "!" "+" "-" "*" "/" "%"
                "+=" "-=" "*=" "/=" "%=" "&" "|" "^" "<<" ">>" "&=" "|=" "^=" "<<=" ">>="
                "=>" "->" ".." "..=" "?"] @operator"#,
            "(char_literal) @string\n(boolean_literal) @constant.builtin\n[(integer_literal) (float_literal)] @number",
        ],
        "builtin.typescript" => &[TS, JS],
        "builtin.tsx" => &[TS, JSX, JS],
        "builtin.go" => &[
            tree_sitter_go::HIGHLIGHTS_QUERY,
            r#"["(" ")" "[" "]" "{" "}"] @punctuation.bracket"#,
        ],
        _ => &[JSX, JS],
    };
    let query = Arc::new(Query::new(language, &parts.join("\n"))?);
    queries.insert(id.as_str().to_owned(), query.clone());
    Ok(query)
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
