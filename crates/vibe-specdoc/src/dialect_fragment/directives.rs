//! Discriminate native carrier syntax without changing the vanilla Markdown path.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");

use super::{FragmentIssue, FragmentIssueKind, issue};
use progress_core::doc::{Block, BlockKind, Fact};
use progress_core::element::{lex_element, lex_shorthand};
use progress_core::parse::{parse_document, take_fact_id};

pub fn has_vibe_carrier_directive(block_markdown: &str) -> bool {
    if !(block_markdown.contains('@')
        || block_markdown.contains("##")
        || block_markdown.contains("<status"))
    {
        return false;
    }
    let source = table_with_outer_pipes(block_markdown);
    let doc = parse_document("", &source);
    doc.blocks.iter().any(|b| {
        b.kind == BlockKind::MarkerOnly
            || b.facts.iter().any(|f| {
                let mut found = f.id.is_some();
                scan(b, f, |_, _| found = true);
                found
            })
    })
}

/// GFM permits omitting outer pipes. Normalize the left edge only for a
/// table recognized by CommonMark, preserving the original physical lines.
pub(super) fn table_with_outer_pipes(source: &str) -> std::borrow::Cow<'_, str> {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    if source.contains('|')
        && source.lines().any(|l| !l.trim_start().starts_with('|'))
        && matches!(
            Parser::new_ext(source, Options::ENABLE_TABLES).next(),
            Some(Event::Start(Tag::Table(_)))
        )
    {
        return std::borrow::Cow::Owned(
            source
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with('|') {
                        l.to_owned()
                    } else {
                        format!("|{l}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    std::borrow::Cow::Borrowed(source)
}

/// The core owns unit spans, code masking and the token grammars. Check only
/// commitment and placement here: core deliberately leaves unknown tokens as
/// prose, whereas a committed dialect annotation must succeed or diagnose.
pub(super) fn scan(b: &Block, f: &Fact, mut found: impl FnMut(usize, Option<FragmentIssue>)) {
    let text = &b.scan_text[f.span.0..f.span.1];
    let (_, after) = take_fact_id(text, 0, text.len());
    let mut at = 0;
    while at < text.len() {
        let tail = &text[at..];
        let boundary =
            at == 0 || text[..at].ends_with(char::is_whitespace) || text[..at].ends_with('>');
        let line = || f.line + text[..at].matches('\n').count();
        if boundary
            && tail.starts_with("<status")
            && let Some(el) = lex_element(text, at)
        {
            if el.self_closing {
                found(at, None);
            }
            at += el.tag_len;
            continue;
        }
        if boundary && tail.starts_with('@') {
            let token = tail.split_whitespace().next().unwrap_or_default();
            let starts = |key: &str| {
                token.strip_prefix(key).is_some_and(|rest| {
                    rest.is_empty()
                        || rest.starts_with(|c: char| {
                            !c.is_ascii_alphanumeric() && c != '_' && c != '-'
                        })
                })
            };
            if starts("@fact") {
                let valid = f.id.is_some() && at < after;
                found(
                    at,
                    (!valid).then(|| {
                        issue(
                            FragmentIssueKind::InvalidId,
                            line(),
                            "invalid or misplaced fact anchor",
                        )
                    }),
                );
            } else if starts("@requires") {
                found(
                    at,
                    f.requirements.is_none().then(|| {
                        issue(
                            FragmentIssueKind::UnsupportedConstruct,
                            line(),
                            "invalid or misplaced @requires annotation",
                        )
                    }),
                );
            } else {
                let position =
                    (at >= after && text[after..at].trim().is_empty()) || tail.trim_end() == token;
                let valid =
                    position && lex_shorthand(text, at).is_some_and(|s| s.len == token.len());
                if valid || starts("@status") {
                    found(
                        at,
                        (!valid).then(|| {
                            issue(
                                FragmentIssueKind::UnsupportedConstruct,
                                line(),
                                "invalid or misplaced status token",
                            )
                        }),
                    );
                }
            }
        }
        at += tail.chars().next().map_or(1, char::len_utf8);
    }
}
