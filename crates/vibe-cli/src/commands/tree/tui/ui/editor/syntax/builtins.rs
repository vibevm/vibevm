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
            "builtin.python" => tree_sitter_python::LANGUAGE,
            "builtin.java" => tree_sitter_java::LANGUAGE,
            "builtin.kotlin" => tree_sitter_kotlin_ng::LANGUAGE,
            "builtin.c" => tree_sitter_c::LANGUAGE,
            "builtin.cpp" => tree_sitter_cpp::LANGUAGE,
            "builtin.bash" => tree_sitter_bash::LANGUAGE,
            "builtin.toml" => tree_sitter_toml_ng::LANGUAGE,
            "builtin.yaml" => tree_sitter_yaml::LANGUAGE,
            "builtin.json" => tree_sitter_json::LANGUAGE,
            "builtin.xml" => tree_sitter_xml::LANGUAGE_XML,
            "builtin.dtd" => tree_sitter_xml::LANGUAGE_DTD,
            "builtin.html" => tree_sitter_html::LANGUAGE,
            "builtin.css" => tree_sitter_css::LANGUAGE,
            "builtin.sql" => tree_sitter_sequel::LANGUAGE,
            "builtin.containerfile" => tree_sitter_containerfile::LANGUAGE,
            "builtin.diff" => tree_sitter_diff::LANGUAGE,
            _ => return None,
        }
        .into(),
    )
}

const BRACKETS: &str = r#"["(" ")" "[" "]" "{" "}"] @punctuation.bracket"#;
const DELIMITERS: &str = r#"["," ";" "." ":"] @punctuation.delimiter"#;
const C_EXTRA: &str = r#"[(true) (false)] @constant.builtin
[">=" "<=" "<<" ">>" "/" "%" "!" "~" "^" "|" "?" ":" "*=" "/=" "%=" "&=" "|=" "^=" "<<=" ">>=" "..."] @operator
["[[" "]]"] @punctuation.bracket
["," "::"] @punctuation.delimiter"#;
const JAVA_EXTRA: &str = r#"["=" "==" "!=" "<" "<=" ">" ">=" "&&" "||" "!" "+" "-" "*" "/" "%"
    "+=" "-=" "*=" "/=" "%=" "&" "|" "^" "~" "<<" ">>" ">>>" "++" "--" "?" ":" "->"
    "&=" "|=" "^=" "<<=" ">>=" ">>>=" "..."] @operator
["," ";" "." "::"] @punctuation.delimiter"#;
const JS_EXTRA: &str = r#"["?" "..."] @operator
":" @punctuation.delimiter"#;
const BASH_EXTRA: &str = r#"["[[" "]]" "((" "))" "$(" "${" "$((" "$["] @punctuation.bracket
[";" ";;" ";&" ";;&" ","] @punctuation.delimiter
["=" "==" "!=" "=~" "||" "&" "!" "<<" "<<<" "<<-" "|&" "&>" "&>>" ">&" "<&" ">|"
    "+" "-" "*" "/" "%" "**" "++" "--" "<=" ">=" "^" "~" "?" ":" "+=" "-=" "*=" "/="
    "%=" "**=" "<<=" ">>=" "&=" "|=" "^="] @operator
