"""Read-only hygiene checks for Spec Kit feature artifacts without following links."""

import re
import stat
import sys
import tomllib
from pathlib import Path, PureWindowsPath

FENCE_RE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")
TASK_DONE_RE = re.compile(r"^\s*[-*+]\s+\[[xX]\]\s+(.*)$")
CODE_SPAN_RE = re.compile(r"`([^`\n]+)`")
SCHEME_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*://")
KEY_TOKEN_RE = re.compile(r"^[A-Za-z0-9_.-]+$")

NEIGHBOUR_OPEN_RE = re.compile(
    r"<!--\s*(SPECKIT|OPENSPEC)(?::|\s+)START\s*-->", re.IGNORECASE
)
NEIGHBOUR_CLOSE_BY_KIND = {
    "SPECKIT": re.compile(r"<!--\s*SPECKIT(?::|\s+)END\s*-->", re.IGNORECASE),
    "OPENSPEC": re.compile(r"<!--\s*OPENSPEC(?::|\s+)END\s*-->", re.IGNORECASE),
}

VIBEDEPS_RE = re.compile(
    r"vibevm/vibedeps/([A-Za-z0-9._-]+)/([0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?)(?:/([A-Za-z0-9._/+~-]+))?"
)
VIBEPACKS_RE = re.compile(
    r"vibevm/vibepacks/([A-Za-z0-9._-]+)/([A-Za-z0-9._-]+)/v([0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?)(?:/([A-Za-z0-9._/+~-]+))?"
)

FILE_EXTENSIONS = frozenset({
    ".md", ".rs", ".py", ".toml", ".json", ".yaml", ".yml", ".xml",
    ".txt", ".sh", ".ps1", ".ts", ".tsx", ".js", ".jsx", ".go",
    ".c", ".h", ".cpp", ".hpp", ".java", ".rb", ".lock", ".sql",
    ".html", ".css",
})

USAGE = (
    "usage: hygiene_check.py [--task-refs] [--closed-vocab KEY:V1,V2,...] "
    "[--reality-drift] ROOT SOURCE [SOURCE ...]"
)


def _is_link_or_reparse(path, st):
    return (
        stat.S_ISLNK(st.st_mode)
        or bool(getattr(st, "st_file_attributes", 0) & 0x400)
        or (hasattr(path, "is_junction") and path.is_junction())
    )


def local_entry(root, base, spelling, require_file=True):
    if (
        not spelling
        or spelling.startswith("/")
        or PureWindowsPath(spelling).anchor
        or "\\" in spelling
    ):
        raise ValueError(f"not a project-relative path: {spelling!r}")
    current = base
    for part in Path(spelling).parts:
        if part in ("", "."):
            continue
        if part == "..":
            if current == root:
                raise ValueError(f"outside project: {spelling!r}")
            current = current.parent
        else:
            current = current / part
        st = current.lstat()
        if _is_link_or_reparse(current, st):
            raise ValueError(f"link traversal: {spelling!r}")
    st = current.lstat()
    if require_file:
        if not stat.S_ISREG(st.st_mode):
            raise ValueError(f"not a regular file: {spelling!r}")
    elif not (stat.S_ISREG(st.st_mode) or stat.S_ISDIR(st.st_mode)):
        raise ValueError(f"not a file or directory: {spelling!r}")
    return current


def local_file(root, base, spelling):
    return local_entry(root, base, spelling, require_file=True)


def _strip_loc_suffix(token):
    clean = token.partition("#")[0]
    return re.sub(r":\d+(?:-\d+)?$", "", clean)


def _is_path_candidate(token):
    if not token or any(ch.isspace() for ch in token):
        return False
    if SCHEME_RE.match(token) or token.startswith("mailto:"):
        return False
    if any(ch in token for ch in ("*", "?", "<", ">", "{", "}", "=")):
        return False
    if "/" in token or "\\" in token:
        return True
    clean = _strip_loc_suffix(token)
    suffix = Path(clean).suffix.lower()
    return suffix in FILE_EXTENSIONS and not clean.startswith(".")


def iter_unmasked_lines(lines):
    fence = None
    for number, line in enumerate(lines, 1):
        fence_hit = FENCE_RE.match(line)
        if fence:
            if fence_hit and fence_hit.group(1).startswith(fence) and not fence_hit.group(2).strip():
                fence = None
            continue
        if fence_hit:
            fence = fence_hit.group(1)
            continue
        yield number, line


