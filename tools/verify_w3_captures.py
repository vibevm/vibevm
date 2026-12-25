#!/usr/bin/env python3
"""Check W3 terminal artifacts. Pass the parent of w3 and w3-live."""
import argparse
import re
import struct
from pathlib import Path

SGR = re.compile(r'\x1b\[[0-9;:]*m')
RESTRICTED = re.compile(r'\b(?:or[c]a|oc[k]l)\b', re.I)


def check(path):
    raw = path.read_text(encoding='utf-8')
    text = SGR.sub('', raw)
    t0 = path.stem.endswith('-T0')
    if not text.strip():
        yield 'empty frame'
    if RESTRICTED.search(text):
        yield 'restricted term'
    for token in ('**', 'PRIMARY', 'Live preview', 'Plugin failed'):
        if token in text:
            yield f'unexpected {token!r}'
    if t0 and re.search(r'\x1b\[(?:\d+;)*[34]8;2;', raw):
        yield 'truecolor in T0'
    if path.name.startswith('unknown-'):
        marker = '?* auth-retry' if t0 else '?● auth-retry'
        if marker not in text:
            yield f'missing {marker}'
    if path.name.startswith('direct-open-'):
        lines = [line for line in text.splitlines()
                 if 'Mouse capture:' in line or 'Захват мыши:' in line]
        arrow, sep = ('->', '|') if t0 else ('→', '·')
        if not lines or any(line.count(arrow) != 2 or sep not in line or
                            (not t0 and ('->' in line or '|' in line)) for line in lines):
            yield 'incorrect direct-open status'
    real = path.name.startswith('real-agent-')
    if real:
        # A completed turn uses the suggested-review card, not the generic preview.
        if not re.search(r'[│|]\s+Build checks passed\.\s*$', text, re.M):
            yield 'missing final message in Inbox preview'
    png = path.with_suffix('.png')
    if not png.exists():
        yield 'missing PNG'
    else:
        with png.open('rb') as image:
            header = image.read(24)
        if len(header) != 24 or not header.startswith(b'\x89PNG\r\n\x1a\n'):
            yield 'invalid PNG'
        elif real and struct.unpack('>II', header[16:]) != (2292, 1542):
            yield 'unexpected real-agent dimensions'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('captures', type=Path)
    root = parser.parse_args().captures
    replay, live = root / 'w3', root / 'w3-live'
    files = {f for folder in (replay, live) for f in folder.rglob('*.ansi')}
    required = {live / f'width-{w}-ru-T3.ansi' for w in (80, 100, 120)}
    for folder, name in [(replay, 'unknown'), (replay, 'direct-open'), (live, 'real-agent')]:
        for lang in ('ru', 'en'):
            for tier in ('T0', 'T3'):
                required.add(folder / f'{name}-{lang}-{tier}.ansi')
    errors = [(p, 'missing ANSI') for p in sorted(required - files)]
    errors.extend((p, issue) for p in sorted(files) for issue in check(p))
    for path, issue in errors:
        print(f'{path}: {issue}')
    print(f'{len(files)} ANSI frames, {len(errors)} errors')
    return int(bool(errors))


if __name__ == '__main__':
    raise SystemExit(main())
