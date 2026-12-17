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