((command_name) @constant.builtin (#any-of? @constant.builtin "true" "false"))"#;

const JSON: &str = r#"(pair key: (string) @type)
(string) @string"#;

const YAML: &str = r#"(block_mapping_pair key: (flow_node [(double_quote_scalar) (single_quote_scalar)] @type))
(flow_pair key: (flow_node [(double_quote_scalar) (single_quote_scalar)] @type))
(block_mapping_pair key: (flow_node (plain_scalar (_) @type)))
(flow_pair key: (flow_node (plain_scalar (_) @type)))
(block_mapping_pair key: (block_node (block_scalar) @type))
[(single_quote_scalar) (double_quote_scalar) (string_scalar) (block_scalar)] @string"#;

const TOML: &str = r#"(table [(bare_key) (quoted_key) (dotted_key)] @markup.heading)
(table_array_element [(bare_key) (quoted_key) (dotted_key)] @markup.heading)
(pair [(bare_key) (quoted_key) (dotted_key)] @type)
(string) @string"#;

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
        "builtin.typescript" => &[TS, JS, JS_EXTRA],
        "builtin.tsx" => &[TS, JSX, JS, JS_EXTRA],
        "builtin.go" => &[
            tree_sitter_go::HIGHLIGHTS_QUERY,
            BRACKETS,
            DELIMITERS,
            r#"["&^" "&^="] @operator"#,
        ],
        "builtin.python" => &[
            tree_sitter_python::HIGHLIGHTS_QUERY,
            BRACKETS,
            DELIMITERS,
            r#""@" @operator"#,
        ],
        "builtin.java" => &[tree_sitter_java::HIGHLIGHTS_QUERY, BRACKETS, JAVA_EXTRA],
        "builtin.kotlin" => &[include_str!("kotlin_highlights.scm")],
        "builtin.c" => &[tree_sitter_c::HIGHLIGHT_QUERY, BRACKETS, C_EXTRA],
        "builtin.cpp" => &[
            tree_sitter_c::HIGHLIGHT_QUERY,
            tree_sitter_cpp::HIGHLIGHT_QUERY,
            BRACKETS,
            C_EXTRA,
            r#"["<=>" "->*" ".*"] @operator"#,
        ],
        "builtin.bash" => &[tree_sitter_bash::HIGHLIGHT_QUERY, BRACKETS, BASH_EXTRA],
        "builtin.toml" => &[
            TOML,
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY
                .split_once("; Literals")
                .expect("pinned TOML literals section")
                .1,
        ],
        "builtin.yaml" => &[YAML, tree_sitter_yaml::HIGHLIGHTS_QUERY],
        "builtin.json" => &[
            JSON,
            tree_sitter_json::HIGHLIGHTS_QUERY,
            r#"["{" "}" "[" "]"] @punctuation.bracket
["," ":"] @punctuation.delimiter"#,
        ],
        "builtin.xml" => &[tree_sitter_xml::XML_HIGHLIGHT_QUERY],
        "builtin.dtd" => &[tree_sitter_xml::DTD_HIGHLIGHT_QUERY],
        "builtin.html" => &[
            tree_sitter_html::HIGHLIGHTS_QUERY,
            "(quoted_attribute_value) @string",
            tree_sitter_html::INJECTIONS_QUERY,
            r#""=" @operator"#,
        ],
        "builtin.css" => &[
            tree_sitter_css::HIGHLIGHTS_QUERY,
            r#"["[" "]"] @punctuation.bracket
"|" @operator"#,
        ],
        "builtin.sql" => &[
            tree_sitter_sequel::HIGHLIGHTS_QUERY,
            r#"[(keyword_asc) (keyword_desc)] @keyword
(keyword_null) @constant.builtin
["[" "]"] @punctuation.bracket
[":" "::"] @operator"#,
        ],
        "builtin.containerfile" => &[
            tree_sitter_containerfile::HIGHLIGHTS_QUERY,
            r#"["[" "]"] @punctuation.bracket
["," ":"] @punctuation.delimiter
"=" @operator"#,
        ],
        "builtin.diff" => &[tree_sitter_diff::HIGHLIGHTS_QUERY],
        "builtin.javascript" => &[JSX, JS, JS_EXTRA],
        _ => unreachable!("grammar checked before query lookup"),
    };
    let query = Arc::new(Query::new(language, &parts.join("\n"))?);
    queries.insert(id.as_str().to_owned(), query.clone());
    Ok(query)
}

pub(super) fn token(name: &str) -> Option<SyntaxToken> {
    use SyntaxToken::*;
    match name {
        "function.method" => return Some(Method),
        "string.escape" => return Some(Escape),
        "markup.heading" => return Some(Heading),
        "markup.link" => return Some(Link),
        "markup.raw" => return Some(String),
        "tag.error" => return None,
        _ => {}
    }
    Some(match name.split('.').next()? {
        "function" => Function,
        "type" | "constructor" => Type,
        "variable" | "property" | "label" | "parameter" | "field" => Variable,
        "constant" | "boolean" => Constant,
        "keyword" | "conditional" | "storageclass" => Keyword,
        "string" => String,
        "escape" => Escape,
        "comment" => Comment,
        "number" | "float" => Number,
        "attribute" => Attribute,
        "operator" => Operator,
        "punctuation" | "delimiter" => Punctuation,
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
