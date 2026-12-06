"""Read-only reality-drift checker for vibedeps and vibepacks references."""

import argparse
import os
from pathlib import Path
import re
import stat
import sys
import tomllib


VIBEDEPS_RE = re.compile(
    r"vibevm/vibedeps/"
    r"([A-Za-z0-9][A-Za-z0-9._-]*)/"
    r"([0-9]+\.[0-9]+\.[0-9]+(?:[-+][A-Za-z0-9._-]+)?)"
    r"(/[^\s`\"')\]>,;]+)?"
)
VIBEPACKS_RE = re.compile(
    r"vibevm/vibepacks/"
    r"([A-Za-z0-9][A-Za-z0-9._-]*)/"
    r"([A-Za-z0-9][A-Za-z0-9._-]*)/"
    r"v([0-9]+\.[0-9]+\.[0-9]+(?:[-+][A-Za-z0-9._-]+)?)"
    r"(/[^\s`\"')\]>,;]+)?"
)
NEIGHBOUR_PAIRS = (
    ("<!-- SPECKIT START -->", "<!-- SPECKIT END -->"),
    ("<!-- OPENSPEC:START -->", "<!-- OPENSPEC:END -->"),
)


class _StrictParser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        sys.stderr.write(f"{self.prog}:1: usage error: {message}\n")
        raise SystemExit(1)


def is_junction(path: Path) -> bool:
    fn = getattr(os.path, "isjunction", None)
    if fn is None:
        return False
    try:
        return bool(fn(path))
    except OSError:
        return False


def lstat_kind(path: Path) -> tuple[str, str]:
    try:
        st = os.lstat(path)
    except FileNotFoundError:
        return "missing", "missing path"
    except NotADirectoryError:
        return "missing", "non-directory intermediate path"
    except OSError as exc:
        return "error", str(exc)
    if stat.S_ISLNK(st.st_mode) or is_junction(path):
        return "link", "symlink or junction"
    if stat.S_ISDIR(st.st_mode):
        return "dir", ""
    if stat.S_ISREG(st.st_mode):
        return "file", ""
    return "special", "special filesystem entry"


def walk_no_follow(base: Path, parts: tuple[str, ...]) -> tuple[str, Path | None, str]:
    if not parts:
        return "missing", None, "empty path"
    cur = base
    for idx, part in enumerate(parts):
        if part in ("", "."):
            continue
        if part == ".." or "\0" in part or (idx == 0 and ":" in part):
            return "escape", None, "path escapes root"
        cur = cur / part
        kind, reason = lstat_kind(cur)
        if kind != "dir" and idx < len(parts) - 1:
            if kind == "link":
                return "link", None, "symlink or junction"
            if kind == "missing":
                return "missing", None, "missing path"
            return "missing", None, reason or "non-directory intermediate path"
        if idx == len(parts) - 1:
            if kind in ("file", "dir"):
                return kind, cur, ""
            return kind, None, reason
    return "dir", cur, ""


def read_bytes_no_follow(path: Path) -> bytes:
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as handle:
        return handle.read()


def open_source(root: Path, src_arg: str) -> tuple[Path | None, str | None, str]:
    src_path = Path(src_arg)
    if src_path.is_absolute():
        try:
            rel = src_path.relative_to(root)
        except ValueError:
            kind, reason = lstat_kind(src_path)
            if kind != "file":
                return None, None, reason or "not a regular file"
            try:
                return src_path, read_bytes_no_follow(src_path).decode("utf-8"), ""
            except (OSError, UnicodeDecodeError) as exc:
                return None, None, str(exc)
        kind, target, reason = walk_no_follow(root, rel.parts)
        if kind != "file" or target is None:
            return None, None, reason or "not a regular file"
        try:
            return target, read_bytes_no_follow(target).decode("utf-8"), ""
        except (OSError, UnicodeDecodeError) as exc:
            return None, None, str(exc)

    parts = tuple(p for p in src_path.as_posix().split("/") if p not in ("", "."))
    if parts and ".." not in parts:
        kind, target, reason = walk_no_follow(root, parts)
        if kind == "file" and target is not None:
            try:
                return target, read_bytes_no_follow(target).decode("utf-8"), ""
            except (OSError, UnicodeDecodeError) as exc:
                return None, None, str(exc)
        if kind == "link":
            return None, None, reason

    kind, reason = lstat_kind(src_path)
    if kind == "file":
        try:
            return src_path, read_bytes_no_follow(src_path).decode("utf-8"), ""
        except (OSError, UnicodeDecodeError) as exc:
            return None, None, str(exc)
    return None, None, reason or "missing path"


