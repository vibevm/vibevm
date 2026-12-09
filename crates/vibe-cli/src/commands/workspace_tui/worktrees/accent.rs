specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
/// Order comes from stable node IDs, never from weight, scroll position or page.
pub(super) fn tokens(
    model: &WorktreeModel,
    siblings: &[usize],
    parent: Option<ColorToken>,
    p: WorktreePrefs,
) -> Vec<ColorToken> {
    siblings
        .iter()
        .enumerate()
        .map(|(rank, &i)| {
            let (slot, step) = if !p.color_heuristic {
                (0, 0)
            } else if siblings.len() <= 8 {
                (rank as u64, 0)
            } else if p.family_mode {
                (
                    parent.map_or(model.nodes[i].slot, |t| t.slot),
                    1 + (rank % 4) as u8,
                )
            } else {
                (model.nodes[i].slot, ((rank / 8) % 2) as u8)
            };
            ColorToken { slot, step }
        })
        .collect()
}
