//! Squarification with integer strips. Each committed strip leaves at least one cell per remaining item.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::Rect;
pub(super) fn mosaic(mut a: Rect, items: &[(usize, u64)]) -> Vec<(usize, Rect)> {
    let mut sorted = items.to_vec();
    sorted.sort_by_key(|&(id, v)| (std::cmp::Reverse(v), id));
    let mut rest = &sorted[..];
    let mut total: f64 = rest.iter().map(|(_, v)| (*v).max(1) as f64).sum();
    let mut result = Vec::new();
    while !rest.is_empty() && !a.is_empty() {
        let vertical = a.width >= a.height;
        let (short, long) = if vertical {
            (a.height, a.width)
        } else {
            (a.width, a.height)
        };
        let scale = f64::from(short) * f64::from(long) / total;
        let area = |i: usize| rest[i].1.max(1) as f64 * scale;
        let worst = |sum: f64, min: f64, max: f64| {
            let side = f64::from(short).powi(2);
            (side * max / sum.powi(2)).max(sum.powi(2) / (side * min))
        };
        let mut n = 1;
        let mut sum = area(0);
        let mut score = worst(sum, sum, sum);
        while n < rest.len() && n < usize::from(short) {
            let v = area(n);
            let next = worst(sum + v, v, area(0));
            if next > score && rest.len() - n <= usize::from(short) * usize::from(long - 1) {
                break;
            }
            score = next;
            sum += v;
            n += 1;
        }
        let reserved = (rest.len() - n).div_ceil(usize::from(short));
        let max_thick = usize::from(long).saturating_sub(reserved).max(1) as u16;
        let thick = if n == rest.len() {
            long
        } else {
            ((sum / f64::from(short)).round() as u16).clamp(1, max_thick)
        };
        let mut used = 0;
        let mut cumulative = 0.0;
        for i in 0..n {
            cumulative += area(i);
            let end = if i + 1 == n {
                short
            } else {
                ((f64::from(short) * cumulative / sum).round() as u16)
                    .clamp(used + 1, short - (n - i - 1) as u16)
            };
            let r = if vertical {
                Rect::new(a.x, a.y + used, thick, end - used)
            } else {
                Rect::new(a.x + used, a.y, end - used, thick)
            };
            result.push((rest[i].0, r));
            used = end;
        }
        if vertical {
            a.x += thick;
            a.width -= thick;
        } else {
            a.y += thick;
            a.height -= thick;
        }
        rest = &rest[n..];
        total = rest.iter().map(|(_, v)| (*v).max(1) as f64).sum();
    }
    result
}
