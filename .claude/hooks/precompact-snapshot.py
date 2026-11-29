#!/usr/bin/env python3
"""precompact-snapshot.py -- PreCompact hook (auto/manual).

PreCompact output cannot reach the model, so write a uniquely named LOCAL
stewardship record. Never create a shared repository compact log.
Cross-platform (Linux, macOS, Windows) using Python standard library only.
"""

from __future__ import annotations

import os
import subprocess
import sys
import uuid
from datetime import datetime, timezone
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


def _resolve_record_dir(repo: Path, selector: str) -> Path:
    steward = Path.home() / ".vibe" / "steward"
    record_dir = steward / "unbound-records"
    context_root = steward / "contexts"
    if not context_root.is_dir() or not selector:
        return record_dir

    candidate_roots = {_norm_root(repo)}
    try:
        candidate_roots.add(_norm_root(repo.resolve()))
    except Exception:
        pass
    root_needles = [f'worktree_root = "{r}"' for r in candidate_roots]
    selector_needle = f'revision_selector = "{selector}"'

    try:
        entries = sorted(context_root.iterdir(), key=lambda p: p.name)
    except Exception:
        return record_dir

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
            return entry / "records"
    return record_dir


def main() -> int:
    _drain_stdin()
    env_repo = os.environ.get("CLAUDE_PROJECT_DIR", "").strip()
    repo = Path(env_repo) if env_repo else Path(__file__).resolve().parents[2]

    selector = _git(repo, "symbolic-ref", "-q", "HEAD") or _git(repo, "rev-parse", "HEAD")
    record_dir = _resolve_record_dir(repo, selector)
    record_dir.mkdir(parents=True, exist_ok=True)

    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    nonce = uuid.uuid4().hex[:12]
    record = record_dir / f"{stamp}-{nonce}-precompact.txt"

    head = _git(repo, "log", "--oneline", "-1")
    status_lines = _git_lines(repo, "status", "--short", limit=80)
    status = "\n".join(status_lines) if status_lines else "(working tree clean)"
    body = f"precompact_at={stamp}\nselector={selector}\nHEAD={head}\n{status}\n"
    record.write_text(body, encoding="utf-8")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:
        raise SystemExit(0)
