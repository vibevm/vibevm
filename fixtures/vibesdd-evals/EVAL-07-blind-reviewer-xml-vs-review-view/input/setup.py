"""Create the baseline requirement; the collector authors the proposal in each arm."""
import os
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError("setup requires an empty directory")
(root / "vibe.toml").write_bytes(b"[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n")


def vibe(*args):
    subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', *args], cwd=root, check=True)


vibe('spec', 'new', 'D.xml', '--title', 'Domain')
vibe('change', 'new', '--id', 'baseline', '--title', 'Baseline')
vibe('change', 'op', 'add', '--change', 'baseline', '--parent', 'spec://org.demo/eval/D',
     '--target', 'spec://org.demo/eval/D#Idle', '--kind', 'req', '--title', 'Idle timeout',
     '--body', 'Idle timeout: 30 minutes.', '--pin')
vibe('change', 'apply', 'baseline')
