#!/usr/bin/env python3
"""post-compact-reorient.py -- SessionStart hook (compact/resume).

Stdout is injected into the resumed Claude context. Cross-platform (Linux,
macOS, Windows) using Python standard library only; never fails compaction.
"""

from __future__ import annotations

import hashlib
import os
import re
import subprocess
import sys
from pathlib import Path


def _drain_stdin() -> None:
    try:
        if not sys.stdin.isatty():
            sys.stdin.read()
    except Exception:
        pass


def _git(repo: Path, *args: str) -> str:
    try:
        res = subprocess.run(
            ["git", "-C", str(repo), *args],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=15,
            check=False,
        )
        return res.stdout.strip() if res.returncode == 0 else ""
    except Exception:
        return ""


def _git_lines(repo: Path, *args: str, limit: int | None = None) -> list[str]:
    try:
        res = subprocess.run(
            ["git", "-C", str(repo), *args],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=15,
            check=False,
        )
        if res.returncode != 0:
            return []
        lines = res.stdout.splitlines()
        return lines[:limit] if limit is not None else lines
    except Exception:
        return []


def _norm_root(path: Path) -> str:
    return str(path).replace("\\", "/").rstrip("/")


def _find_steward_context(repo: Path, selector: str) -> tuple[Path | None, bool]:
    steward = Path.home() / ".vibe" / "steward"
    context_root = steward / "contexts"
    if not context_root.is_dir():
        return None, False

    candidate_roots = {_norm_root(repo)}
    try:
        candidate_roots.add(_norm_root(repo.resolve()))
    except Exception:
        pass
    root_needles = [f'worktree_root = "{r}"' for r in candidate_roots]
    selector_needle = f'revision_selector = "{selector}"'

    matched: Path | None = None
    try:
        entries = sorted(context_root.iterdir(), key=lambda p: p.name)
    except Exception:
        return None, False

    for entry in entries:
        if not entry.is_dir():
            continue
        binding = entry / "binding.toml"
        if not binding.is_file():
            continue
        try:
            text = binding.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        if selector_needle in text and any(n in text for n in root_needles):
            if matched is not None:
                return None, True
            matched = entry
    return matched, False


def _matching_lines(path: Path, pattern: re.Pattern[str], limit: int | None = None) -> list[str]:
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    except Exception:
        return []
    out = [line for line in lines if pattern.match(line)]
    return out[:limit] if limit is not None else out


def _compute_goal_status(context: Path, settings: Path, plan: Path, goal: Path, goal_claude: Path) -> str:
    if not goal.is_file():
        return "missing"
    try:
        goal_lines = goal.read_text(encoding="utf-8", errors="replace").splitlines()
        marker = goal_lines[0] if goal_lines else ""
        plan_text = plan.read_text(encoding="utf-8", errors="replace")
        rev_m = re.search(r"(?m)^revision\s*=\s*(\d+)", plan_text)
        revision = rev_m.group(1) if rev_m else ""

        settings_text = settings.read_text(encoding="utf-8", errors="replace") if settings.is_file() else ""
        gn_m = re.search(r'(?m)^goal_node\s*=\s*"([^"]+)"', settings_text)
        goal_node = gn_m.group(1) if gn_m else ""
        pp_m = re.search(r'(?m)^planning_profile\s*=\s*"([^"]+)"', settings_text)
        profile = pp_m.group(1) if pp_m else "standard"

        plan_hash = hashlib.sha256(plan.read_bytes()).hexdigest().lower()
        base_current = (
            f"plan_revision={revision} " in marker
            and f'goal_node="{goal_node}" ' in marker
            and f'planning_profile="{profile}" ' in marker
            and f'plan_sha256="{plan_hash}" ' in marker
        )

        adapter_current = False
        if 'claude_condition_sha256="unavailable"' in marker:
            adapter_current = not goal_claude.is_file()
        else:
            cond_m = re.search(r'claude_condition_sha256="([0-9a-f]{64})"', marker)
            if goal_claude.is_file() and cond_m:
                expected_hash = cond_m.group(1)
                command = goal_claude.read_text(encoding="utf-8", errors="replace").rstrip("\r\n")
                if command.startswith("/goal "):
                    condition = command[6:]
                    actual_hash = hashlib.sha256(condition.encode("utf-8")).hexdigest().lower()
                    adapter_current = actual_hash == expected_hash

        return "current" if (base_current and adapter_current) else "stale"
    except Exception:
        return "stale"


def main() -> int:
    _drain_stdin()
    if hasattr(sys.stdout, "reconfigure"):
        try:
            sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass

    env_repo = os.environ.get("CLAUDE_PROJECT_DIR", "").strip()
    repo = Path(env_repo) if env_repo else Path(__file__).resolve().parents[2]

    selector = _git(repo, "symbolic-ref", "-q", "HEAD") or _git(repo, "rev-parse", "HEAD")
    context, duplicate = _find_steward_context(repo, selector) if selector else (None, False)
    if duplicate:
        print("STEWARD ERROR: duplicate exact context bindings; stop before central mutation.")
        return 0

    print("=== POST-COMPACT / RESUME REORIENTATION ===")
    print("Files and empirical commands outrank the compaction summary.")
    print("Re-read AGENTS/CLAUDE, generated STATIC + INDEX entries, relevant specs,")
    print("then the complete user-local stewardship plan before continuing.")
    print("")

    if context is not None:
        print(f"--- stewardship context: {context} ---")
        settings = context / "settings.toml"
        custody = context / "custody.toml"
        plan = context / "plan.toml"

        if settings.is_file():
            for line in _matching_lines(
                settings, re.compile(r"^(interaction_mode|planning_profile|goal_node|updated_at)\s*=")
            ):
                print(line)
        if custody.is_file():
            for line in _matching_lines(
                custody, re.compile(r"^(epoch|state|holder_id|session_id|heartbeat_at|offer_id)\s*=")
            ):
                print(line)
        if plan.is_file():
            for line in _matching_lines(
                plan, re.compile(r"^(plan_id|revision|current_node|updated_at)\s*="), limit=4
            ):
                print(line)
            print(f"READ THE WHOLE PLAN: {plan}")
            goal = context / "GOAL.md"
            goal_claude = context / "GOAL-CLAUDE.txt"
            goal_status = _compute_goal_status(context, settings, plan, goal, goal_claude)
            print(f'goal_status = "{goal_status}"')
            print(f"GOAL: {goal}")
            print(f"CLAUDE /goal COMMAND: {goal_claude}")
    else:
        print("STEWARD WARNING: no exact local context binding; resolve/create one before central work.")

    print("--- git status --short (first 60 lines) ---")
    for line in _git_lines(repo, "status", "--short", limit=60):
        print(line)
    print("--- last 8 commits ---")
    for line in _git_lines(repo, "log", "--oneline", "-8"):
        print(line)
    print("--- worktrees ---")
    for line in _git_lines(repo, "worktree", "list"):
        print(line)
    print("Before spawning or deleting anything, inspect live processes and retained artifacts.")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:
        raise SystemExit(0)
