use super::{LanguageRegistry, SyntaxSession};
use crate::commands::tree::tui::{
    theme::SyntaxToken,
    ui::editor::{OpenClass, TextDocument},
};
use std::time::{Duration, Instant};

fn parse_tokens(path: &str, text: &str) -> SyntaxSession {
    let doc = TextDocument::from_str(text, Some(path.into()));
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
    session.attach(
        &doc,
        OpenClass::Full,
        text.len(),
        0..text.lines().count().max(1),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.has_pending() {
        assert!(
            Instant::now() < deadline,
            "syntax worker timed out on {path}"
        );
        session.poll_replies();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        session.parse_count() > 0,
        "language for {path} must be detected and parsed"
    );
    session
}

fn find_token(session: &SyntaxSession, text: &str, needle: &str) -> Option<SyntaxToken> {
    for (row, line) in text.lines().enumerate() {
        if let Some(byte_idx) = line.find(needle) {
            let col = line[..byte_idx].chars().count();
            return session.token_at(row, col);
        }
    }
    panic!("needle {needle:?} not found in sample");
}

#[test]
fn all_19_bundled_grammars_parse_and_assign_expected_roles() {
    let cases: &[(&str, &str, &[(&str, SyntaxToken)])] = &[
        (
            "sample.rs",
            "// comment\npub fn compute(n: usize) -> &'static str { let s = \"ok\"; let _ = 42; s }\n",
            &[
                ("// comment", SyntaxToken::Comment),
                ("pub", SyntaxToken::Keyword),
                ("compute", SyntaxToken::Function),
                ("\"ok\"", SyntaxToken::String),
                ("42", SyntaxToken::Number),
            ],
        ),
        (
            "sample.ts",
            "// note\nexport function greet(name: string): number { const s = \"hi\"; return 7; }\n",
            &[
                ("// note", SyntaxToken::Comment),
                ("export", SyntaxToken::Keyword),
                ("greet", SyntaxToken::Function),
                ("\"hi\"", SyntaxToken::String),
                ("7", SyntaxToken::Number),
            ],
        ),
        (
            "sample.tsx",
            "// ui\nexport function App() { const n = 3; return <div className=\"box\">{n}</div>; }\n",
            &[
                ("// ui", SyntaxToken::Comment),
                ("export", SyntaxToken::Keyword),
                ("\"box\"", SyntaxToken::String),
                ("3", SyntaxToken::Number),
            ],
        ),
        (
            "sample.js",
            "// js\nfunction run(x) { const msg = \"hello\"; return x + 99; }\n",
            &[
                ("// js", SyntaxToken::Comment),
                ("function", SyntaxToken::Keyword),
                ("run", SyntaxToken::Function),
                ("\"hello\"", SyntaxToken::String),
                ("99", SyntaxToken::Number),
            ],
        ),
        (
            "sample.py",
            "# py\ndef solve(count):\n    msg = \"ready\"\n    return count + 12\n",
            &[
                ("# py", SyntaxToken::Comment),
                ("def", SyntaxToken::Keyword),
                ("solve", SyntaxToken::Function),
                ("\"ready\"", SyntaxToken::String),
                ("12", SyntaxToken::Number),
            ],
        ),
        (
            "sample.go",
            "// go\npackage main\nfunc calc(v int) string { _ = 5; return \"done\" }\n",
            &[
                ("// go", SyntaxToken::Comment),
                ("package", SyntaxToken::Keyword),
                ("calc", SyntaxToken::Function),
                ("\"done\"", SyntaxToken::String),
                ("5", SyntaxToken::Number),
            ],
        ),
        (
            "sample.java",
            "// java\nclass Demo { int run() { String s = \"ok\"; return 8; } }\n",
            &[
                ("// java", SyntaxToken::Comment),
                ("class", SyntaxToken::Keyword),
                ("Demo", SyntaxToken::Type),
                ("\"ok\"", SyntaxToken::String),
                ("8", SyntaxToken::Number),
            ],
        ),
        (
            "sample.kt",
            "// kt\n@Demo\nclass Engine {\n    fun start(limit: Int): String { val s = \"go\"; val n = 42; return s }\n}\n",
            &[
                ("// kt", SyntaxToken::Comment),
                ("Demo", SyntaxToken::Attribute),
                ("class", SyntaxToken::Keyword),
                ("Engine", SyntaxToken::Type),
                ("start", SyntaxToken::Method),
                ("\"go\"", SyntaxToken::String),
                ("42", SyntaxToken::Number),
            ],
        ),
        (
            "sample.c",
            "/* c */\nint add(int a) { const char *s = \"sum\"; return a + 10; }\n",
            &[
                ("/* c */", SyntaxToken::Comment),
                ("return", SyntaxToken::Keyword),
                ("add", SyntaxToken::Function),
                ("\"sum\"", SyntaxToken::String),
                ("10", SyntaxToken::Number),
            ],
        ),
        (
            "sample.cpp",
            "// cpp\nclass Box { public: int count() { auto s = \"box\"; return 64; } };\n",
            &[
                ("// cpp", SyntaxToken::Comment),
                ("class", SyntaxToken::Keyword),
                ("Box", SyntaxToken::Type),
                ("\"box\"", SyntaxToken::String),
                ("64", SyntaxToken::Number),
            ],
        ),
        (
            "sample.sh",
            "#!/usr/bin/env bash\n# sh\nif [ 1 -eq 1 ]; then echo \"ok\"; fi\n",
            &[
                ("# sh", SyntaxToken::Comment),
                ("if", SyntaxToken::Keyword),
                ("\"ok\"", SyntaxToken::String),
            ],
        ),
        (
            "sample.toml",
            "# toml\n[server]\nhost = \"localhost\"\nport = 8080\n",
            &[
                ("# toml", SyntaxToken::Comment),
                ("server", SyntaxToken::Heading),
                ("host", SyntaxToken::Type),
                ("\"localhost\"", SyntaxToken::String),
                ("8080", SyntaxToken::Number),
            ],
        ),
        (
            "sample.yaml",
            "# yaml\nservice:\n  host: \"api\"\n  retries: 3\n",
            &[
                ("# yaml", SyntaxToken::Comment),
                ("host", SyntaxToken::Type),
                ("\"api\"", SyntaxToken::String),
                ("3", SyntaxToken::Number),
            ],
        ),
        (
            "sample.json",
            "{\n  \"name\": \"vibevm\",\n  \"count\": 19,\n  \"ok\": true\n}\n",
            &[
                ("\"name\"", SyntaxToken::Type),
                ("\"vibevm\"", SyntaxToken::String),
                ("19", SyntaxToken::Number),
                ("true", SyntaxToken::Constant),
            ],
        ),
        (
            "sample.xml",
            "<!-- xml -->\n<spec id=\"1\"><item>text</item></spec>\n",
            &[
                ("<!-- xml -->", SyntaxToken::Comment),
                ("spec", SyntaxToken::Tag),
                ("id", SyntaxToken::Attribute),
                ("\"1\"", SyntaxToken::String),
            ],
        ),
        (
            "sample.html",
            "<!-- html -->\n<div class=\"card\"><style>body { color: red; }</style><script>const x = 42;</script></div>\n",
            &[
                ("<!-- html -->", SyntaxToken::Comment),
                ("div", SyntaxToken::Tag),
                ("class", SyntaxToken::Attribute),
                ("\"card\"", SyntaxToken::String),
                ("const", SyntaxToken::Keyword),
                ("42", SyntaxToken::Number),
            ],
        ),
        (
            "sample.css",
            "/* css */\n.panel { margin: 12px; color: \"red\"; }\n",
            &[
                ("/* css */", SyntaxToken::Comment),
                ("12px", SyntaxToken::Number),
                ("\"red\"", SyntaxToken::String),
            ],
        ),
        (
            "sample.sql",
            "-- sql\nSELECT id, name FROM users WHERE active = 1 AND role = 'admin';\n",
            &[
                ("-- sql", SyntaxToken::Comment),
                ("SELECT", SyntaxToken::Keyword),
                ("'admin'", SyntaxToken::String),
                ("1", SyntaxToken::Number),
            ],
        ),
        (
            "Dockerfile",
            "# docker\nFROM rust:1.85\nENV MODE=\"release\"\nRUN echo ok\n",
            &[
                ("# docker", SyntaxToken::Comment),
                ("FROM", SyntaxToken::Keyword),
                ("\"release\"", SyntaxToken::String),
            ],
        ),
        (
            "sample.diff",
            "--- a/file.rs\n+++ b/file.rs\n@@ -1,2 +1,2 @@\n-old\n+new\n",
            &[
                ("-old", SyntaxToken::Keyword),
                ("+new", SyntaxToken::String),
            ],
        ),
    ];

    for &(path, text, checks) in cases {
        let session = parse_tokens(path, text);
        for &(needle, expected) in checks {
            let actual = find_token(&session, text, needle);
            assert_eq!(
                actual,
                Some(expected),
                "{path}: expected {needle:?} to be {expected:?}, got {actual:?}"
            );
        }
    }
}

#[test]
fn embedded_notices_cover_runtime_and_all_19_grammar_crates() {
    let notices = LanguageRegistry::builtin_core().third_party_notices();
    for crate_name in [
        "tree-sitter 0.27.0",
        "tree-sitter-language 0.1.8",
        "tree-sitter-rust 0.24.2",
        "tree-sitter-typescript 0.23.2",
        "tree-sitter-javascript 0.25.0",
        "tree-sitter-python 0.25.0",
        "tree-sitter-go 0.25.0",
        "tree-sitter-java 0.23.5",
        "tree-sitter-kotlin-ng 1.1.0",
        "tree-sitter-c 0.24.2",
        "tree-sitter-cpp 0.23.4",
        "tree-sitter-bash 0.25.1",
        "tree-sitter-toml-ng 0.7.0",
        "tree-sitter-yaml 0.7.2",
        "tree-sitter-json 0.24.8",
        "tree-sitter-xml 0.7.0",
        "tree-sitter-html 0.23.2",
        "tree-sitter-css 0.25.0",
        "tree-sitter-sequel 0.3.13",
        "tree-sitter-containerfile 0.9.2",
        "tree-sitter-diff 0.1.0",
    ] {
        assert!(
            notices.contains(crate_name),
            "THIRD-PARTY-SYNTAX-NOTICES.txt missing {crate_name}"
        );
    }
}
