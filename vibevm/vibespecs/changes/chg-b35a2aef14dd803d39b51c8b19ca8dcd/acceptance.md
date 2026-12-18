# Acceptance: Workspace TUI Keymap, Shortcuts & Action Registry

- [ ] Step 1: Compare both Shortcuts hosts and Search Everywhere in English and Russian at 120×36 and 80×24 (T3/T0). Check grouping, key aliases, query transfer, disabled and dangerous actions, mouse controls and modifier-free fallbacks on macOS Terminal.app.
- [ ] Step 1: Test modifier combinations, Russian layout, root Esc, newly reachable actions and marked shadows. Check dispatch parity even on screens awaiting migration.
- [ ] Step 2: Exercise inline edits, conflict cancellation and resolution, lockout guards, terminal warnings, modified filtering and resets. Compare labels and dispatch before and after restart on every screen and in both editors.
- [ ] Step 2: Round-trip personal overrides, missing actions and invalid entries. Verify malformed input survives startup unchanged and explicit recovery preserves the original bytes in a backup. Test extension namespace, policy and precedence boundaries.
- [ ] Both steps: Pass touched-crate tests, bidirectional dispatch checks, snapshots and both release latency gates before acceptance.
