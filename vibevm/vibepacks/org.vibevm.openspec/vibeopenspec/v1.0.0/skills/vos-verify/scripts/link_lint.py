"""Check local Markdown destinations without following aliases or contacting a server."""

import os
import re
import stat
import sys
from pathlib import Path, PureWindowsPath
from urllib.parse import unquote


def local_file(root, base, spelling):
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
        if stat.S_ISLNK(mode) or (hasattr(current, 'is_junction') and current.is_junction()):
            raise ValueError(f"link traversal: {spelling!r}")
    if not stat.S_ISREG(current.lstat().st_mode):
        raise ValueError(f"not a file: {spelling!r}")
    return current


# Inline links (including images) and reference definitions. Angle brackets
# quote spaces; a bare destination can contain balanced parentheses.
START = re.compile(r"(?<!\\)\]\(\s*|^ {0,3}\[[^\]]+\]:\s*")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")


def destinations(lines):
    fence = None
    for number, line in enumerate(lines, 1):
        mark = FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence) and not mark[2].strip():
                fence = None
            continue
        if mark:
            fence = mark[1]
            continue
        if line.startswith(('    ', '\t')):
            continue
        line = re.sub(r"(`+)(.*?)\1", lambda m: ' ' * len(m[0]), line)
        for start in START.finditer(line):
            rest = line[start.end():]
            if rest.startswith('<') and '>' in rest:
                yield number, rest[1:rest.index('>')]
                continue
            depth = 0
            end = 0
            while end < len(rest) and not rest[end].isspace():
                if rest[end] == ')' and depth == 0:
                    break
                depth += (rest[end] == '(') - (rest[end] == ')')
                end += 1
            yield number, rest[:end]


def main(args):
    if len(args) < 2:
        print('usage: link_lint.py ROOT SOURCE [SOURCE ...]', file=sys.stderr)
        return 1
    try:
        root = Path(args[0]).absolute()
        if root.resolve(strict=True) != root or not root.is_dir():
            raise ValueError('project root is not a physical directory')
    except (OSError, ValueError, RuntimeError) as err:
        print(f'{args[0]}:1: {err}', file=sys.stderr)
        return 1
    failed = False
    for name in args[1:]:
        try:
            source = local_file(root, root, name)
            if source.suffix.lower() != '.md':
                raise ValueError('expected a Markdown source')
            lines = source.read_text(encoding='utf-8').splitlines()
        except (OSError, ValueError) as err:
            print(f'{name}:1: {err}', file=sys.stderr)
            failed = True
            continue
        for number, url in destinations(lines):
            if url.lower().startswith(('http://', 'https://', 'mailto:')):
                continue
            path = unquote(url.partition('#')[0])
            if not path:
                continue
            try:
                if re.match(r'^[a-zA-Z][a-zA-Z0-9+.-]*:', path):
                    raise ValueError(f'not a local file destination: {path!r}')
                target = local_file(root, source.parent, path)
                if not os.access(target, os.R_OK):
                    raise ValueError(f'unreadable: {path!r}')
            except (OSError, ValueError) as err:
                print(f'{name}:{number}: {err}', file=sys.stderr)
                failed = True
    return int(failed)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
