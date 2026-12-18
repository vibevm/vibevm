use std::path::Path;
use std::time::{Duration, Instant};

use ropey::Rope;
use smallvec::SmallVec;

use super::{
    LanguageChoice, LanguageDescriptorV1, LanguageId, LanguageRegistry, SyntaxDecorationProvider,
    SyntaxSession, THIRD_PARTY_SYNTAX_NOTICES,
};
use crate::commands::tree::tui::theme::{PaletteName, SyntaxToken, Theme, Tier};
use crate::commands::tree::tui::ui::editor::{
    DecorationKind, DecorationProvider, DecorationRegistry, DecorationSpan, OpenClass,
    SelectionSet, TextDocument,
    decorations::{DIALECT_PRIORITY, INTERACTIVE_PRIORITY, SYNTAX_PRIORITY},
};

struct TagProvider(u8);

impl DecorationProvider for TagProvider {
    fn decorate_line(
        &self,
        _rope: &Rope,
        _line: usize,
        _theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        out.push(DecorationSpan {
            char_range: 0..3,
            kind: DecorationKind::Style(ratatui_core::style::Style::default()),
            priority: self.0,
            reveal_range: None,
            action: None,
            diagnostic: None,
        });
    }
}

fn wait_for_version(session: &mut SyntaxSession, version: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        session.poll_replies();
        if session.cached_version() == Some(version) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn decoration_priorities_reserve_dialect_slot_between_syntax_and_interactive() {
    assert_eq!(SYNTAX_PRIORITY, 20);
    assert_eq!(DIALECT_PRIORITY, 40);
    assert_eq!(INTERACTIVE_PRIORITY, 100);
    assert!(SYNTAX_PRIORITY < DIALECT_PRIORITY);
    assert!(DIALECT_PRIORITY < INTERACTIVE_PRIORITY);

    let mut reg = DecorationRegistry::new();
    reg.push(Box::new(TagProvider(INTERACTIVE_PRIORITY)));
    reg.push(Box::new(TagProvider(SYNTAX_PRIORITY)));
    reg.push(Box::new(TagProvider(DIALECT_PRIORITY)));
    let rope = Rope::from_str("let x = 1;\n");
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let spans = reg.collect_line(&rope, 0, &theme);
    let prios: Vec<u8> = spans.iter().map(|s| s.priority).collect();
    assert_eq!(
        prios,
        vec![SYNTAX_PRIORITY, DIALECT_PRIORITY, INTERACTIVE_PRIORITY]
    );
}

#[test]
fn registry_detects_core_languages_exposes_notices_and_supports_scoped_registration() {
    let mut reg = LanguageRegistry::builtin_core();
    assert!(THIRD_PARTY_SYNTAX_NOTICES.contains("tree-sitter-typescript"));
    assert!(reg.third_party_notices().contains("Max Brunsfeld"));

    assert_eq!(
        reg.detect(Some(Path::new("src/main.rs")), ""),
        Some(LanguageId::new("builtin.rust"))
    );
    assert_eq!(
        reg.detect(Some(Path::new("app.ts")), ""),
        Some(LanguageId::new("builtin.typescript"))
    );
    assert_eq!(
        reg.detect(Some(Path::new("view.tsx")), ""),
        Some(LanguageId::new("builtin.tsx"))
    );
    assert_eq!(
        reg.detect(Some(Path::new("main.go")), ""),
        Some(LanguageId::new("builtin.go"))
    );
    assert_eq!(
        reg.detect(
            Some(Path::new("run")),
            "#!/usr/bin/env node\nconsole.log(1)\n"
        ),
        Some(LanguageId::new("builtin.javascript"))
    );
    assert_eq!(reg.detect(Some(Path::new("notes.unknownext")), ""), None);

    let gen0 = reg.generation();
    let handle = reg
        .register_language(LanguageDescriptorV1 {
            id: LanguageId::new("ext.demo"),
            display_name: "Demo".into(),
            aliases: vec!["demo".into()],
            exact_names: vec![],
            suffixes: vec!["demo".into()],
            shebangs: vec![],
        })
        .expect("register scoped language");
    assert!(reg.generation() > gen0);
    assert_eq!(
        reg.detect(Some(Path::new("sample.demo")), ""),
        Some(LanguageId::new("ext.demo"))
    );
    assert!(reg.remove(handle));
    assert_eq!(reg.detect(Some(Path::new("sample.demo")), ""), None);
}

#[test]
fn rust_parse_maps_booleans_caps_constants_chars_and_macros_and_recolors_without_reparse() {
    let src = concat!(
        "fn check(x: usize) -> bool {\n",
        "    let ok = true || false;\n",
        "    let m = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::NONE;\n",
        "    let ch = 'o';\n",
        "    let hit = matches!(x, 1);\n",
        "    ok && hit && ch == 'o' && m == 0\n",
        "}\n",
    );
    let doc = TextDocument::from_str(src, Some(Path::new("shell.rs").to_path_buf()));
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
    session.attach(&doc, OpenClass::Full, src.len(), 0..7);
    assert!(wait_for_version(&mut session, doc.version()));

    let token_of = |session: &SyntaxSession, line: usize, needle: &str| -> Option<SyntaxToken> {
        let text = doc.line_text(line);
        let byte_start = text.find(needle)?;
        let char_start = text[..byte_start].chars().count();
        session.token_at(line, char_start)
    };
    assert_eq!(token_of(&session, 1, "true"), Some(SyntaxToken::Constant));
    assert_eq!(token_of(&session, 1, "false"), Some(SyntaxToken::Constant));
    assert_eq!(
        token_of(&session, 2, "CONTROL"),
        Some(SyntaxToken::Constant)
    );
    assert_eq!(token_of(&session, 2, "ALT"), Some(SyntaxToken::Constant));
    assert_eq!(token_of(&session, 2, "NONE"), Some(SyntaxToken::Constant));
    assert_eq!(token_of(&session, 3, "'o'"), Some(SyntaxToken::String));
    assert_eq!(
        token_of(&session, 4, "matches"),
        Some(SyntaxToken::Function)
    );

    let parses_before = session.parse_count();
    let provider = SyntaxDecorationProvider::new(session.cache_view());
    let dark = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let light = Theme::new(PaletteName::MisanthropicLight, Tier::T3);
    let mut s_dark = SmallVec::new();
    let mut s_light = SmallVec::new();
    provider.decorate_line(doc.rope(), 1, &dark, &mut s_dark);
    provider.decorate_line(doc.rope(), 1, &light, &mut s_light);
    assert!(!s_dark.is_empty());
    assert!(s_dark.iter().all(|s| s.priority == SYNTAX_PRIORITY));
    assert_ne!(s_dark, s_light);
    assert_eq!(session.parse_count(), parses_before);
}

#[test]
fn core_grammars_error_recovery_large_file_bypass_and_provisional_remap() {
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());

    // Recoverable syntax error leaves later valid function colored.
    let broken = "fn bad( { let a = ;\nfn good() -> i32 { 42 }\n";
    let mut doc = TextDocument::from_str(broken, Some(Path::new("broken.rs").to_path_buf()));
    session.attach(&doc, OpenClass::Full, broken.len(), 0..2);
    assert!(wait_for_version(&mut session, doc.version()));
    assert_eq!(session.token_at(1, 0), Some(SyntaxToken::Keyword));

    // Provisional remap keeps existing colored line non-blank immediately after edit before reply.
    let _ = doc.replace_range(
        0..0,
        "// header\n",
        SelectionSet::point(0),
        SelectionSet::point(10),
        "insert header",
    );
    session.on_document_edited(&doc, 0..3);
    assert_eq!(
        session.token_at(2, 0),
        Some(SyntaxToken::Keyword),
        "shifted line must keep provisional syntax color before worker reply"
    );
    assert!(wait_for_version(&mut session, doc.version()));
    assert_eq!(session.token_at(0, 0), Some(SyntaxToken::Comment));

    // TypeScript, Go, and JavaScript core grammars all parse and emit tokens.
    for (name, body, line, col, expected) in [
        (
            "mod.ts",
            "const n: number = 7;\n",
            0,
            0,
            SyntaxToken::Keyword,
        ),
        (
            "main.go",
            "package main\nfunc main() {}\n",
            1,
            0,
            SyntaxToken::Keyword,
        ),
        (
            "app.js",
            "function run() { return \"ok\"; }\n",
            0,
            0,
            SyntaxToken::Keyword,
        ),
    ] {
        let d = TextDocument::from_str(body, Some(Path::new(name).to_path_buf()));
        session.attach(&d, OpenClass::Full, body.len(), 0..4);
        assert!(wait_for_version(&mut session, d.version()), "failed {name}");
        assert_eq!(session.token_at(line, col), Some(expected), "failed {name}");
    }

    // >10 MiB bypasses syntax worker completely and cannot be bypassed via F9 choice.
    let large_doc =
        TextDocument::from_str("fn huge() {}\n", Some(Path::new("huge.rs").to_path_buf()));
    let parses_before = session.parse_count();
    session.attach(&large_doc, OpenClass::PlainOnly, 11 * 1024 * 1024, 0..1);
    session.set_choice(
        &large_doc,
        LanguageChoice::Use(LanguageId::new("builtin.rust")),
        0..1,
    );
    assert_eq!(session.status_label(false), "Plain · large file");
    assert_eq!(session.status_label(true), "Plain | large file");
    assert_eq!(session.parse_count(), parses_before);
}
