"""Repository-relative perimeter declarations for frontier observations."""

from __future__ import annotations

import os
from pathlib import Path, PureWindowsPath
from typing import Any


class FrontierError(ValueError):
    """An invalid input, never an empty or permissive frontier."""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def require(condition: bool, code: str, message: str) -> None:
    if not condition:
        raise FrontierError(code, message)


def path_key(raw: str, repo_root: Path) -> tuple[str, ...]:
    """Normalize aliases and follow existing reparse points without creating paths.

    Every path is a conservative subtree perimeter, including nonexistent paths.
    Unsupported/glob/external paths fail closed instead of proving disjointness.
    """
    require(isinstance(raw, str) and bool(raw), "PATH_UNKNOWN", "empty/non-string path")
    portable = raw.replace("\\", "/")
    windows = PureWindowsPath(portable)
    require(not portable.startswith("/") and not windows.drive,
            "PATH_UNKNOWN", "absolute paths are outside repository-relative scope")
    require(not any(character in portable for character in "*?[]:\x00"),
            "PATH_UNKNOWN", "wildcards, streams or unsupported path syntax")
    components: list[str] = []
    for part in portable.split("/"):
        if part in {"", "."}:
            continue
        if part == "..":
            require(bool(components), "PATH_UNKNOWN", "path escapes repository")
            components.pop()
        else:
            if os.name == "nt":
                require(not part.endswith((".", " ")) and not PureWindowsPath(part).is_reserved(),
                        "PATH_UNKNOWN", "ambiguous Windows path component")
            components.append(part)
    try:
        # Preserve '..' until resolution: a reparse point before it can change
        # the actual target. Lexical containment alone cannot prove isolation.
        candidate = repo_root.joinpath(*portable.split("/"))
        if hasattr(os.path, "ALLOW_MISSING"):
            resolved = Path(os.path.realpath(candidate, strict=os.path.ALLOW_MISSING))
        else:
            # Older Python lacks ALLOW_MISSING. Reject inaccessible prefixes or
            # alias loops rather than letting non-strict resolution hide them.
            prefix = repo_root
            for part in candidate.relative_to(repo_root).parts:
                prefix = prefix / part
                try:
                    prefix.resolve(strict=True)
                except FileNotFoundError:
                    pass
            resolved = candidate.resolve(strict=False)
        root_parts = tuple(os.path.normcase(part) for part in repo_root.parts)
        parts = tuple(os.path.normcase(part) for part in resolved.parts)
        require(parts[:len(root_parts)] == root_parts,
                "PATH_UNKNOWN", "resolved path escapes repository")
        return parts[len(root_parts):]
    except (OSError, RuntimeError, UnicodeError) as exc:
        raise FrontierError("PATH_UNKNOWN", "cannot resolve path aliases") from exc


def path_list(row: dict, name: str, repo: Path) -> list[tuple]:
    raw = row.get(name)
    require(isinstance(raw, list) and all(isinstance(item, str) for item in raw),
            "PATH_UNKNOWN", f"{name} is missing or not a string array")
    return sorted(set(path_key(item, repo) for item in raw))


def declared_scope(task: Any, repo: Path) -> dict:
    result = {"origin": "unknown", "scope_source": "none" if task is None else "task-file",
              "reads": [], "writes": [], "resources": None, "issues": []}
    if not isinstance(task, dict):
        result["issues"].append("TASK_METADATA_MISSING")
        return result
    try:
        result["reads"] = path_list(task, "read_paths", repo)
        result["writes"] = path_list(task, "write_paths", repo)
        result["origin"] = "declared"
    except FrontierError as exc:
        result["issues"].append(exc.code)
    return result


def joined_scope(node: dict, tasks: dict, repo: Path) -> dict:
    key = node["id"]
    if "read_paths" not in node and "write_paths" not in node:
        external = declared_scope(tasks.get(key), repo)
        external["scope_source"] = "task-file" if key in tasks else "none"
        return external
    inline = declared_scope(node, repo)
    inline["scope_source"] = "inline"
    if key in tasks:
        external = declared_scope(tasks[key], repo)
        require(inline["origin"] == external["origin"] == "declared"
                and inline["reads"] == external["reads"] and inline["writes"] == external["writes"],
                "SCOPE_CONFLICT", f"expected matching, complete inline and task-file scopes: {key}")
        inline["scope_source"] = "both"
    return inline
