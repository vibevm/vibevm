"""Greenfield input: nothing is authored before init."""
from pathlib import Path
import sys

work = Path(sys.argv[1])
if not work.is_dir() or any(work.iterdir()):
    raise SystemExit("expected an empty consumer work tree")
