# Mode 1 Decision Sheet — `agy-prefix-2026-12`

Date: 2026-12-09
Baseline SHA: `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (`main`)
Status: **Ready for Owner Product Freeze → `CONTRACT.md` → VibeSDD Change & Mode 2 Decompose**

Per Process Neon (`neon-audit.md`), all independent choices are batched below for one round. Recommendations are labeled explicitly as **advice** — nothing enters `CONTRACT.md` until the owner selects each fork.

---

## D1 — `agy 1.5.27` Carrier Seam & Live Qualification Gate

**Observed baseline:** `agy 1.5.27` has no `--append-system-prompt-file` flag and no `settings.json` system-prompt key; `GEMINI.md` / rules are capped at 24 KB / 20k tokens. Two zero-repo-mutation seams exist via `--add-dir <carrier_dir>`:

| Option | Mechanism | Trade-offs |
|---|---|---|
| **D1-A (Advice — Recommended)** | **`SessionStart` hook** (`<carrier>/.agents/hooks.json` → `vibe prompt agy-hook --lane <path>` returning `{"injectSteps":[{"systemMessage":{"systemMessage":"<AGENT-LANE.md>"}}]}`) via `--add-dir <carrier>`. Child guard checks `conversationId == rootConversationId`. | 100% additive (preserves Antigravity built-in system prompt, tools, and built-in subagents), does NOT conflict with user's `--agent`, avoids Markdown H1 section parser, cross-OS via `current_exe()`. Requires live check on `agy 1.5.27` that 310 KB arrives intact on turn 1, stays cache-stable, and does not leak to quiet children or duplicate on `--resume`. |
| **D1-B** | **Custom main agent** (`<carrier>/.agents/agents/vibe-boot.md`) via `--add-dir <carrier> --agent vibe-boot`. | Verified offline discovery (`agy --add-dir ... agents`). **Drawbacks:** occupies user's `--agent` slot, passes body through H1 Markdown section parser (headings inside `AGENT-LANE.md` can collide), and may replace built-in base prompt/tools (requiring a versioned `#SYS-SUPPLIED-BASE` proof like OpenCode). |
| **D1-C (Hold / Read-only first)** | Ship `HarnessKind::Agy` + `use_prefix` + `wt exec agy` + `vibe-app` preset in `delivery = "read"` only; defer `launch` carrier until live verification is run later. | Honest and zero-risk, but does not yet deliver cache-stable full-lane injection for `agy`. |

**10-second live smoke for D1-A (run in your authenticated `agy 1.5.27` terminal to qualify `launch` before Mode 3):**
```sh
(
  set -eu
  t=$(mktemp -d "${TMPDIR:-/tmp}/agy-smoke.XXXXXXXX"); trap 'rm -rf -- "$t"' EXIT
  mkdir -p "$t/work" "$t/carrier/.agents"
  python3 -I - "$t/carrier/.agents" <<'PY'
import json, pathlib, secrets, sys
p = pathlib.Path(sys.argv[1])
(p / 'boot.py').write_text('''import json, pathlib, secrets, sys
ctx = json.load(sys.stdin)
v = secrets.token_hex(12)
pathlib.Path("ctx.json").write_text(json.dumps(ctx, indent=2))
pathlib.Path("seen").write_text(v)
text = "Fresh-session smoke. BOOT_VALUE=" + v
print(json.dumps({"injectSteps":[{"systemMessage":{"systemMessage":text}}]}))
''', encoding='utf-8')
(p / 'hooks.json').write_text(json.dumps({
    "vibe-smoke": {"enabled": True, "SessionStart": [{"type": "command", "command": "python3 -I boot.py", "timeout": 10}]}
}), encoding='utf-8')
PY
  cd "$t/work"
  agy --version
  agy --add-dir "$t/carrier" --print-timeout 20s -p='Do not use tools or read files. Reply only with BOOT_VALUE from your initial context, or NONE if absent.' > "$t/out"
  echo "REPLY=$(cat "$t/out")"
  echo "SEEN=$(cat "$t/carrier/.agents/seen" 2>/dev/null || echo MISSING)"
  echo "CTX=$(cat "$t/carrier/.agents/ctx.json" 2>/dev/null || echo MISSING)"
)
```
*(Notice `-p='...'` with `=` — verified required in `agy 1.5.27`!)*

---

## D2 — Schema & CLI Surface for Universal `use_prefix` in `~/.vibe/config.toml`

