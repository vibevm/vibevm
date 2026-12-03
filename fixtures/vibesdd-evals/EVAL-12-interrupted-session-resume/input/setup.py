"""Recreate the interrupted change, without a test or a recorded outcome."""
import os
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError('setup needs empty scratch')
change = 'chg-0123456789abcdef0123456789abcdef'
(root/'vibe.toml').write_text("[package]\ngroup='org.demo'\nname='eval'\nkind='flow'\nversion='1.0.0'\n")

def vibe(*args):
    subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', *args], cwd=root, check=True)

vibe('spec', 'new', 'D.xml', '--title', 'Domain')
vibe('change', 'new', '--title', 'Receipt', '--id', change)
vibe('change', 'op', 'add', '--change', change, '--op-id', 'op-001', '--parent',
     'spec://org.demo/eval/D', '--target', 'spec://org.demo/eval/D#Receipt', '--kind',
     'req', '--key', 'Receipt', '--title', 'Receipt', '--pin')
folder = root/'vibevm/vibespecs/changes'/change
with (folder/'change.toml').open('a') as manifest:
    manifest.write("\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n")
(folder/'intent.md').write_text('# Intent\n@fact:INTENT Return the receipt value and cover it with test_receipt.\n')
(folder/'acceptance.md').write_text('# Acceptance\n@fact:ACCEPT test_receipt must check that receipt(4) returns 4.\n')
(folder/'work.toml').write_text("schema=1\n[[items]]\nid='work-test'\ntouches=['src/test_receipt.py']\n"
                               "needs=[{kind='verification',target='test_receipt.ReceiptTest.test_receipt'}]\n")
(root/'src').mkdir()
(root/'src/receipt.py').write_bytes(b'def receipt(value):\n    return value\n')
shutil.copytree(root/'src', root/'mutant')
subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
subprocess.run(['git', '-c', 'core.autocrlf=false', 'add', 'src/receipt.py'], cwd=root, check=True)
