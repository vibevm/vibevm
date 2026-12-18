use super::{LanguageRegistry, SyntaxSession};
use crate::commands::tree::tui::{
    theme::SyntaxToken,
    ui::editor::{OpenClass, TextDocument},
};
use std::time::{Duration, Instant};

fn parse_with_viewport(path: &str, text: &str, visible: std::ops::Range<usize>) -> SyntaxSession {
    let doc = TextDocument::from_str(text, Some(path.into()));
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
    session.attach(&doc, OpenClass::Full, text.len(), visible);
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.has_pending() {
        assert!(
            Instant::now() < deadline,
            "syntax worker timed out on {path}"
        );
        session.poll_replies();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(session.parse_count() > 0, "{path} must parse");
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
fn query_completeness_covers_booleans_operators_brackets_delimiters_sql_and_kotlin_types() {
    let cases: &[(&str, &str, &[(&str, SyntaxToken)])] = &[
        (
            "check.cpp",
            "bool f(int a, int b) { if (a >= b) { std::cout << a; return true; } return false; }\n",
            &[
                ("true", SyntaxToken::Constant),
                ("false", SyntaxToken::Constant),
                (">=", SyntaxToken::Operator),
                ("<<", SyntaxToken::Operator),
                ("(", SyntaxToken::Punctuation),
                (")", SyntaxToken::Punctuation),
                ("{", SyntaxToken::Punctuation),
                ("}", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                (";", SyntaxToken::Punctuation),
                ("::", SyntaxToken::Punctuation),
            ],
        ),
        (
            "check.c",
            "int g(int a, int b) { if (a >= b && a != 0) { return a << 1; } return 0; }\n",
            &[
                (">=", SyntaxToken::Operator),
                ("&&", SyntaxToken::Operator),
                ("!=", SyntaxToken::Operator),
                ("<<", SyntaxToken::Operator),
                ("(", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                (";", SyntaxToken::Punctuation),
            ],
        ),
        (
            "Check.java",
            "class C { boolean ok(int a, int b) { int x = a; return x < b && b > 0 ? true : false; } }\n",
            &[
                ("=", SyntaxToken::Operator),
                ("<", SyntaxToken::Operator),
                (">", SyntaxToken::Operator),
                ("&&", SyntaxToken::Operator),
                ("true", SyntaxToken::Constant),
                ("false", SyntaxToken::Constant),
                ("(", SyntaxToken::Punctuation),
                (")", SyntaxToken::Punctuation),
                ("{", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                (";", SyntaxToken::Punctuation),
            ],
        ),
        (
            "check.json",
            "{ \"ok\": true, \"nil\": null, \"arr\": [1, 2] }\n",
            &[
                ("{", SyntaxToken::Punctuation),
                (":", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                ("[", SyntaxToken::Punctuation),
                ("]", SyntaxToken::Punctuation),
                ("}", SyntaxToken::Punctuation),
                ("true", SyntaxToken::Constant),
                ("null", SyntaxToken::Constant),
            ],
        ),
        (
            "check.sql",
            "SELECT a FROM t JOIN u ON t.id = u.id WHERE a > 1 AND b = 2 GROUP BY a ORDER BY a DESC;\n",
            &[
                ("SELECT", SyntaxToken::Keyword),
                ("JOIN", SyntaxToken::Keyword),
                ("ON", SyntaxToken::Keyword),
                ("AND", SyntaxToken::Keyword),
                ("GROUP", SyntaxToken::Keyword),
                ("BY", SyntaxToken::Keyword),
                ("ORDER", SyntaxToken::Keyword),
                ("DESC", SyntaxToken::Keyword),
                ("=", SyntaxToken::Operator),
                (">", SyntaxToken::Operator),
                (";", SyntaxToken::Punctuation),
            ],
        ),
        (
            "Check.kt",
            "data class Order(val id: Long)\nfun main() { val o = Order(17L); val ok = true; val n = null }\n",
            &[
                ("Order(17L)", SyntaxToken::Type),
                ("true", SyntaxToken::Constant),
                ("null", SyntaxToken::Constant),
                ("=", SyntaxToken::Operator),
                ("(", SyntaxToken::Punctuation),
                (")", SyntaxToken::Punctuation),
                (";", SyntaxToken::Punctuation),
            ],
        ),
        (
            "check.py",
            "def f(a, b): return True if a == b else None\n",
            &[
                ("True", SyntaxToken::Constant),
                ("None", SyntaxToken::Constant),
                ("==", SyntaxToken::Operator),
                ("(", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                (")", SyntaxToken::Punctuation),
                (":", SyntaxToken::Punctuation),
            ],
        ),
        (
            "check.go",
            "package p\nfunc f(a, b int) bool { return a == b && true }\n",
            &[
                ("true", SyntaxToken::Constant),
                ("==", SyntaxToken::Operator),
                ("&&", SyntaxToken::Operator),
                ("(", SyntaxToken::Punctuation),
                (",", SyntaxToken::Punctuation),
                (")", SyntaxToken::Punctuation),
                ("{", SyntaxToken::Punctuation),
                ("}", SyntaxToken::Punctuation),
            ],
        ),
    ];

    for &(path, text, checks) in cases {
        let session = parse_with_viewport(path, text, 0..text.lines().count().max(1));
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
fn minimap_segments_match_identically_inside_and_outside_viewport_across_all_19_languages() {
    let samples: &[(&str, &str)] = &[
        (
            "a.rs",
            "pub fn demo(x: usize) -> Option<u32> { Some(42) }\n",
        ),
        (
            "a.ts",
            "export function demo(x: number): string { return \"ok\"; }\n",
        ),
        (
            "a.tsx",
            "export const App = () => <div className=\"hi\">{42}</div>;\n",
        ),
        (
            "a.js",
            "function demo(x) { const s = \"ok\"; return x === 42; }\n",
        ),
        ("a.py", "def demo(x): return \"ok\" if x == 42 else None\n"),
        (
            "a.go",
            "package p\nfunc demo(x int) string { return \"ok\" }\n",
        ),
        ("a.java", "class Demo { String run() { return \"ok\"; } }\n"),
        (
            "a.kt",
            "fun demo(limit: Int): String { val x = Order(17L); return \"ok\" }\n",
        ),
        ("a.c", "int demo(int x) { return x >= 42 ? 1 : 0; }\n"),
        (
            "a.cpp",
            "bool demo(int x) { std::cout << x; return x >= 42; }\n",
        ),
        ("a.sh", "if [ \"$x\" = \"ok\" ]; then echo 42; fi\n"),
        ("a.toml", "[server]\nhost = \"localhost\"\nport = 8080\n"),
        ("a.yaml", "service:\n  host: \"api\"\n  port: 8080\n"),
        (
            "a.json",
            "{ \"name\": \"vibe\", \"count\": 19, \"ok\": true }\n",
        ),
        ("a.xml", "<spec id=\"root\"><title>Vibe</title></spec>\n"),
        ("a.html", "<div class=\"card\">hello</div>\n"),
        ("a.css", ".card { margin: 12px; color: \"red\"; }\n"),
        (
            "a.sql",
            "SELECT id FROM users WHERE active = 1 AND role = 'admin' ORDER BY id DESC;\n",
        ),
        ("Dockerfile", "FROM rust:1.85\nENV MODE=\"release\"\n"),
        ("a.diff", "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n"),
    ];

    for &(path, line_sample) in samples {
        // Place the sample at the bottom (line 120..), with 120 blank lines before it.
        // Viewport A (110..140) includes the sample; Viewport B (0..20) puts the sample far outside the viewport.
        let mut text = "\n".repeat(120);
        text.push_str(line_sample);
        let sample_start = 120usize;
        let sample_lines = line_sample.lines().count();

        let in_view = parse_with_viewport(path, &text, 110..140);
        let off_screen = parse_with_viewport(path, &text, 0..20);

        let vis_map = in_view
            .sampled_line_tokens()
            .expect("in-view minimap tokens");
        let off_map = off_screen
            .sampled_line_tokens()
            .expect("off-screen minimap tokens");

        for offset in 0..sample_lines {
            let row = sample_start + offset;
            let vis_seg = vis_map.segments(row);
            let off_seg = off_map.segments(row);
            assert!(
                vis_seg.iter().any(Option::is_some),
                "{path} row {row}: expected non-empty minimap segments"
            );
            assert_eq!(
                off_seg, vis_seg,
                "{path} row {row}: off-screen minimap segments must match in-viewport query segments"
            );
        }
    }
}
