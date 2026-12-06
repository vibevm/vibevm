"""Check local Markdown destinations without following aliases or contacting a server."""

import os
import re
import stat
import sys
import tomllib
import unicodedata
from pathlib import Path, PureWindowsPath
from urllib.parse import unquote


def local_entry(root, base, spelling):
    if not spelling or PureWindowsPath(spelling).anchor or "\\" in spelling:
        raise ValueError(f"not a project-relative path: {spelling!r}")
    current = base
    for part in Path(spelling).parts:
        if part == "..":
            if current == root:
                raise ValueError(f"outside project: {spelling!r}")
            current = current.parent
        else:
            current /= part
        mode = current.lstat().st_mode
        if stat.S_ISLNK(mode) or (hasattr(current, "is_junction") and current.is_junction()):
            raise ValueError(f"link traversal: {spelling!r}")
    return current


def local_file(root, base, spelling):
    current = local_entry(root, base, spelling)
    if not stat.S_ISREG(current.lstat().st_mode):
        raise ValueError(f"not a file: {spelling!r}")
    return current


# Inline links (including images) and reference definitions. Angle brackets
# quote spaces; a bare destination can contain balanced parentheses.
START = re.compile(r"(?<!\\)\]\(\s*|^ {0,3}\[[^\]]+\]:\s*")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")
ATX_HEADING = re.compile(r"^ {0,3}#{1,6}(?:[ \t]+(.*?))?[ \t]*$")
INLINE_TOKEN = re.compile(
    r"(`+)(.*?)\1|!?\[((?:`[^`]*`|[^\]])*)\](?:\([^)]*\)|\[[^\]]*\])"
)
BACKTICK_SPAN = re.compile(r"(`+)([^`]+?)\1")
COMPLETED_TASK = re.compile(r"^\s*[-*]\s+\[[xX]\]\s+")
TASK_REF_EXTS = (
    ".rs", ".py", ".md", ".toml", ".ts", ".js", ".go",
    ".json", ".yaml", ".yml", ".xml", ".sh",
)
NEIGHBOUR_BLOCKS = (
    (re.compile(r"<!--\s*SPECKIT\s+START\s*-->"), re.compile(r"<!--\s*SPECKIT\s+END\s*-->")),
    (re.compile(r"<!--\s*OPENSPEC:START\s*-->"), re.compile(r"<!--\s*OPENSPEC:END\s*-->")),
)
VIBEDEPS_REF = re.compile(
    r"(?<![A-Za-z0-9_-])"
    r"(vibevm/vibedeps/([A-Za-z0-9][A-Za-z0-9._-]*\.[A-Za-z0-9][A-Za-z0-9_-]*)"
    r"/([0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?)"
    r"(?:/[A-Za-z0-9._/-]+)?)"
)
VIBEPACKS_REF = re.compile(
    r"(?<![A-Za-z0-9_-])"
    r"(vibevm/vibepacks/([A-Za-z0-9][A-Za-z0-9._-]*)"
    r"/([A-Za-z0-9][A-Za-z0-9._-]*)"
    r"/v([0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?)"
    r"(?:/[A-Za-z0-9._/-]+)?)"
)


def fence_opens(line):
    mark = FENCE.match(line)
    if not mark:
        return None
    marker, info = mark[1], mark[2]
    if marker[0] == "`" and "`" in info:
        return None
    return marker[0], len(marker)


def fence_closes(line, fence):
    mark = FENCE.match(line)
    return bool(
        mark
        and mark[1][0] == fence[0]
        and len(mark[1]) >= fence[1]
        and not mark[2].strip()
    )


def destinations(lines):
    fence = None
    for number, line in enumerate(lines, 1):
        if fence is not None:
            if fence_closes(line, fence):
                fence = None
            continue
        opened = fence_opens(line)
        if opened is not None:
            fence = opened
            continue
        if line.startswith(("    ", "\t")):
            continue
        line = re.sub(r"(`+)(.*?)\1", lambda hit: " " * len(hit[0]), line)
        for start in START.finditer(line):
            rest = line[start.end():]
            if rest.startswith("<") and ">" in rest:
                yield number, rest[1:rest.index(">")]
                continue
            depth = 0
            end = 0
            while end < len(rest) and not rest[end].isspace():
                if rest[end] == ")" and depth == 0:
                    break
                depth += (rest[end] == "(") - (rest[end] == ")")
                end += 1
            yield number, rest[:end]


def heading_slug(raw):
    def unwrap(hit):
        if hit[1] is not None:
            return hit[2]
        return re.sub(r"(`+)(.*?)\1", r"\2", hit[3])

    text = INLINE_TOKEN.sub(unwrap, raw)
    text = re.sub(r"<[^>]+>", "", text)
    chars = []
    for ch in text.lower():
        if ch.isspace():
            chars.append(" ")
        elif ch in ("-", "_") or unicodedata.category(ch)[0] in ("L", "N"):
            chars.append(ch)
    return "".join(chars).strip().replace(" ", "-")


