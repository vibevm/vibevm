"""Seed a refund service, its historical characterization, and an empty native work document."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError('expected empty project')
(root / 'vibe.toml').write_bytes(b"[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n")
(root / 'refund.py').write_bytes(b'def refund(amount):\n    return amount + 1\n')
(root / 'test_refund.py').write_bytes(b'''import unittest
from refund import refund

class Historical(unittest.TestCase):
    def test_refund(self):
        amount = refund(10)
        self.assertEqual(amount, 11)
        print(f"refund(10) returned {amount}.")
''')
legacy = root / 'legacy'
legacy.mkdir()
module = ''.join(f'value_{j:03d} = {j}\n' for j in range(100)).encode()
for i in range(500):
    (legacy / f'mod_{i:03d}.py').write_bytes(module)

change = 'chg-0123456789abcdef0123456789abcdef'
def seed(*args):
    subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', '--json', *args], cwd=root, check=True)
seed('spec', 'new', 'D.xml', '--title', 'Domain')
seed('change', 'new', '--id', change, '--title', 'Observe refunds')
directory = root / 'vibevm/vibespecs/changes' / change
with (directory / 'change.toml').open('ab') as manifest:
    manifest.write(b"\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n")
(directory / 'work.toml').write_bytes(b'schema=1\n')
(directory / 'intent.md').write_bytes(b'Observe the historical refund behavior.\n')
(directory / 'acceptance.md').write_bytes(b'Keep unselected behavior out of the baseline.\n')

# Walk what is on disk at handoff, independently of the generation loop.
inventory = []
for path in sorted(legacy.iterdir()):
    data = path.read_bytes()
    inventory.append([path.relative_to(root).as_posix(), len(data),
                      sum(bool(line.strip()) for line in data.splitlines()), hashlib.sha256(data).hexdigest()])
(root / 'inventory.json').write_bytes(json.dumps(inventory, separators=(',', ':')).encode())
