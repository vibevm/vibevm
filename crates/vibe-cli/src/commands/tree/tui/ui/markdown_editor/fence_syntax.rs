//! One background syntax session per editor, with body-relative immutable results.
#![deny(unsafe_code)]

use super::{
    super::editor::{
        EditDelta, TextDocument,
        encoding::PLAIN_THRESHOLD_BYTES,
        syntax::{
            LanguageChoice, LanguageId, LanguageRegistry, SyntaxCacheView, SyntaxSession, TokenRun,
        },
    },
    FenceStateIndex, MarkdownEditor,
};
use ropey::Rope;
use std::{
    borrow::Cow,
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

fn filename(info: &str) -> Option<&'static str> {
    Some(
        match info
            .split_whitespace()
            .next()?
            .to_ascii_lowercase()
            .as_str()
        {
            "rust" | "rs" => "fence.rs",
            "ts" | "typescript" => "fence.ts",
            "tsx" => "fence.tsx",
            "js" | "javascript" => "fence.js",
            "go" | "golang" => "fence.go",
            "py" | "python" => "fence.py",
            "java" => "fence.java",
            "kt" | "kotlin" => "fence.kt",
            "c" => "fence.c",
            "cpp" | "c++" | "cc" | "cxx" => "fence.cpp",
            "sh" | "bash" | "shell" | "zsh" => "fence.sh",
            "toml" => "fence.toml",
            "yaml" | "yml" => "fence.yaml",
            "json" => "fence.json",
            "xml" | "svg" => "fence.xml",
            "html" => "fence.html",
            "css" => "fence.css",
            "sql" => "fence.sql",
            "dockerfile" | "docker" | "containerfile" => "Dockerfile",
            "diff" | "patch" => "fence.diff",
            _ => return None,
        },
    )
}

struct FenceBody {
    open_line: usize,
    close_line: usize,
    info_lang: LanguageId,
    cache: Option<SyntaxCacheView>,
}

impl FenceBody {
    fn body_lines(&self) -> Range<usize> {
        self.open_line + 1..self.close_line
    }

    fn document(&self, rope: &Rope) -> TextDocument {
        let lines = self.body_lines();
        let slice = rope.slice(rope.line_to_char(lines.start)..rope.line_to_char(lines.end));
        TextDocument::from_verbatim_str(&Cow::from(slice), None, 1)
    }
}

pub(super) struct FenceSyntax {
    registry: LanguageRegistry,
    session: SyntaxSession,
    bodies: Vec<FenceBody>,
    queue: Vec<usize>,
    active: Option<usize>,
}

impl Default for FenceSyntax {
    fn default() -> Self {
        Self {
            registry: LanguageRegistry::builtin_core(),
            session: SyntaxSession::new(LanguageRegistry::builtin_core()),
            bodies: Vec::new(),
            queue: Vec::new(),
            active: None,
        }
    }
}

impl FenceSyntax {
    pub(super) fn new(rope: &Rope, fences: &FenceStateIndex) -> Self {
        let mut syntax = Self::default();
        syntax.sync(rope, fences, None, 0);
        syntax
    }

    /// `Some(&[])` means a known body with no tokens yet or none on this line.
    pub(super) fn runs_for_line(&self, line: usize) -> Option<&[TokenRun]> {
        let i = self.bodies.partition_point(|body| body.close_line <= line);
        let body = self
            .bodies
            .get(i)
            .filter(|b| b.body_lines().contains(&line))?;
        Some(
            body.cache
                .as_ref()
                .map_or(&[], |view| view.runs(line - body.open_line - 1)),
        )
    }

    #[cfg(test)]
    pub(super) fn runs(&self, line: usize) -> &[TokenRun] {
        self.runs_for_line(line).unwrap_or_default()
    }

    fn sync(
        &mut self,
        rope: &Rope,
        fences: &FenceStateIndex,
        delta: Option<EditDelta>,
        focus: usize,
    ) {
        // A pair strictly outside the splice has identical info and body bytes iff
        // BOTH rebased edges still pair. Never infer that from marker state alone.
        let mut old = std::mem::take(&mut self.bodies)
            .into_iter()
            .enumerate()
            .filter_map(|(i, mut body)| {
                let d = delta?;
                if body.open_line > d.old_end_line {
                    body.open_line = body.open_line - d.old_end_line + d.new_end_line;
                    body.close_line = body.close_line - d.old_end_line + d.new_end_line;
                } else if body.close_line >= d.start_line {
                    return None;
                }
                Some((i, body))
            })
            .peekable();
        let previous = self.active.take();
        self.queue.clear();
        if rope.len_bytes() <= PLAIN_THRESHOLD_BYTES {
            for (open_line, close_line) in fences.closed() {
                if close_line == open_line + 1 {
                    continue;
                }
                while old.peek().is_some_and(|(_, b)| b.open_line < open_line) {
                    old.next();
                }
                let index = self.bodies.len();
                let body = if old
                    .peek()
                    .is_some_and(|(_, b)| b.open_line == open_line && b.close_line == close_line)
                {
                    let (i, body) = old.next().unwrap();
                    if previous == Some(i) {
                        self.active = Some(index);
                    }
                    body
                } else {
                    let opener: Cow<'_, str> = rope.line(open_line).into();
                    let trimmed = opener.trim_start_matches(' ');
                    let marker = trimmed.as_bytes()[0] as char;
                    let Some(name) = filename(trimmed.trim_start_matches(marker)) else {
                        continue;
                    };
                    let Some(info_lang) = self.registry.detect(Some(Path::new(name)), "") else {
                        continue;
                    };
                    FenceBody {
                        open_line,
                        close_line,
                        info_lang,
                        cache: None,
                    }
                };
                if body.cache.is_none() && self.active != Some(index) {
                    self.queue.push(index);
                }
                self.bodies.push(body);
            }
        }
        self.queue.sort_unstable_by_key(|&i| {
            let b = &self.bodies[i];
            std::cmp::Reverse(focus.abs_diff(focus.clamp(b.open_line, b.close_line)))
        });
        if previous.is_some() && self.active.is_none() && self.queue.is_empty() {
            self.session.set_choice(
                &TextDocument::from_verbatim_str("", None, 1),
                LanguageChoice::Plain,
                0..0,
            );
        }
        self.start_next(rope);
    }

