//! Editor syntax highlighting.

#![deny(unsafe_code)]

mod builtins;
mod injections;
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
    use super::{LanguageRegistry, SyntaxSession, THIRD_PARTY_SYNTAX_NOTICES};
    use crate::commands::tree::tui::{
        theme::SyntaxToken,
        ui::editor::{OpenClass, TextDocument},
    };
    use std::{
        path::Path,
        time::{Duration, Instant},
    };

    #[test]
    fn detection_precedence_and_versioned_shebangs() {
        let registry = LanguageRegistry::builtin_core();
        assert_eq!(registry.list_languages().len(), 21);
        for (path, first, id) in [
            ("Dockerfile.py", "", "containerfile"),
            ("containerfile.prod", "", "containerfile"),
            (".profile", "#!/bin/python", "bash"),
            ("a.H", "", "cpp"),
            ("a.h", "", "c"),
            ("x.dtd", "", "dtd"),
            ("run", "#!/usr/bin/env -S python3.12 -B", "python"),
            ("run", "#!/bin/dash", "bash"),
            ("run", "#!/usr/bin/env kotlinc", "kotlin"),
        ] {
            assert_eq!(
                registry
                    .detect(Some(Path::new(path)), first)
                    .unwrap()
                    .as_str(),
                format!("builtin.{id}")
            );
        }
        assert!(registry.detect(None, "#!/bin/python3.x").is_none());
        assert!(registry.detect(None, "text\n#!/bin/bash").is_none());
    }

    #[test]
    fn key_ties_predicates_and_embedded_offsets() {
        use SyntaxToken::*;
        let cases: &[(&str, &str, &[(&str, SyntaxToken)])] = &[
            (
                "a.yaml",
                "true: {42: false}",
                &[("true", Type), ("42", Type), ("false", Constant)],
            ),
            (
                "a.toml",
                "[[one.two]]\nx.y = \"value\"",
                &[("two", Heading), ("y", Type), ("value", String)],
            ),
            (
                "a.kt",
                "val flag = true\nval text = null",
                &[("flag", Variable), ("true", Constant), ("null", Constant)],
            ),
            (
                "a.html",
                "λ<style>body { margin: 12px; }</style>日本<script>\nconst x = 7;</script>",
                &[
                    ("12", Number),
                    ("const", Keyword),
                    ("7", Number),
                    ("script", Tag),
                ],
            ),
        ];
        check_tokens(cases);
    }

    #[test]
    fn supplemented_literals_and_symbols() {
        use SyntaxToken::*;
        check_tokens(&[
            (
                "a.c",
                "bool f() { return true || false; }",
                &[
                    ("true", Constant),
                    ("false", Constant),
                    ("{", Punctuation),
                    ("||", Operator),
                ],
            ),
            (
                "a.cpp",
                "auto x = nullptr; int n = 3 >> 1;",
                &[("nullptr", Constant), (">>", Operator)],
            ),
            (
                "A.java",
                "class A { int[] x = null; int y = 8 >>> 1; }",
                &[("[", Punctuation), ("null", Constant), (">>>", Operator)],
            ),
            (
                "a.py",
                "xs = [False, None]; y = xs[0]",
                &[("[", Punctuation), (";", Punctuation), ("False", Constant)],
            ),
            (
                "a.go",
                "package p\nfunc f() { x := 3 &^ 1; y := nil }",
                &[("&^", Operator), (";", Punctuation), ("nil", Constant)],
            ),
            (
                "a.sh",
                "[[ x == y ]] || false;",
                &[
                    ("[[", Punctuation),
                    ("==", Operator),
                    ("||", Operator),
                    ("false", Constant),
                    (";", Punctuation),
                ],
            ),
            (
                "Dockerfile",
                "FROM rust:1\nCMD [\"x\", \"y\"]\n",
                &[(":", Punctuation), ("[", Punctuation), (",", Punctuation)],
            ),
            ("a.html", "<p id=\"x\">ok</p>", &[("=", Operator)]),
            (
                "a.sql",
                "SELECT NULL FROM t ORDER BY a ASC;",
                &[("NULL", Constant), ("ASC", Keyword)],
            ),
            (
                "a.js",
                "const x = true ? null : false;",
                &[("?", Operator), (":", Punctuation), ("null", Constant)],
            ),
            (
                "a.css",
                "p[id] { color: red; }",
                &[("[", Punctuation), ("]", Punctuation)],
            ),
        ]);
    }

    fn check_tokens(cases: &[(&str, &str, &[(&str, SyntaxToken)])]) {
        for &(path, text, checks) in cases {
            let doc = TextDocument::from_str(text, Some(path.into()));
            let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
            session.attach(&doc, OpenClass::Full, text.len(), 0..text.lines().count());
            let start = Instant::now();
            while session.has_pending() {
                assert!(start.elapsed() < Duration::from_secs(10));
                session.poll_replies();
                std::thread::sleep(Duration::from_millis(1));
            }
            for &(needle, token) in checks {
                let (row, line) = text
                    .lines()
                    .enumerate()
                    .find(|(_, s)| s.contains(needle))
                    .unwrap();
                let col = line[..line.find(needle).unwrap()].chars().count();
                assert_eq!(session.token_at(row, col), Some(token), "{path}: {needle}");
            }
        }
    }

    #[test]
    fn offscreen_edits_match_cold_buckets() {
        use crate::commands::tree::tui::ui::editor::SelectionSet;
        let mut text = "let value = 42;\n".repeat(80);
        let mut doc = TextDocument::from_str(&text, Some("a.rs".into()));
        let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
        session.attach(&doc, OpenClass::Full, text.len(), 0..5);
        let wait = |session: &mut SyntaxSession| {
            let start = Instant::now();
            while session.has_pending() {
                assert!(start.elapsed() < Duration::from_secs(10));
                session.poll_replies();
                std::thread::sleep(Duration::from_millis(1));
            }
            session.sampled_line_tokens().unwrap()
        };
        let mut before = wait(&mut session);
        let pos = text.rfind("value").unwrap();
        for (range, replacement) in [(pos..pos + 5, "VALUE"), (0..0, "/*"), (0..2, "")] {
            text.replace_range(range.clone(), replacement);
            let _ = doc.replace_range(
                range,
                replacement,
                SelectionSet::point(0),
                SelectionSet::point(0),
                "edit",
            );
            session.on_document_edited(&doc, 0..5);
            let after = wait(&mut session);
            let mut cold = SyntaxSession::new(LanguageRegistry::builtin_core());
            cold.attach(&doc, OpenClass::Full, text.len(), 0..5);
            assert_ne!(before.buckets, after.buckets);
            assert_eq!(after.buckets, wait(&mut cold).buckets);
            before = after;
        }
    }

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

#[cfg(test)]
mod w2_all19_languages_tests;

#[cfg(test)]
mod w2_premerge_ac_tests;
