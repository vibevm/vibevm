#![deny(unsafe_code)]
use regex::Regex;
use std::sync::LazyLock;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub light: u32,
    pub dark: u32,
}
type Entry = (String, String, Arc<[Token]>);
static CACHE: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub fn grammar(tag: &str) -> String {
    match tag.to_ascii_lowercase().as_str() {
        "arkts" | "ets" | "typescript" => "ts".into(),
        "javascript" => "js".into(),
        "python" => "py".into(),
        "rust" => "rs".into(),
        other => other.into(),
    }
}
/// None means paint the original bytes without syntax styles.
pub fn highlight(tag: &str, source: &str) -> Option<Arc<[Token]>> {
    let lang = grammar(tag);
    let hash = match lang.as_str() {
        "py" | "sh" | "bash" | "yaml" | "toml" | "ruby" => true,
        "rs" | "ts" | "js" | "json" | "tsx" | "jsx" | "c" | "cpp" | "java" | "go" | "css"
        | "sql" | "kotlin" | "swift" => false,
        _ => return None,
    };
    let cacheable = source.chars().take(32769).count() <= 32768;
    if cacheable
        && let Some((_, _, tokens)) = CACHE
            .lock()
            .ok()?
            .iter()
            .find(|(l, s, _)| l == &lang && s == source)
    {
        return Some(tokens.clone());
    }
    static HASH: LazyLock<Regex> = LazyLock::new(|| lexer("#"));
    static SLASH: LazyLock<Regex> = LazyLock::new(|| lexer("//"));
    let lexer = if hash { &HASH } else { &SLASH };
    let mut tokens = Vec::new();
    let mut emit = |s: &str, (light, dark)| {
        if !s.is_empty() {
            tokens.push(Token {
                text: s.to_owned(),
                light,
                dark,
            })
        }
    };
    let normal = (0x24292f, 0xe6edf3);
    for line in source.split_inclusive('\n') {
        let mut start = 0;
        if line
            .trim_end_matches(['\r', '\n'])
            .chars()
            .take(20001)
            .count()
            <= 20000
        {
            for m in lexer.find_iter(line) {
                let word = m.as_str();
                let colors = match word.as_bytes()[0] {
                    b'/' | b'#' => (0x57606a, 0x8b949e),
                    b'"' | b'\'' | b'`' => (0x0a3069, 0xa5d6ff),
                    b'0'..=b'9' => (0x0550ae, 0x79c0ff),
                    _ if keyword(&lang, word) => (0xcf222e, 0xff7b72),
                    _ => continue,
                };
                emit(&line[start..m.start()], normal);
                emit(word, colors);
                start = m.end();
            }
        }
        emit(&line[start..], normal)
    }
    let tokens: Arc<[Token]> = tokens.into();
    if cacheable {
        let mut cache = CACHE.lock().ok()?;
        if cache.len() >= 256 {
            cache.pop_front();
        }
        cache.push_back((lang, source.into(), tokens.clone()));
    }
    Some(tokens)
}
fn lexer(comment: &str) -> Regex {
    Regex::new(&format!(
        r#"{comment}[^\r\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b\w+\b"#
    ))
    .unwrap()
}
fn keyword(lang: &str, w: &str) -> bool {
    matches!(
        w,
        "if" | "else"
            | "return"
            | "while"
            | "for"
            | "in"
            | "break"
            | "continue"
            | "false"
            | "true"
            | "null"
            | "async"
            | "await"
            | "import"
            | "class"
            | "switch"
            | "case"
            | "new"
            | "try"
            | "catch"
            | "throw"
            | "public"
            | "private"
            | "static"
    ) || match lang {
        "rs" => matches!(
            w,
            "use"
                | "let"
                | "mut"
                | "fn"
                | "pub"
                | "mod"
                | "impl"
                | "const"
                | "match"
                | "enum"
                | "trait"
                | "struct"
                | "self"
        ),
        "ts" | "tsx" | "js" | "jsx" => matches!(
            w,
            "const"
                | "let"
                | "var"
                | "function"
                | "export"
                | "from"
                | "type"
                | "interface"
                | "string"
                | "number"
                | "boolean"
                | "extends"
                | "default"
        ),
        "py" => matches!(
            w,
            "def" | "None" | "True" | "False" | "from" | "with" | "pass" | "elif" | "except"
        ),
        "sql" => matches!(
            w.to_ascii_uppercase().as_str(),
            "SELECT" | "FROM" | "WHERE" | "JOIN" | "AS" | "INSERT" | "UPDATE" | "DELETE"
        ),
        _ => matches!(
            w,
            "const"
                | "let"
                | "int"
                | "void"
                | "struct"
                | "var"
                | "func"
                | "package"
                | "function"
                | "do"
                | "done"
                | "then"
                | "fi"
        ),
    }
}