def iter_non_neighbour_lines(lines):
    neighbour = None
    for number, line in iter_unmasked_lines(lines):
        rest = line
        kept = []
        while rest:
            if neighbour is not None:
                close_hit = NEIGHBOUR_CLOSE_BY_KIND[neighbour].search(rest)
                if close_hit:
                    neighbour = None
                    rest = rest[close_hit.end():]
                    continue
                rest = ""
                break
            open_hit = NEIGHBOUR_OPEN_RE.search(rest)
            if not open_hit:
                kept.append(rest)
                break
            kept.append(rest[:open_hit.start()])
            neighbour = open_hit.group(1).upper()
            rest = rest[open_hit.end():]
        visible = "".join(kept)
        if visible:
            yield number, visible


def check_task_refs(root, source, name, lines):
    findings = []
    for number, line in iter_unmasked_lines(lines):
        task_hit = TASK_DONE_RE.match(line)
        if not task_hit:
            continue
        for span in CODE_SPAN_RE.finditer(task_hit.group(1)):
            raw = span.group(1).strip()
            if not _is_path_candidate(raw):
                continue
            target_spelling = _strip_loc_suffix(raw)
            try:
                local_file(root, root, target_spelling)
            except FileNotFoundError as err:
                if "/" not in target_spelling and "\\" not in target_spelling and source.parent != root:
                    try:
                        local_file(root, source.parent, target_spelling)
                        continue
                    except (OSError, ValueError):
                        pass
                findings.append(f"{name}:{number}: phantom completion: {raw} ({err.strerror or err})")
            except (OSError, ValueError) as err:
                findings.append(f"{name}:{number}: phantom completion: {raw} ({err})")
    return findings


def check_closed_vocab(name, lines, vocab):
    findings = []
    compiled = []
    for key, allowed in vocab.items():
        escaped = re.escape(key)
        eq_pat = re.compile(
            rf"(?<![A-Za-z0-9_-]){escaped}=(?:\"([^\"\n]+)\"|'([^'\n]+)'|([^\s,;)\]`\"'<>|]+))"
        )
        colon_pat = re.compile(rf"`{escaped}:\s*([^`\n]+?)\s*`")
        compiled.append((key, allowed, eq_pat, colon_pat))
    for number, line in iter_unmasked_lines(lines):
        for key, allowed, eq_pat, colon_pat in compiled:
            for eq_hit in eq_pat.finditer(line):
                val = eq_hit.group(1) or eq_hit.group(2) or eq_hit.group(3)
                if val not in allowed and val.rstrip(".,;:") in allowed:
                    continue
                if val not in allowed:
                    val_clean = val.rstrip(".,;:")
                    findings.append(
                        f"{name}:{number}: closed vocabulary: undeclared value "
                        f"{val_clean!r} for {key!r} (allowed: {', '.join(sorted(allowed))})"
                    )
            for colon_hit in colon_pat.finditer(line):
                val = colon_hit.group(1)
                if val not in allowed:
                    findings.append(
                        f"{name}:{number}: closed vocabulary: undeclared value "
                        f"{val!r} for {key!r} (allowed: {', '.join(sorted(allowed))})"
                    )
    return findings


def load_lock(root):
    lock_path = root / "vibe.lock"
    try:
        st = lock_path.lstat()
    except FileNotFoundError:
        return None
    if _is_link_or_reparse(lock_path, st) or not stat.S_ISREG(st.st_mode):
        raise ValueError("vibe.lock is not a physical regular file")
    data = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    by_dot = {}
    by_pair = {}
    for pkg in data.get("package", []):
        group = pkg.get("group")
        pkg_name = pkg.get("name")
        version = pkg.get("version")
        if isinstance(group, str) and isinstance(pkg_name, str) and isinstance(version, str):
            by_dot.setdefault(f"{group}.{pkg_name}", set()).add(version)
            by_pair.setdefault((group, pkg_name), set()).add(version)
    return by_dot, by_pair


def _clean_subpath(subpath):
    if not subpath:
        return None
    cleaned = subpath.rstrip(".,;:/")
    return cleaned or None


