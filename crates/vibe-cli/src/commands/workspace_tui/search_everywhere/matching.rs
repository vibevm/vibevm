#![deny(unsafe_code)]
use super::*;
pub(super) fn match_item(item: &Item, tokens: &[&str]) -> Option<(i64, Vec<(usize, usize)>)> {
    let mut total = 0;
    let mut highlights = Vec::new();
    for token in tokens {
        let title_match = fuzzy(&item.title, token);
        let mut best = title_match.as_ref().map(|(score, _)| *score + 40);
        for field in std::iter::once(&item.subtitle).chain(item.aliases.iter()) {
            if let Some((score, _)) = fuzzy(field, token) {
                best = Some(best.map_or(score, |old| old.max(score)));
            }
        }
        total += best?;
        if let Some((_, ranges)) = title_match {
            highlights.extend(ranges);
        }
    }
    highlights.sort_unstable();
    highlights.dedup();
    Some((total, highlights))
}

/// Unicode-aware subsequence scoring with contiguous and word-boundary rewards.
/// Lowercase expansions retain source byte offsets (e.g. dotted capital I).
pub(super) fn fuzzy(text: &str, query: &str) -> Option<(i64, Vec<(usize, usize)>)> {
    let needle: Vec<_> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Some((0, Vec::new()));
    }
    let mut chars = Vec::new();
    let mut boundary = true;
    for (offset, ch) in text.char_indices() {
        for folded in ch.to_lowercase() {
            chars.push((folded, offset, offset + ch.len_utf8(), boundary));
        }
        boundary = !ch.is_alphanumeric();
    }
    // Dynamic programming keeps the strongest path ending at each character;
    // a greedy subsequence can miss a later contiguous match entirely.
    type Path = (i64, Vec<(usize, usize)>);
    let mut previous: Vec<Option<Path>> = vec![None; chars.len()];
    for (part, wanted) in needle.iter().enumerate() {
        let mut current: Vec<Option<Path>> = vec![None; chars.len()];
        let mut best_prefix: Option<Path> = None;
        for (index, &(ch, start, end, word)) in chars.iter().enumerate() {
            if ch == *wanted {
                let reward = 10 + if word { 8 } else { 0 };
                let candidate = if part == 0 {
                    Some((reward - index as i64, Vec::new()))
                } else {
                    let contiguous = index
                        .checked_sub(1)
                        .and_then(|i| previous[i].as_ref())
                        .map(|(score, path)| (*score + reward + 12, path.clone()));
                    let gap = best_prefix
                        .as_ref()
                        .map(|(score, path)| (*score + reward - index as i64, path.clone()));
                    match (contiguous, gap) {
                        (Some(a), Some(b)) => Some(if a.0 >= b.0 { a } else { b }),
                        (a, b) => a.or(b),
                    }
                };
                current[index] = candidate.map(|(score, mut path)| {
                    path.push((start, end));
                    (score, path)
                });
            }
            if let Some((score, path)) = &previous[index] {
                let adjusted = *score + index as i64;
                if best_prefix.as_ref().is_none_or(|best| adjusted > best.0) {
                    best_prefix = Some((adjusted, path.clone()));
                }
            }
        }
        previous = current;
    }
    previous
        .into_iter()
        .flatten()
        .max_by_key(|(score, _)| *score)
        .map(|(score, mut path)| {
            path.dedup();
            (score, path)
        })
}