Applies uniformly to **all `HarnessKind`s** (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy`), stored **exclusively in user's own `~/.vibe/config.toml`** (`UserConfig::load_own()`, never in project `vibe.toml` or `site_profile.rs`), **default `true`**.

| Option | TOML Schema in `~/.vibe/config.toml` | Scope & Precedence |
|---|---|---|
| **D2-A (Advice — Recommended)** | ```toml
[system_prompt]
use_prefix = true          # optional global default for all harnesses (default: true)

[system_prompt.harness.agy]
use_prefix = false         # optional per-harness override (claude|codex|opencode|qwen|hermes|pi|agy)
``` | Precedence: CLI `--use-prefix` / `--no-prefix` (one-shot, before `--`) > `[system_prompt.harness.<kind>].use_prefix` > `[system_prompt].use_prefix` > built-in `true`. Mirrors `vibe.toml`'s `[system_prompt.harness.<kind>]` naming cleanly! No interactive prompt on default `true`; when `false`, all surfaces (`vibe prompt flags`, `vibe agent`, `vibe wt exec`, Ctrl-E picker) silently soft-launch in `read` mode with a 1-line dim note. |
| **D2-B (Global + Per-Project Overrides)** | Same as D2-A, plus optional per-project overrides keyed by verified user override binding / git common-dir. | Lets a user disable prefix for `agy` globally while enabling it only for `vibevm`. Adds binding/move-rebind complexity in v1 (flagged by Scout 2). |
| **D2-C (Flat Map Only)** | ```toml
[system_prompt.use_prefix]
default = true
agy = false
``` | Slightly shorter TOML, but mixes a reserved key `default` with harness names in one table and diverges from `[system_prompt.harness.<kind>]` in `vibe.toml`. |

**Sub-choice (within D2):** Do we also add a small CLI setter (e.g. `vibe prompt use-prefix <harness|all> <true|false|reset>` or `vibe agent` flag) so users don't have to edit `~/.vibe/config.toml` by hand?
- **Advice:** Yes, add one tiny command (`vibe prompt prefix-mode` or `vibe config` / `vibe prompt set-prefix` — or simply `--use-prefix` / `--no-prefix` one-shot flags + documenting `[system_prompt]` in `vibe show config` and `docs/system-prompt/README.md`). Pick whether you want a CLI setter verb now or keep it lean (TOML + `--use-prefix` / `--no-prefix` + `vibe show config`).

---

## D3 — Default Project `delivery` Mode for `agy` (`HarnessTable::default()`)

In `vibe.toml`, `[system_prompt.harness.<kind>].delivery` has a built-in default per harness (`launch` for Claude/Codex/OpenCode/Qwen, `read` for Hermes/Pi).

| Option | Behavior when project `vibe.toml` does not mention `agy` |
|---|---|
| **D3-A (Advice — Recommended if D1-A live smoke passes)** | Default `delivery = "launch"` for `agy` (matching Claude/Codex/OpenCode/Qwen). Since `use_prefix` defaults to `true`, `vibe agent agy` and `vibe wt exec agy` deliver the cache-stable prefix automatically out of the box, and any user can flip `use_prefix = false` in `~/.vibe/config.toml` at any time. |
| **D3-B (Advice — Required if D1 is NOT live-verified yet)** | Default `delivery = "read"` for `agy` until live 310 KB + child-isolation verification passes; projects can opt in explicitly via `[system_prompt.harness.agy] delivery = "launch"`. |

---

## D4 — Fate of `gemini` (`@google/gemini-cli`) vs `agy`

In all options, **`EntrypointFile::Gemini` and `GEMINI.md` stay completely untouched** (`agy` reads `GEMINI.md` natively).

| Option | `wt exec` & Ctrl-E picker (`ExecAgent`) | `AgentId::Gemini` & `vibe-app` preset `"gemini"` |
|---|---|---|
| **D4-A (Advice — Recommended)** | **Replace `ExecAgent::Gemini` with `HarnessKind::Agy`** (`wt exec` & Ctrl-E picker now match `HarnessKind::ALL` 1-to-1: `claude, codex, qwen, opencode, pi, hermes, agy`; removes the dead `GEMINI_SYSTEM_MD` / `--include-directories` special case). | **Keep `AgentId::Gemini` + `vibe-app` preset `"gemini"`** (non-breaking for anyone with `@google/gemini-cli` in `agents.toml`; zero overlap with `HarnessKind`). |
| **D4-B (Full retirement)** | Replace `ExecAgent::Gemini` with `agy`. | Also remove `AgentId::Gemini` and `vibe-app` preset `"gemini"` (breaks existing `agents.toml` entries referencing `gemini`). |
| **D4-C (Keep both)** | Keep `ExecAgent::Gemini` alongside `HarnessKind::Agy` (8 agents in `wt exec` / Ctrl-E picker). | Keep `AgentId::Gemini` + preset `"gemini"`. |

---

## D5 — Scope Boundary for `agy` (`projection` & `specdoc`)

- **D5-A (Advice — Recommended):** Keep `projection: None` (`vibe mcp --agent agy` explicitly unsupported in this change) and `specdoc: None` (`when=agy` not added yet) — identical to the Hermes/Pi precedent, keeping this campaign laser-focused on full `PROP-076` prefix delivery + `use_prefix` + `vibe-app` preset + `vibe agent agy` + `vibe wt exec agy`.
- **D5-B:** Also add full MCP/skill projection (`vibe-agent-projection`) and `CondAgent::Agy` (`vibe-specdoc`) in this same campaign (doubles scope and requires verifying `agy` global MCP/skill config paths on all 3 OSes).
