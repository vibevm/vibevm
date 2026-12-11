specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-045#shape");

use progress_core::model::{Marker, MarkerForm};

/// Remove the marker's SPELLING from a unit's text — at the end first
/// (the common trailing status), then at the start. A wrapper-form
/// (`<status …>…</status>`) is never stripped: the wrapped fragment is
/// part of the unit's text and stays verbatim.
pub(super) fn strip_marker<'s>(s: &'s str, m: Option<&Marker>) -> &'s str {
    let Some(m) = m else {
        return s;
    };
    if m.form == MarkerForm::Wrapper {
        return s;
    }
    // End: a self-closing `<status …/>` as the last token…
    if m.form == MarkerForm::Point {
        let t = s.trim_end();
        if let Some(at) = t.rfind("<status")
            && let Some(el) = progress_core::element::lex_element(t, at)
            && el.self_closing
            && t[at + el.tag_len..].trim().is_empty()
        {
            return &t[..at];
        }
    }
    // …or one of the shorthand spellings as the last token, longest first.
    let sh = shorthand_spellings(m);
    for cand in &sh {
        let t = s.trim_end();
        if t.ends_with(cand.as_str()) {
            return &t[..t.len() - cand.len()];
        }
    }
    // Start (post-anchor): the same candidates as the first token.
    if m.form == MarkerForm::Point {
        let t = s.trim_start();
        if t.starts_with("<status")
            && let Some(el) = progress_core::element::lex_element(t, 0)
            && el.self_closing
        {
            return &t[el.tag_len..];
        }
    }
    for cand in &sh {
        let t = s.trim_start();
        if let Some(rest) = t.strip_prefix(cand.as_str())
            && rest.chars().next().is_none_or(|c| c.is_whitespace())
        {
            return rest;
        }
    }
    s
}

/// Remove the qualified requirements token that precedes a trailing status.
pub(super) fn strip_requirements<'s>(
    s: &'s str,
    requirements: Option<&progress_core::model::ArtifactRequirements>,
) -> &'s str {
    if requirements.is_none() {
        return s;
    }
    let text = s.trim_end();
    let start = text.rfind(char::is_whitespace).map_or(0, |at| {
        at + text[at..].chars().next().map_or(0, char::len_utf8)
    });
    if text[start..].starts_with("@requires:") {
        &text[..start]
    } else {
        s
    }
}

/// The possible shorthand spellings of a marker, longest first: the
/// qualified form, the bare stage/state pair, the bare stage.
fn shorthand_spellings(m: &Marker) -> Vec<String> {
    vec![
        format!("@status:{}/{}", m.stage, m.state),
        format!("@{}/{}", m.stage, m.state),
        format!("@status:{}", m.stage),
        format!("@{}", m.stage),
    ]
}