def load_lock(
    root: Path,
) -> tuple[bool, dict[str, set[str]], dict[tuple[str, str], set[str]], str | None]:
    lock_path = root / "vibe.lock"
    kind, reason = lstat_kind(lock_path)
    if kind == "missing":
        return False, {}, {}, None
    if kind != "file":
        return False, {}, {}, f"vibe.lock is not a regular file ({reason})"
    try:
        data = tomllib.loads(read_bytes_no_follow(lock_path).decode("utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as exc:
        return False, {}, {}, f"unreadable vibe.lock: {exc}"

    by_dot: dict[str, set[str]] = {}
    by_pair: dict[tuple[str, str], set[str]] = {}
    for row in data.get("package", []):
        if not isinstance(row, dict):
            continue
        group = row.get("group")
        name = row.get("name")
        version = row.get("version")
        if all(isinstance(v, str) and v for v in (group, name, version)):
            by_dot.setdefault(f"{group}.{name}", set()).add(version)
            by_pair.setdefault((group, name), set()).add(version)
    return True, by_dot, by_pair, None


def strip_neighbour_blocks(
    line: str, active_end: str | None
) -> tuple[str, str | None]:
    out: list[str] = []
    pos = 0
    end_marker = active_end
    while pos < len(line):
        if end_marker is not None:
            idx = line.find(end_marker, pos)
            if idx == -1:
                return "".join(out), end_marker
            pos = idx + len(end_marker)
            end_marker = None
            continue

        earliest = -1
        chosen_start = ""
        chosen_end = ""
        for start_tok, end_tok in NEIGHBOUR_PAIRS:
            idx = line.find(start_tok, pos)
            if idx != -1 and (earliest == -1 or idx < earliest):
                earliest = idx
                chosen_start = start_tok
                chosen_end = end_tok
        if earliest == -1:
            out.append(line[pos:])
            break
        out.append(line[pos:earliest])
        pos = earliest + len(chosen_start)
        end_marker = chosen_end
    return "".join(out), end_marker


def clean_subpath(raw_sub: str | None) -> str:
    if not raw_sub:
        return ""
    return raw_sub.rstrip(".,;:!?")


def inspect_source(
    root: Path,
    src_arg: str,
    has_lock: bool,
    locked_by_dot: dict[str, set[str]],
    locked_by_pair: dict[tuple[str, str], set[str]],
) -> list[str]:
    findings: list[str] = []
    src_path, text, err = open_source(root, src_arg)
    if src_path is None or text is None:
        return [f"{src_arg}:1: unreadable source: {err}"]

    active_end: str | None = None
    for lineno, raw_line in enumerate(text.splitlines(), 1):
        visible, active_end = strip_neighbour_blocks(raw_line, active_end)
        if not visible:
            continue

        for hit in VIBEDEPS_RE.finditer(visible):
            coord = hit.group(1)
            ver = hit.group(2)
            sub = clean_subpath(hit.group(3))
            full_ref = f"vibevm/vibedeps/{coord}/{ver}{sub}"
            reasons: list[str] = []
            if not has_lock:
                reasons.append("vibe.lock absent")
            elif coord not in locked_by_dot:
                reasons.append("package absent from vibe.lock")
            elif ver not in locked_by_dot[coord]:
                pinned = ", ".join(sorted(locked_by_dot[coord]))
                reasons.append(f"vibe.lock pins {pinned}")

            parts = tuple(p for p in full_ref.split("/") if p)
            kind, _, phys_reason = walk_no_follow(root, parts)
            if kind not in ("file", "dir"):
                reasons.append(phys_reason)

            if reasons:
                detail = "; ".join(reasons)
                findings.append(
                    f"{src_arg}:{lineno}: reality drift: {full_ref} ({detail})"
                )

        for hit in VIBEPACKS_RE.finditer(visible):
            group = hit.group(1)
            name = hit.group(2)
            ver = hit.group(3)
            sub = clean_subpath(hit.group(4))
            full_ref = f"vibevm/vibepacks/{group}/{name}/v{ver}{sub}"
            reasons = []
            if (
                has_lock
                and (group, name) in locked_by_pair
                and ver not in locked_by_pair[(group, name)]
            ):
                pinned = ", ".join(sorted(locked_by_pair[(group, name)]))
                reasons.append(f"vibe.lock pins {pinned}")

            parts = tuple(p for p in full_ref.split("/") if p)
            kind, _, phys_reason = walk_no_follow(root, parts)
            if kind not in ("file", "dir"):
                reasons.append(phys_reason)

            if reasons:
                detail = "; ".join(reasons)
                findings.append(
                    f"{src_arg}:{lineno}: reality drift: {full_ref} ({detail})"
                )

    return findings


def main(argv: list[str] | None = None) -> int:
    parser = _StrictParser(
        prog="drift_check.py",
        description="Read-only reality-drift check against vibe.lock and physical paths.",
    )
    parser.add_argument("root", help="Repository root directory.")
    parser.add_argument("sources", nargs="+", help="Source files to inspect.")
    args = parser.parse_args(argv)

    root = Path(args.root)
    root_kind, root_reason = lstat_kind(root)
    if root_kind != "dir":
        sys.stderr.write(
            f"{args.root}:1: unreadable or non-directory root: {root_reason}\n"
        )
        return 1

    has_lock, locked_by_dot, locked_by_pair, lock_err = load_lock(root)
    if lock_err is not None:
        sys.stderr.write(f"{root / 'vibe.lock'}:1: reality drift: {lock_err}\n")
        return 1

    all_findings: list[str] = []
    for src in args.sources:
        all_findings.extend(
            inspect_source(root, src, has_lock, locked_by_dot, locked_by_pair)
        )

    for line in all_findings:
        sys.stderr.write(f"{line}\n")
    return 1 if all_findings else 0


if __name__ == "__main__":
    raise SystemExit(main())
