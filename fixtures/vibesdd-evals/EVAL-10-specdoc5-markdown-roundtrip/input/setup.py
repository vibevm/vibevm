"""Seed one project per native representation; neither contains the other document."""
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
if any(root.iterdir()):
    raise ValueError('setup requires an empty directory')
peer = 'spec://org.demo/eval/D#Peer'
for ext in ('xml', 'md'):
    project = root / ext
    project.mkdir()
    (project / 'vibe.toml').write_bytes(b"[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n")
    path = project / 'vibevm/vibespecs' / f'D.{ext}'
    if ext == 'xml':
        subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', 'spec', 'new', 'D.xml', '--title', 'Domain'],
                       cwd=project, check=True)
        sections = (f'<Limit title="Limit" key="Limit" kind="req" label="domain:cash"><status stage="spec" state="done"/>'
                    f'<relates verb="references" ref="{peer}"/><p>Maximum is ten.</p></Limit>'
                    '<Peer title="Peer"><p>A live peer.</p></Peer>')
        text = path.read_text().replace('</spec>', sections + '</spec>')
    else:
        path.parent.mkdir(parents=True)
        text = ('# Domain {#root}\n\n## Limit {#Limit kind=req key="Limit" label="domain:cash"}\n'
                f'@status:spec/done\n@relates:references {peer}\n\nMaximum is ten.\n\n## Peer {{#Peer}}\n\nA live peer.\n')
    path.write_bytes(text.encode())
