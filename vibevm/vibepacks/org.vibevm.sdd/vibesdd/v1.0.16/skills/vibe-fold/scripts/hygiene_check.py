"""Read-only hygiene checker for completed work-item refs and Markdown anchors."""

import argparse
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
from urllib.parse import unquote


FENCE_RE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")
COMPLETED_TASK_RE = re.compile(r"^\s*[-*+]\s+\[[xX]\]\s+(.*)$")
HEADING_RE = re.compile(r"^\s{0,3}#{1,6}[ \t]+(.+?)(?:[ \t]+#+[ \t]*)?$")
MD_LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
SCHEME_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
URL_RE = re.compile(r"(?:https?|spec|file|mailto)://\S+|mailto:\S+")
REL_PATH_RE = re.compile(
    r"^(?:\./|\.\./)?[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)+\.[A-Za-z][A-Za-z0-9]{0,9}$"
)
BARE_PATH_RE = re.compile(
    r"(?<![A-Za-z0-9_./:-])"
    r"((?:\./)?[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)+\.[A-Za-z][A-Za-z0-9]{0,9})"
    r"(?=(?:(?:::|#|:)[A-Za-z0-9_.:/#-]*)?(?:[\s,.;:)\]`\"']|$))"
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


def resolve_relative_within_root(
    root: Path, base_dir: Path, target: str
) -> tuple[str, Path | None, str]:
    if not target or target.startswith(("/", "~")) or "\0" in target:
        return "escape", None, "non-relative path"
    raw_parts = target.replace("\\", "/").split("/")
    try:
        base_rel = base_dir.relative_to(root)
        combined: list[str] = list(base_rel.parts)
    except ValueError:
        combined = []
        base_for_walk = base_dir
        for part in raw_parts:
            if part in ("", "."):
                continue
            if part == "..":
                return "escape", None, "path escapes source directory"
            combined.append(part)
        return walk_no_follow(base_for_walk, tuple(combined))

    for part in raw_parts:
        if part in ("", "."):
            continue
        if part == "..":
            if not combined:
                return "escape", None, "path escapes root"
            combined.pop()
        else:
            combined.append(part)
    return walk_no_follow(root, tuple(combined))


def read_text_no_follow(path: Path) -> str:
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as handle:
        return handle.read().decode("utf-8")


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
                return src_path, read_text_no_follow(src_path), ""
            except (OSError, UnicodeDecodeError) as exc:
                return None, None, str(exc)
        kind, target, reason = walk_no_follow(root, rel.parts)
        if kind != "file" or target is None:
            return None, None, reason or "not a regular file"
        try:
            return target, read_text_no_follow(target), ""
        except (OSError, UnicodeDecodeError) as exc:
            return None, None, str(exc)

    parts = tuple(p for p in src_path.as_posix().split("/") if p not in ("", "."))
    if parts and ".." not in parts:
        kind, target, reason = walk_no_follow(root, parts)
        if kind == "file" and target is not None:
            try:
                return target, read_text_no_follow(target), ""
            except (OSError, UnicodeDecodeError) as exc:
                return None, None, str(exc)
        if kind == "link":
            return None, None, reason

    kind, reason = lstat_kind(src_path)
    if kind == "file":
        try:
            return src_path, read_text_no_follow(src_path), ""
        except (OSError, UnicodeDecodeError) as exc:
            return None, None, str(exc)
    return None, None, reason or "missing path"


def slugify_heading(text: str) -> tuple[str, str]:
    plain = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    plain = plain.replace("`", "")
    plain = re.sub(r"<[^>]+>", "", plain)
    plain = plain.strip().lower()
    kept = [ch for ch in plain if ch.isalnum() or ch in (" ", "-", "_")]
    exact = "".join(kept).replace(" ", "-")
    collapsed = re.sub(r"-+", "-", exact).strip("-")
    return exact, collapsed


def extract_anchors(text: str) -> set[str]:
    anchors: set[str] = set()
    counts: dict[str, int] = {}
    fence_char = ""
    fence_len = 0
    for line in text.splitlines():
        fence_hit = FENCE_RE.match(line)
        if fence_hit:
            marker = fence_hit.group(1)
            if not fence_char:
                fence_char = marker[0]
                fence_len = len(marker)
            elif marker[0] == fence_char and len(marker) >= fence_len:
                fence_char = ""
                fence_len = 0
            continue
        if fence_char:
            continue
        heading_hit = HEADING_RE.match(line)
        if not heading_hit:
            continue
        exact, collapsed = slugify_heading(heading_hit.group(1))
        if not exact:
            continue
        seen = counts.get(exact, 0)
        counts[exact] = seen + 1
        if seen == 0:
            anchors.add(exact)
            if collapsed:
                anchors.add(collapsed)
        else:
            anchors.add(f"{exact}-{seen}")
            if collapsed:
                anchors.add(f"{collapsed}-{seen}")
    return anchors


def strip_inline_code(line: str) -> str:
    parts = line.split("`")
    out: list[str] = []
    for idx, part in enumerate(parts):
        if idx % 2 == 0 or idx == len(parts) - 1:
            out.append(part)
        else:
            out.append(" " * len(part))
    return "".join(out)


def strip_ref_suffix(token: str) -> str:
    cleaned = token.strip().strip("`\"'()[]<>")
    cleaned = cleaned.rstrip(",.;:")
    if "::" in cleaned:
        cleaned = cleaned.split("::", 1)[0]
    if "#" in cleaned:
        cleaned = cleaned.split("#", 1)[0]
    if ":" in cleaned:
        head, tail = cleaned.split(":", 1)
        if tail and tail.split(":", 1)[0].isdigit():
            cleaned = head
    return cleaned


def extract_task_refs(rest: str) -> list[tuple[str, bool]]:
    """Return list of (ref_path, from_markdown_link) in source order."""
    refs: list[tuple[str, bool]] = []
    seen: set[str] = set()

    def add(candidate: str, is_link: bool) -> None:
        if candidate and candidate not in seen:
            seen.add(candidate)
            refs.append((candidate, is_link))

    cleaned_line = URL_RE.sub(" ", rest)
    for link_hit in MD_LINK_RE.finditer(cleaned_line):
        raw_dest = link_hit.group(1).strip().split()[0].strip("<>")
        if not raw_dest or raw_dest.startswith("#") or SCHEME_RE.match(raw_dest):
            continue
        file_part = raw_dest.split("#", 1)[0]
        if file_part and not file_part.startswith(("/", "~")):
            add(file_part, True)

    segments = cleaned_line.split("`")
    for idx in range(1, len(segments) - 1, 2):
        for raw_tok in segments[idx].split():
            if "://" in raw_tok or raw_tok.startswith(("/", "~", "-")):
                continue
            cand = strip_ref_suffix(raw_tok)
            if REL_PATH_RE.match(cand):
                add(cand, False)

    non_code = strip_inline_code(cleaned_line)
    non_links = MD_LINK_RE.sub(" ", non_code)
    for bare_hit in BARE_PATH_RE.finditer(non_links):
        cand = bare_hit.group(1)
        if REL_PATH_RE.match(cand):
            add(cand, False)

    return refs


def check_task_ref(
    root: Path, source_dir: Path, ref: str, is_link: bool
) -> tuple[bool, str]:
    if ref.startswith(("./", "../")):
        kind, _, reason = resolve_relative_within_root(root, source_dir, ref)
        if kind in ("file", "dir"):
            return True, ""
        return False, reason

    parts = tuple(p for p in ref.replace("\\", "/").split("/") if p not in ("", "."))
    kind, _, reason = walk_no_follow(root, parts)
    if kind in ("file", "dir"):
        return True, ""
    if kind == "link":
        return False, reason
    if is_link:
        rel_kind, _, rel_reason = resolve_relative_within_root(root, source_dir, ref)
        if rel_kind in ("file", "dir"):
            return True, ""
        if rel_kind == "link":
            return False, rel_reason
    return False, reason


def inspect_source(
    root: Path,
    src_arg: str,
    check_refs: bool,
    check_anchors: bool,
    anchor_cache: dict[Path, set[str]],
) -> list[str]:
    findings: list[str] = []
    src_path, text, err = open_source(root, src_arg)
    if src_path is None or text is None:
        return [f"{src_arg}:1: unreadable source: {err}"]

    source_dir = src_path.parent
    if src_path not in anchor_cache:
        anchor_cache[src_path] = extract_anchors(text)

    fence_char = ""
    fence_len = 0
    for lineno, line in enumerate(text.splitlines(), 1):
        fence_hit = FENCE_RE.match(line)
        if fence_hit:
            marker = fence_hit.group(1)
            if not fence_char:
                fence_char = marker[0]
                fence_len = len(marker)
            elif marker[0] == fence_char and len(marker) >= fence_len:
                fence_char = ""
                fence_len = 0
            continue
        if fence_char:
            continue

        if check_refs:
            task_hit = COMPLETED_TASK_RE.match(line)
            if task_hit:
                for ref, is_link in extract_task_refs(task_hit.group(1)):
                    exists, reason = check_task_ref(root, source_dir, ref, is_link)
                    if not exists:
                        findings.append(
                            f"{src_arg}:{lineno}: phantom completion: {ref} ({reason})"
                        )

        if check_anchors:
            scan_line = strip_inline_code(line)
            for link_hit in MD_LINK_RE.finditer(scan_line):
                raw = link_hit.group(1).strip()
                if not raw:
                    continue
                dest = raw.split()[0].strip("<>")
                if "#" not in dest or SCHEME_RE.match(dest) or "://" in dest:
                    continue
                target_part, fragment = dest.split("#", 1)
                if not fragment:
                    continue
                norm_frag = unquote(fragment).lower()
                if not target_part:
                    target_anchors = anchor_cache[src_path]
                    if norm_frag not in target_anchors:
                        findings.append(
                            f"{src_arg}:{lineno}: missing anchor: #{fragment}"
                        )
                    continue

                kind, target_path, reason = resolve_relative_within_root(
                    root, source_dir, target_part
                )
                if kind != "file" or target_path is None:
                    findings.append(
                        f"{src_arg}:{lineno}: missing anchor: {dest} ({reason})"
                    )
                    continue
                if target_path not in anchor_cache:
                    try:
                        target_text = read_text_no_follow(target_path)
                    except (OSError, UnicodeDecodeError) as exc:
                        findings.append(
                            f"{src_arg}:{lineno}: missing anchor: {dest} ({exc})"
                        )
                        continue
                    anchor_cache[target_path] = extract_anchors(target_text)
                if norm_frag not in anchor_cache[target_path]:
                    findings.append(
                        f"{src_arg}:{lineno}: missing anchor: {dest}"
                    )

    return findings


def main(argv: list[str] | None = None) -> int:
    parser = _StrictParser(
        prog="hygiene_check.py",
        description="Read-only check for completed work-item refs and Markdown anchors.",
    )
    parser.add_argument(
        "--task-refs",
        action="store_true",
        help="Check completed - [x] repo-relative file references.",
    )
    parser.add_argument(
        "--anchors",
        action="store_true",
        help="Check Markdown #fragment ATX heading anchors.",
    )
    parser.add_argument("root", help="Repository root directory.")
    parser.add_argument("sources", nargs="*", help="Markdown source files to inspect.")
    parser.add_argument("--merge-gate", action="store_true", help="Check all changes and landing maps before integration.")
    args = parser.parse_args(argv)
    if not args.sources and not args.merge_gate:
        parser.error("provide Markdown sources or --merge-gate")

    check_refs = args.task_refs or not args.anchors
    check_anchors = args.anchors or not args.task_refs

    root = Path(args.root)
    root_kind, root_reason = lstat_kind(root)
    if root_kind != "dir":
        sys.stderr.write(
            f"{args.root}:1: unreadable or non-directory root: {root_reason}\n"
        )
        return 1

    anchor_cache: dict[Path, set[str]] = {}
    all_findings: list[str] = []
    if args.merge_gate:
        try:
            result = subprocess.run(["vibe", "change", "check", "--merge-gate", "--path", str(root)], check=False)
            if result.returncode:
                all_findings.append("merge gate refused; reconcile changes before integration")
        except OSError as exc:
            all_findings.append(f"cannot run merge gate: {exc}")
    for src in args.sources:
        all_findings.extend(
            inspect_source(root, src, check_refs, check_anchors, anchor_cache)
        )

    for line in all_findings:
        sys.stderr.write(f"{line}\n")
    return 1 if all_findings else 0


if __name__ == "__main__":
    raise SystemExit(main())
