# Glossary — Cycle C (`vibe-tree-worktrees-2026-12`)

- **List/Tree View:** Vertical worktree list; when `family_mode = true`, renders family tree connectors (`├─`, `└─`, Tier 0 ASCII `|-`, `` `- ``) with branch collapse/expand (`←`/`→`).
- **Flat Brick Grid (`Bricks`):** 2D rectangular grid of worktree cards with 2D arrow navigation (`←`/`→`/`↑`/`↓`) and identical actions to `List`.
- **Squarified Treemap Mosaic (`Treemap`):** Bruls-Huizing-van Wijk squarified treemap partitioning the left pane into proportional rectangles (`weight = 1 + descendant_count`, optional disk-size metric), supporting 2D directional navigation, `Enter` drill-down into a subtree cluster, `Backspace` climb-up, parent-colored breadcrumb bar, and zoom-level local color heuristic re-evaluation.
- **Zoom-Level Color Re-Evaluation:** When drilling into a Treemap cluster whose direct visible node count `K <= 8` (and color heuristic is ON), the visible children receive 8 distinct vivid base hues from `Palette::rainbow()` while the breadcrumb retains the parent cluster's accent hue.
- **Dual-Pane Worktrees:** Left pane = `List`/`Bricks`/`Treemap`; Right pane = embedded `FileManagerWidget(SinglePane)` synced to the highlighted worktree, toggleable via `z`, resizable via `[` / `]`.
- **Selection Mode (`+wtui`):** Running `WorkspaceApp` starting on `[2] Worktrees` in `ShellMode::Zen` with an explicit selection outcome (`Selected(PathBuf)` vs `Cancelled`), used by `vibe agent <agent> +wtui` when `default_mode != simple`.
