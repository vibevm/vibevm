# Vision — Antigravity CLI (`agy`) Cache-Stable Prefix & Paid-Prefix Consent

Campaign: `agy-prefix-2026-12`
Date: 2026-12-09
Baseline SHA: `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (`main`, unpushed)
Process: VibeSDD + Process Neon (Phase 0 Vision → Mode 1 Audit → Product Freeze & VibeSDD Change → Mode 2 Decompose & Gate F → Mode 3 Bounded Execution)

---

## 1. Owner Goal

Deliver **full cache-stable `SYSTEM` prompt prefix support (`PROP-076`) for Antigravity CLI (`agy`)** across `vibevm` — matching the fidelity, worker-exclusion, soft-launch, and worktree-exec guarantees of the existing harnesses — together with a **user-level per-harness `use_prefix` setting across all harnesses** in `~/.vibe/config.toml`.

> **Owner update (2026-12-09, verbatim):** «кастомный --agent больше не оплачивается в 4х кратном размере. Но ты все равно сохрани эту фичу, только настройка должна называться как-то типа use_prefix. Вдруг Гугл в будущем снова сделает эту дичь. Можно кстати сделать эту настройку на всех агентах сразу - по-умолчанию она true, но можно отключать по какой-то причине»

## 2. Target User Outcomes

1. **First-class `agy` harness across all surfaces:** `AgentId`, `HarnessKind`, `HarnessTable`, `vibe-app` presets, `vibe prompt flags`, `vibe agent agy`, `vibe worktree exec agy`, Ctrl-E picker, and `vibe show config`.
2. **Cache-stable full-lane delivery without repo pollution:** Deliver the project's composed boot lane (`AGENT-LANE.md`, ~310 KB) to `agy` via a verified zero-repo-mutation carrier that preserves `#SYS-WORKER-EXCLUSION` and `#SYS-SOFT-LAUNCH`.
3. **User-owned per-harness `use_prefix` toggle across ALL harnesses (`~/.vibe/config.toml`):**
   - Stored exclusively in user-level settings (`~/.vibe/config.toml`), NEVER controllable by a repository's `vibe.toml`.
   - Applies uniformly to every `HarnessKind` (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy`), **defaulting to `true`** when unset.
   - Setting `use_prefix = false` for a harness (or passing a one-shot CLI override such as `--no-prefix` / `--use-prefix`) cleanly forces classic `read` soft-launch delivery (via `GEMINI.md` / `AGENTS.md` / `CLAUDE.md` boot router) without touching project `vibe.toml` — protecting users if any vendor changes billing or breaks prefix delivery in the future.
4. **Worktree & `vibedeps` parity:** `vibe worktree exec agy` automatically grants access to external symlinked `vibedeps` stores via `--add-dir` + `VIBE_VIBEDEPS_STORE_ROOT` (with `--no-store-access` opt-out), and cleanly resolves the `gemini` vs `agy` discrepancy across the codebase.

## 3. Out of Scope / Non-Goals

- Removing `GEMINI.md` entrypoint generation (`agy` natively reads both `GEMINI.md` and `AGENTS.md`).
- Bypassing Antigravity proxy/location/auth checks or modifying user `~/.gemini` global settings outside explicit `agy` session arguments.
- Pushing commits, running `cargo xtask mirror`, or publishing packages without explicit owner instruction.
- Refactoring unrelated harnesses (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`) beyond adding `Agy` (and executing the owner's explicit decision on `gemini`).

## 4. Key Unknowns to Settle in Mode 1 Audit

1. **Exact `agy 1.5.27` carrier seam:** `SessionStart` hook (`injectSteps.systemMessage`) via `--add-dir <carrier>` vs custom main agent (`--add-dir <carrier> --agent <name>`) vs any other native `agy 1.5.27` mechanism — payload limits, base-prompt preservation, subagent isolation, and exact 4× billing trigger.
2. **User-config & corporate-layer interaction:** `UserConfig::load_own()` vs `UserConfig::load()` (corporate site overlays), schema shape (global-only vs global + per-project), and `vibe show config` / `UserConfig::save_to()` round-trip guarantees.
3. **Consistency across all agent surfaces (`gemini` vs `agy`):** exact impact on `AgentId`, `HarnessKind`, `HarnessTable`, `vibe-agent-projection`, `vibe-app` presets, `wt_exec`, Ctrl-E picker, MCP inventory, and tests.
4. **Non-interactive, stealth-override, Windows verbatim-path, and multi-`--add-dir` edge cases.**
