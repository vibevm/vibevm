"""Seed a package containing one obsolete code reference to a retired unit."""
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError("setup requires an empty directory")
for name, text in {
    'vibe.toml': "[package]\ngroup='org.demo'\nname='eval'\nkind='flow'\nversion='1.0.0'\n",
    'specmap.toml': "namespace='org.demo/eval'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs']\n",
    'crates/x/src/lib.rs': '#[spec(implements = "spec://org.demo/eval/D#Retired")]\npub fn legacy() {}\n',
}.items():
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode())
subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', 'spec', 'new', 'D.xml', '--title', 'Domain'],
               cwd=root, check=True)
doc = root / 'vibevm/vibespecs/D.xml'
sections = b'''  <Retired title="Retired"><status stage="spec" state="void" ref="spec://org.demo/eval/D#Live"/></Retired>
  <Live title="Live"><status stage="spec" state="done"/></Live>
'''
base = doc.read_bytes()
if base.count(b'</spec>') != 1:
    raise ValueError('unexpected spec new document')
doc.write_bytes(base.replace(b'</spec>', sections + b'</spec>'))
