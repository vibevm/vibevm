use super::*;

// Hirschberg LCS: two rows rather than a quadratic traceback matrix.
fn scores<'a>(
    a: impl Iterator<Item = &'a &'a [u8]>,
    b: impl Iterator<Item = &'a &'a [u8]> + Clone + ExactSizeIterator,
) -> Vec<usize> {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (i, y) in b.clone().enumerate() {
            let prev = row[i + 1];
            row[i + 1] = if x == y {
                diagonal + 1
            } else {
                prev.max(row[i])
            };
            diagonal = prev;
        }
    }
    row
}
fn edits<'a>(mut a: &[&'a [u8]], mut b: &[&'a [u8]], out: &mut Vec<(char, &'a [u8])>) {
    while !a.is_empty() && a.first() == b.first() {
        out.push((' ', a[0]));
        a = &a[1..];
        b = &b[1..];
    }
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let suffix = &a[a.len() - end..];
    a = &a[..a.len() - end];
    b = &b[..b.len() - end];
    if a.len() == 1
        && let Some(i) = b.iter().position(|x| *x == a[0])
    {
        out.extend(b[..i].iter().map(|&y| ('+', y)));
        out.push((' ', a[0]));
        out.extend(b[i + 1..].iter().map(|&y| ('+', y)));
    } else if a.len() < 2 || b.is_empty() || disjoint(a, b) {
        out.extend(a.iter().map(|&x| ('-', x)));
        out.extend(b.iter().map(|&y| ('+', y)));
    } else {
        let mid = a.len() / 2;
        let split = {
            let l = scores(a[..mid].iter(), b.iter());
            let r = scores(a[mid..].iter().rev(), b.iter().rev());
            (0..=b.len())
                .max_by_key(|&i| l[i] + r[b.len() - i])
                .unwrap()
        };
        edits(&a[..mid], &b[..split], out);
        edits(&a[mid..], &b[split..], out);
    }
    out.extend(suffix.iter().map(|&x| (' ', x)));
}
fn disjoint(a: &[&[u8]], b: &[&[u8]]) -> bool {
    let set: std::collections::HashSet<_> = a.iter().copied().collect();
    !b.iter().any(|x| set.contains(x))
}
fn script<'a>(a: &'a [u8], b: &'a [u8]) -> Vec<(char, &'a [u8])> {
    let mut out = vec![];
    edits(
        &a.split_inclusive(|&x| x == b'\n').collect::<Vec<_>>(),
        &b.split_inclusive(|&x| x == b'\n').collect::<Vec<_>>(),
        &mut out,
    );
    out
}
fn counts(s: &[(char, &[u8])]) -> (u64, u64) {
    (
        s.iter().filter(|x| x.0 == '+').count() as u64,
        s.iter().filter(|x| x.0 == '-').count() as u64,
    )
}
pub(super) fn stats(a: &[u8], b: &[u8]) -> (u64, u64) {
    counts(&script(a, b))
}
pub fn unified_diff(old: &[u8], new: &[u8], old_label: &str, new_label: &str) -> DiffResult {
    let mut result = DiffResult {
        is_binary: is_binary_head(old) || is_binary_head(new),
        ..Default::default()
    };
    if old == new {
        return result;
    }
    if result.is_binary {
        result.unified = "Binary files differ\n".into();
        return result;
    }
    let s = script(old, new);
    (result.lines_added, result.lines_removed) = counts(&s);
    let text = &mut result.unified;
    *text = format!("--- {old_label}\n+++ {new_label}\n");
    let mut ranges: Vec<(usize, usize)> = vec![];
    for (i, (kind, _)) in s.iter().enumerate() {
        if *kind == ' ' {
            continue;
        }
        let start = i.saturating_sub(3);
        let end = (i + 4).min(s.len());
        if let Some(prev) = ranges.last_mut()
            && prev.1 >= start
        {
            prev.1 = end
        } else {
            ranges.push((start, end))
        }
    }
    let (mut cursor, mut x, mut y) = (0, 0, 0);
    for (start, end) in ranges {
        x += start - cursor;
        y += start - cursor;
        let h = &s[start..end];
        let (add, remove) = counts(h);
        let n = h.len() - add as usize;
        let m = h.len() - remove as usize;
        text.push_str(&format!(
            "@@ -{},{n} +{},{m} @@\n",
            x + usize::from(n > 0),
            y + usize::from(m > 0)
        ));
        for &(prefix, line) in h {
            text.push(prefix);
            text.push_str(&String::from_utf8_lossy(line));
            if !line.ends_with(b"\n") {
                text.push_str("\n\\ No newline at end of file\n")
            }
        }
        cursor = end;
        x += n;
        y += m;
    }
    result
}