    fn start_next(&mut self, rope: &Rope) {
        // set_choice cancels obsolete work and increments the session's choice
        // epoch, including when two successive bodies have the same language.
        while self.active.is_none() {
            let Some(i) = self.queue.pop() else { break };
            let body = &mut self.bodies[i];
            self.session.set_choice(
                &body.document(rope),
                LanguageChoice::Use(body.info_lang.clone()),
                0..body.body_lines().len(),
            );
            if self.session.has_pending() {
                self.active = Some(i);
            } else {
                body.cache = Some(self.session.cache_view());
            }
        }
    }
}

impl MarkdownEditor {
    pub(super) fn sync_fence_syntax(&mut self, delta: Option<EditDelta>) {
        self.fence_syntax
            .sync(self.doc.rope(), &self.fences, delta, self.cursor_row);
    }

    pub(crate) fn poll_syntax(&mut self) -> bool {
        let syntax = &mut self.fence_syntax;
        let Some(i) = syntax.active else { return false };
        syntax.session.poll_replies();
        if syntax.session.has_pending() {
            return false;
        }
        syntax.bodies[i].cache = Some(syntax.session.cache_view());
        syntax.active = None;
        syntax.start_next(self.doc.rope());
        true
    }

    pub(crate) fn has_pending_syntax(&self) -> bool {
        self.fence_syntax.active.is_some()
    }

    #[cfg(test)]
    pub(crate) fn fence_parse_count(&self) -> u64 {
        self.fence_syntax.session.parse_count()
    }

    pub(crate) fn revalidate_images_due(&mut self, now: Instant, interval: Duration) -> bool {
        self.images.revalidate_due(now, interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tg_i18n::UiLang;

    fn drain(editor: &mut MarkdownEditor) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while editor.has_pending_syntax() {
            assert!(Instant::now() < deadline);
            editor.poll_syntax();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn isolates_verbatim_body_and_skips_empty_recursive_and_unclosed_fences() {
        let text = concat!(
            "host\r\n   ~~~~RS attrs\r\n  // 🦀\r\n~~~\r\n~~~~~\r\n",
            "```rust\n```\n```markdown\nfn nope() {}\n```\n",
            "```\nfn plain() {}\n```\n```js\nfunction unclosed() {}\n",
        );
        let ed = MarkdownEditor::new(text, "doc", UiLang::En);
        assert_eq!(ed.fence_syntax.bodies.len(), 1);
        let body = &ed.fence_syntax.bodies[0];
        assert_eq!(body.body_lines(), 2..4);
        assert_eq!(
            body.document(ed.doc.rope()).rope().to_string(),
            "  // 🦀\r\n~~~\r\n"
        );
    }

    #[test]
    fn shift_reuses_tokens_and_replay_discards_obsolete_work() {
        let mut ed = MarkdownEditor::new("host\n```rs\npub fn f() {}\n```\n", "doc", UiLang::En);
        drain(&mut ed);
        let count = ed.fence_parse_count();
        ed.apply_doc_edit(0..0, "intro\n");
        assert!(!ed.has_pending_syntax());
        assert_eq!(ed.fence_parse_count(), count);
        assert!(ed.fence_syntax.runs(2).is_empty());
        assert!(!ed.fence_syntax.runs(3).is_empty());
        let start = ed.doc.rope().line_to_char(3);
        ed.apply_doc_edit(start..start + 13, "// changed");
        ed.undo();
        drain(&mut ed);
        let keyword = ed.fence_syntax.runs(3)[0].token;
        ed.redo();
        drain(&mut ed);
        assert_ne!(ed.fence_syntax.runs(3)[0].token, keyword);
    }
}

#[cfg(test)]
#[path = "w2_md_fences_tests.rs"]
mod w2_md_fences_tests;

#[cfg(test)]
#[path = "w2_md_fence_base_tests.rs"]
mod w2_md_fence_base_tests;
