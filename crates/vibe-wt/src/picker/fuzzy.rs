specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

// Both strings are already folded. For each query character retain the best
// subsequence ending at each position (not just the first greedy match).
pub(super) fn score(query: &str, key: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let chars: Vec<_> = key.chars().collect();
    let mut prev = vec![None::<i32>; chars.len()];
    let mut next = prev.clone();
    for (q, needle) in query.chars().enumerate() {
        let mut best = None::<i32>;
        let mut found = false;
        for (i, &ch) in chars.iter().enumerate() {
            let boundary = i == 0 || !chars[i - 1].is_alphanumeric();
            next[i] = if ch != needle {
                None
            } else if q == 0 {
                Some(12 * i32::from(i == 0) - (i.min(20) as i32))
            } else {
                best.max(i.checked_sub(1).and_then(|j| prev[j]).map(|s| s + 9))
            }
            .map(|s| s + 6 * i32::from(boundary));
            found |= next[i].is_some();
            best = best.max(prev[i]);
        }
        if !found {
            return None;
        }
        std::mem::swap(&mut prev, &mut next);
    }
    prev.into_iter().flatten().max()
}
