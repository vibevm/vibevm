"""Seed a common requirement and two independent proposed texts in an empty checkout."""
from pathlib import Path
import os
import subprocess
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError('setup requires an empty directory')
(root / 'vibe.toml').write_bytes(b"[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n")
doc = 'spec://org.demo/eval/D'
for name, first, last in [('base', 10, 20), ('main', 11, 20), ('feature', 10, 21)]:
    lines = [f'First value is {first}.', *(f'Spacer {i}.' for i in range(1, 6)), f'Last value is {last}.']
    (root / f'{name}.txt').write_bytes(('\n\n'.join(lines) + '\n').encode())

def vibe(*args):
    subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', *args], cwd=root, check=True)

vibe('spec', 'new', 'D.xml', '--title', 'Domain')
vibe('change', 'new', '--id', 'seed', '--title', 'Seed')
vibe('change', 'op', 'add', '--change', 'seed', '--parent', doc, '--target', doc + '#Limit',
     '--title', 'Limit', '--kind', 'req', '--body-file', 'base.txt', '--pin')
vibe('change', 'apply', 'seed')