def check_reality_drift(root, name, lines, locked):
    findings = []
    for number, line in iter_non_neighbour_lines(lines):
        for dep_hit in VIBEDEPS_RE.finditer(line):
            dot_id = dep_hit.group(1)
            ver = dep_hit.group(2)
            sub = _clean_subpath(dep_hit.group(3))
            rel = f"vibevm/vibedeps/{dot_id}/{ver}" + (f"/{sub}" if sub else "")
            if locked is not None:
                by_dot, _ = locked
                locked_vers = by_dot.get(dot_id)
                if not locked_vers:
                    findings.append(
                        f"{name}:{number}: reality drift: {rel} (package {dot_id!r} absent from vibe.lock)"
                    )
                    continue
                if ver not in locked_vers:
                    findings.append(
                        f"{name}:{number}: reality drift: {rel} "
                        f"(version {ver!r} != locked {', '.join(sorted(locked_vers))})"
                    )
                    continue
            if sub and ".." in Path(sub).parts:
                findings.append(f"{name}:{number}: reality drift: {rel} (subpath escapes slot)")
                continue
            try:
                local_entry(root, root, rel, require_file=False)
            except (OSError, ValueError) as err:
                findings.append(f"{name}:{number}: reality drift: {rel} ({err})")

        for pack_hit in VIBEPACKS_RE.finditer(line):
            group = pack_hit.group(1)
            pkg_name = pack_hit.group(2)
            ver = pack_hit.group(3)
            sub = _clean_subpath(pack_hit.group(4))
            rel = f"vibevm/vibepacks/{group}/{pkg_name}/v{ver}" + (f"/{sub}" if sub else "")
            if locked is not None:
                _, by_pair = locked
                locked_vers = by_pair.get((group, pkg_name))
                if locked_vers is not None and ver not in locked_vers:
                    findings.append(
                        f"{name}:{number}: reality drift: {rel} "
                        f"(version {ver!r} != locked {', '.join(sorted(locked_vers))})"
                    )
                    continue
            if sub and ".." in Path(sub).parts:
                findings.append(f"{name}:{number}: reality drift: {rel} (subpath escapes slot)")
                continue
            try:
                local_entry(root, root, rel, require_file=False)
            except (OSError, ValueError) as err:
                findings.append(f"{name}:{number}: reality drift: {rel} ({err})")
    return findings


def parse_args(argv):
    task_refs = False
    reality_drift = False
    vocab = {}
    positional = []
    idx = 0
    end_flags = False
    while idx < len(argv):
        arg = argv[idx]
        if not end_flags and arg == "--":
            end_flags = True
            idx += 1
            continue
        if not end_flags and arg == "--task-refs":
            task_refs = True
            idx += 1
            continue
        if not end_flags and arg == "--reality-drift":
            reality_drift = True
            idx += 1
            continue
        if not end_flags and (arg == "--closed-vocab" or arg.startswith("--closed-vocab=")):
            if arg == "--closed-vocab":
                if idx + 1 >= len(argv):
                    raise ValueError("--closed-vocab requires KEY:V1,V2,...")
                spec = argv[idx + 1]
                idx += 2
            else:
                spec = arg.split("=", 1)[1]
                idx += 1
            key, sep, raw_vals = spec.partition(":")
            values = [v.strip() for v in raw_vals.split(",") if v.strip()]
            if not sep or not KEY_TOKEN_RE.match(key) or not values:
                raise ValueError(f"invalid --closed-vocab specification: {spec!r}")
            vocab.setdefault(key, set()).update(values)
            continue
        if not end_flags and arg.startswith("-"):
            raise ValueError(f"unknown option: {arg!r}")
        positional.append(arg)
        idx += 1
    if not (task_refs or vocab or reality_drift):
        raise ValueError("at least one check flag is required")
    if len(positional) < 2:
        raise ValueError("ROOT and at least one SOURCE are required")
    return task_refs, vocab, reality_drift, positional[0], positional[1:]


def main(argv):
    try:
        task_refs, vocab, reality_drift, root_arg, sources = parse_args(argv)
    except ValueError as err:
        print(f"{USAGE}\nerror: {err}", file=sys.stderr)
        return 1

    try:
        root = Path(root_arg).absolute()
        st = root.lstat()
        if _is_link_or_reparse(root, st) or root.resolve(strict=True) != root or not stat.S_ISDIR(st.st_mode):
            raise ValueError("project root is not a physical directory")
    except (OSError, ValueError, RuntimeError) as err:
        print(f"{root_arg}:1: root error: {err}", file=sys.stderr)
        return 1

    locked = None
    if reality_drift:
        try:
            locked = load_lock(root)
        except (OSError, ValueError, tomllib.TOMLDecodeError) as err:
            print(f"vibe.lock:1: reality drift: {err}", file=sys.stderr)
            return 1

    failed = False
    for name in sources:
        try:
            source = local_file(root, root, name)
            lines = source.read_text(encoding="utf-8").splitlines()
        except (OSError, ValueError) as err:
            print(f"{name}:1: source error: {err}", file=sys.stderr)
            failed = True
            continue
        findings = []
        if task_refs:
            findings.extend(check_task_refs(root, source, name, lines))
        if vocab:
            findings.extend(check_closed_vocab(name, lines, vocab))
        if reality_drift:
            findings.extend(check_reality_drift(root, name, lines, locked))
        for item in findings:
            print(item, file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