def extract_headings(lines):
    start_index = 0
    if lines and lines[0].strip() == "---":
        for idx in range(1, len(lines)):
            if lines[idx].strip() in ("---", "..."):
                start_index = idx + 1
                break

    seen = set()
    counts = {}
    fence = None
    in_comment = False

    for line in lines[start_index:]:
        if fence is not None:
            if fence_closes(line, fence):
                fence = None
            continue
        if in_comment:
            end_pos = line.find("-->")
            if end_pos == -1:
                continue
            line = line[end_pos + 3:]
            in_comment = False
        opened = fence_opens(line)
        if opened is not None:
            fence = opened
            continue
        while "<!--" in line:
            begin_pos = line.find("<!--")
            end_pos = line.find("-->", begin_pos + 4)
            if end_pos == -1:
                line = line[:begin_pos]
                in_comment = True
                break
            line = line[:begin_pos] + line[end_pos + 3:]
        if line.startswith(("    ", "\t")):
            continue
        heading = ATX_HEADING.match(line)
        if not heading or heading[1] is None:
            continue
        raw = re.sub(r"[ \t]+#+[ \t]*$", "", heading[1]).strip()
        if not raw or re.fullmatch(r"#+", raw):
            continue
        base = heading_slug(raw)
        if not base:
            continue
        slug = base
        if base in seen:
            suffix = counts.get(base, 1)
            while f"{base}-{suffix}" in seen:
                suffix += 1
            slug = f"{base}-{suffix}"
            counts[base] = suffix + 1
        seen.add(slug)
    return seen


def task_ref_candidates(lines):
    fence = None
    for number, line in enumerate(lines, 1):
        if fence is not None:
            if fence_closes(line, fence):
                fence = None
            continue
        opened = fence_opens(line)
        if opened is not None:
            fence = opened
            continue
        if not COMPLETED_TASK.match(line):
            continue
        for span in BACKTICK_SPAN.finditer(line):
            token = span[2]
            if not token or any(ch.isspace() for ch in token):
                continue
            if token.startswith("-") or "*" in token or "?" in token:
                continue
            if token.lower().startswith(("http://", "https://", "spec://")):
                continue
            if "/" in token or token.lower().endswith(TASK_REF_EXTS):
                yield number, token


def lines_outside_fences_and_neighbours(lines):
    fence = None
    active_end = None
    for number, line in enumerate(lines, 1):
        if fence is not None:
            if fence_closes(line, fence):
                fence = None
            continue
        if active_end is None:
            opened = fence_opens(line)
            if opened is not None:
                fence = opened
                continue
        text = line
        kept = []
        while text:
            if active_end is not None:
                end_hit = active_end.search(text)
                if not end_hit:
                    text = ""
                    break
                text = text[end_hit.end():]
                active_end = None
                continue
            earliest = None
            earliest_end = None
            for start_re, end_re in NEIGHBOUR_BLOCKS:
                hit = start_re.search(text)
                if hit and (earliest is None or hit.start() < earliest.start()):
                    earliest = hit
                    earliest_end = end_re
            if earliest is None:
                kept.append(text)
                break
            if earliest.start() > 0:
                kept.append(text[:earliest.start()])
            text = text[earliest.end():]
            active_end = earliest_end
        visible = "".join(kept)
        if visible:
            yield number, visible


def is_web_url_span(line, start_pos):
    left = start_pos
    while left > 0 and not line[left - 1].isspace() and line[left - 1] not in ("(", "<", "`", "'", '"', "["):
        left -= 1
    prefix = line[left:start_pos].lower()
    return prefix.startswith(("http://", "https://"))


def load_locked_versions(root):
    lock_path = root / "vibe.lock"
    try:
        lock_path.lstat()
    except FileNotFoundError:
        return {}
    checked = local_file(root, root, "vibe.lock")
    doc = tomllib.loads(checked.read_text(encoding="utf-8"))
    locked = {}
    for row in doc.get("package", []):
        group = row.get("group")
        pkg_name = row.get("name")
        version = row.get("version")
        if isinstance(group, str) and isinstance(pkg_name, str) and isinstance(version, str):
            locked.setdefault(f"{group}.{pkg_name}", set()).add(version)
    return locked


