# Acceptance: Workspace TUI Unified Diff

- Compare the same file on six surfaces under PROP-103 at 120×36, 80×24 and 64×24 in English and Russian at T3, T1 and T0. Verify stable context at nonzero scroll before and after selection arrives.
- Check eight palettes at T3 and T2, clip both edges and verify base-relative coloring with a real merge. Exercise all width transitions, zoom, folds and the size gates.
- Restore a partial revert from Local History. Distinguish disabled history from capture failure. Verify missing-source and read-only protections, external command isolation and temporary file cleanup.
- Require zero rendering exceptions and pass release latency and byte checks together, including Rust syntax paging at both measured tiers.
