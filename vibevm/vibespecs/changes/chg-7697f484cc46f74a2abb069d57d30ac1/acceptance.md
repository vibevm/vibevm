# Acceptance

- All 8 replace operations are pinned, fresh, and pass `vibe change check`, `vibe change review`, and `vibe change apply --plan-only` with zero drops or diagnostics.
- Folded XML files match W10-S1 `docs.patch` (69e5ffd84546) byte-for-byte across all 6 documents and pass `vibe spec fmt --check`.