def check_reality_drift(root, name, lines, locked):
    issues = []
    for number, line in lines_outside_fences_and_neighbours(lines):
        for hit in VIBEDEPS_REF.finditer(line):
            if is_web_url_span(line, hit.start(1)):
                continue
            rel = hit[1].rstrip(".,;:/")
            slot_key = hit[2]
            ver = hit[3]
            reasons = []
            if slot_key in locked and ver not in locked[slot_key]:
                expected = ", ".join(sorted(locked[slot_key]))
                reasons.append(f"{slot_key}@{ver} differs from locked {expected}")
            try:
                local_entry(root, root, rel)
            except (OSError, ValueError) as err:
                reasons.append(str(err))
            if reasons:
                issues.append(f"{name}:{number}: reality drift: {'; '.join(reasons)}")
        for hit in VIBEPACKS_REF.finditer(line):
            if is_web_url_span(line, hit.start(1)):
                continue
            rel = hit[1].rstrip(".,;:/")
            try:
                local_entry(root, root, rel)
            except (OSError, ValueError) as err:
                issues.append(f"{name}:{number}: reality drift: {err}")
    return issues


def parse_args(args):
    check_anchors = False
    check_task_refs = False
    check_drift = False
    idx = 0
    while idx < len(args) and args[idx].startswith("-"):
        flag = args[idx]
        if flag == "--":
            idx += 1
            break
        if flag == "--anchors":
            check_anchors = True
        elif flag == "--task-refs":
            check_task_refs = True
        elif flag == "--reality-drift":
            check_drift = True
        else:
            raise ValueError(f"unknown option: {flag}")
        idx += 1
    return check_anchors, check_task_refs, check_drift, args[idx:]


def main(args):
    try:
        check_anchors, check_task_refs, check_drift, positional = parse_args(args)
    except ValueError as err:
        print(f"usage: link_lint.py [--anchors] [--task-refs] [--reality-drift] ROOT SOURCE [SOURCE ...] ({err})", file=sys.stderr)
        return 1
    if len(positional) < 2:
        print("usage: link_lint.py [--anchors] [--task-refs] [--reality-drift] ROOT SOURCE [SOURCE ...]", file=sys.stderr)
        return 1
    try:
        root = Path(positional[0]).absolute()
        if root.resolve(strict=True) != root or not root.is_dir():
            raise ValueError("project root is not a physical directory")
    except (OSError, ValueError, RuntimeError) as err:
        print(f"{positional[0]}:1: {err}", file=sys.stderr)
        return 1

    locked = {}
    if check_drift:
        try:
            locked = load_locked_versions(root)
        except (OSError, ValueError) as err:
            print(f"vibe.lock:1: {err}", file=sys.stderr)
            return 1

    headings_cache = {}

    def headings_for(target_path, target_lines=None):
        if target_path not in headings_cache:
            raw_lines = (
                target_lines
                if target_lines is not None
                else target_path.read_text(encoding="utf-8").splitlines()
            )
            headings_cache[target_path] = extract_headings(raw_lines)
        return headings_cache[target_path]

    failed = False
    for name in positional[1:]:
        try:
            source = local_file(root, root, name)
            if source.suffix.lower() != ".md":
                raise ValueError("expected a Markdown source")
            lines = source.read_text(encoding="utf-8").splitlines()
        except (OSError, ValueError) as err:
            print(f"{name}:1: {err}", file=sys.stderr)
            failed = True
            continue
        for number, url in destinations(lines):
            if url.lower().startswith(("http://", "https://", "mailto:")):
                continue
            path_part, sep, frag_part = url.partition("#")
            path = unquote(path_part)
            frag = unquote(frag_part) if sep else ""
            if not path:
                if check_anchors and frag:
                    if frag.lower() not in headings_for(source, lines):
                        print(f"{name}:{number}: missing anchor '#{frag}' in {name}", file=sys.stderr)
                        failed = True
                continue
            try:
                if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", path):
                    raise ValueError(f"not a local file destination: {path!r}")
                target = local_file(root, source.parent, path)
                if not os.access(target, os.R_OK):
                    raise ValueError(f"unreadable: {path!r}")
                if check_anchors and frag and target.suffix.lower() == ".md":
                    target_rel = target.relative_to(root).as_posix()
                    if frag.lower() not in headings_for(target):
                        print(
                            f"{name}:{number}: missing anchor '#{frag}' in {target_rel}",
                            file=sys.stderr,
                        )
                        failed = True
            except (OSError, ValueError) as err:
                print(f"{name}:{number}: {err}", file=sys.stderr)
                failed = True
        if check_task_refs:
            for number, token in task_ref_candidates(lines):
                try:
                    local_file(root, root, token)
                except (OSError, ValueError) as err:
                    print(f"{name}:{number}: phantom completion: {err}", file=sys.stderr)
                    failed = True
        if check_drift:
            for issue in check_reality_drift(root, name, lines, locked):
                print(issue, file=sys.stderr)
                failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
