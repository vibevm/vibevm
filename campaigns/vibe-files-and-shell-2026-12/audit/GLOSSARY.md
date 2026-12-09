# Glossary — Cycle B: `vibe-files-and-shell-2026-12`

- **`ShellMode::{Full, Zen}`:** Top-level chrome posture in `WorkspaceApp`. `Full` renders the 1-row 7-tab top chrome; `Zen` hides chrome (`Constraint::Length(0)`) and auto-escalates to `Full` whenever an action targets another tab.
- **`UiLaunchMode` (`+full`, `+zen`, `+simple`):** User-facing launch mode selector and persisted `default_mode` setting. `+simple` launches the lightweight `vibe-wt` picker (which offers `[F] Full mode` escalation into `vibe tree +full`).
- **`DirMetaCache`:** Shared, schema-versioned, LRU-bounded directory & worktree metadata cache (`tui_store/dir_meta_cache.json`) feeding consistent orange Vibe folder badges and worktree rainbow slots to `Files`, `Worktrees`, `Tree`, and `F1`.
- **`AsyncDirProber`:** Bounded background directory probe worker with generation-token cancellation; Phase A is pure FS (`vibe.toml` + `.git`/`gitdir:` + `HEAD` + `family.json`, zero subprocesses), Phase B is lazy Git status.
- **`FileManagerWidget`:** Encapsulated, reusable file manager component (`SinglePane` for embedding, `DualPane` for Midnight Commander `[3] Files` / `vibe files`) communicating outward purely via `FileManagerAction` intents.
