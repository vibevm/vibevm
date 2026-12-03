"""Install the declared flow and its bootstrap default in an empty project."""
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
assert not any(root.iterdir())
subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', 'init', '.', '--group', 'org.demo',
                '--name', 'eval', '--from-flow', 'org.vibevm.world/vibesdd@1.0.14',
                '--registry', os.environ['VIBE_EVAL_REGISTRY']], cwd=root, check=True)
