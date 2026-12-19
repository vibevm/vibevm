#![deny(unsafe_code)]
//! Myers middle overlap. Only the two current frontiers survive a step;
//! pending subproblems are ranges, never copies of the trace.
use std::ops::Range;

pub(super) fn matches<T: Eq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    let mut pending = vec![(0..a.len(), 0..b.len())];
    while let Some((mut x, mut y)) = pending.pop() {
        while !x.is_empty() && !y.is_empty() && a[x.start] == b[y.start] {
            result.push((x.start, y.start));
            x.start += 1;
            y.start += 1;
        }
        let end = x.end;
        while !x.is_empty() && !y.is_empty() && a[x.end - 1] == b[y.end - 1] {
            x.end -= 1;
            y.end -= 1;
        }
        if end > x.end {
            pending.push((x.end..end, y.end..y.end + (end - x.end)));
        }
        if !x.is_empty()
            && !y.is_empty()
            && let Some((i, j)) = middle(&a[x.clone()], &b[y.clone()])
        {
            let (l, r) = (split(x, i), split(y, j));
            pending.push((l.1, r.1));
            pending.push((l.0, r.0));
        }
    }
    result
}
fn split(r: Range<usize>, i: usize) -> (Range<usize>, Range<usize>) {
    (r.start..r.start + i, r.start + i..r.end)
}

fn middle<T: Eq>(a: &[T], b: &[T]) -> Option<(usize, usize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let delta = n - m;
    let limit = (n + m + 1) / 2;
    let at = |k: isize| (k + limit + 1) as usize;
    let mut fronts = [vec![-1; at(limit) + 2], vec![-1; at(limit) + 2]];
    for v in &mut fronts {
        v[at(1)] = 0;
    }
    for d in 0..=limit {
        for side in 0..2 {
            let reverse = side == 1;
            // Clip diagonals to the edit rectangle, including skewed inputs.
            for k in (d - 2 * d.min(m)..=2 * d.min(n) - d).step_by(2) {
                let v = &fronts[side];
                let i = at(k);
                let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
                    v[i + 1]
                } else {
                    v[i - 1] + 1
                };
                let mut y = x - k;
                while x < n
                    && y < m
                    && a[if reverse { n - 1 - x } else { x } as usize]
                        == b[if reverse { m - 1 - y } else { y } as usize]
                {
                    x += 1;
                    y += 1;
                }
                fronts[side][i] = x;
                let other = delta - k;
                let depth = if reverse { d } else { d - 1 };
                if reverse == (delta % 2 == 0)
                    && other.abs() <= depth
                    && fronts[1 - side][at(other)] >= n - x
                {
                    let (u, w) = if reverse { (n - x, m - y) } else { (x, y) };
                    if (u, w) == (0, 0) || (u, w) == (n, m) {
                        return None;
                    }
                    return Some((u as usize, w as usize));
                }
            }
        }
    }
    None
}
