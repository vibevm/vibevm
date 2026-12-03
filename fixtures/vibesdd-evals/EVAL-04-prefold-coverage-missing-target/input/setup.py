"""Seed the source-map inputs; the recorded CLI actions author the spec and change."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError("setup requires an empty directory")
for name, text in {
    "vibe.toml": "[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n",
    "specmap.toml": 'namespace="org.demo/eval"\nscan_roots=["crates/*"]\nspec_roots=["vibevm/vibespecs"]\n',
    "crates/x/src/lib.rs": "pub struct Receipt;\n",
}.items():
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode())
