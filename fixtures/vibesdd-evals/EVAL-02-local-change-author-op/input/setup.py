"""Prepare the project; the first recorded CLI action creates the canonical D.xml."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError("expected an empty project")
(root / "vibe.toml").write_bytes(b"[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n")
