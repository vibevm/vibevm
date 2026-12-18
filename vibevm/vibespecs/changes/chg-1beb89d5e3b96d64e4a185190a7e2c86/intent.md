# Intent: Workspace TUI and vwt local file history

For #1b (`vwt-local-history-2026-12`), let users inspect, compare and recover local file states even when Git has no copy. Keep recovery private, bounded and reversible. A promised snapshot must survive a crash before deletion can proceed. Show exclusions before the user commits to a delete.

The five facts in `payload/op-001.xml` define PROP-101. Keep this change open across all three waves.

1. **VWT-LH-W1:** Share secret and binary classification, add user-only history preferences and the non-Git location, and build `local_history` storage, retention, diff and both CLI entry points. Reuse `rusqlite`, `flate2` and `vibe-safefs` without new third-party dependencies. Link history to the operations journal and trash by operation ID without merging their stores.
2. **VWT-LH-W2:** Capture mutations in `git_client`, `shelf`, `ops_switch/in_place`, `ops_merge`/`advance`, `replay_core`, `step/rebase`, `ops_undo` and `ops_subtree`. Carry file lineage through relocate, promote and transfer. Label hooks and distinguish clean Git markers from local bytes.
3. **VWT-LH-W3:** Connect `HistorySink` v2 to the editors and Files, including external changes and pre-delete durability. Bound external command coverage to explicit observations; no filesystem watcher. Fold and close PROP-101 only after Wave 3 acceptance.
