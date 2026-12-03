"""Seed a pinned two-operation proposal against the original domain document."""
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
assert not any(root.iterdir())

def vibe(*args):
    subprocess.run([os.environ['VIBE_EVAL_BIN'], '--offline', *args], cwd=root, check=True)

change = 'chg-0123456789abcdef0123456789abcdef'
specs = root / 'vibevm/vibespecs'
(root / 'vibe.toml').write_text('[project]\ngroup="org.demo"\nname="eval"\nversion="1.0.0"\n')
specs.mkdir(parents=True)
vibe('spec', 'new', 'D.xml', '--title', 'Domain')
doc = specs / 'D.xml'
sections = '''  <Limit title="Limit" kind="req" key="Limit">
    <p>Limit 30.</p>
    <Keep title="Keep" kind="scenario" key="Keep">
      <p>Preserve work.</p>
    </Keep>
  </Limit>
  <Retry title="Retry" kind="req" key="Retry">
    <p>One retry.</p>
  </Retry>
'''
doc.write_text(doc.read_text().replace('</spec>', sections + '</spec>'))
vibe('change', 'new', '--id', change, '--title', 'Adjust limits and retries')
for target, proposal in [('Limit', 'Limit 20.'), ('Retry', 'Three retries.')]:
    op = 'op-' + target.lower()
    payload = root / 'proposal.xml'
    payload.write_text(f'<spec xmlns="https://vibevm.org/spec/1"><title>Payload</title>'
                       f'<{target} title="{target}" kind="req" key="{target}"><p>{proposal}</p></{target}></spec>\n')
    vibe('change', 'op', 'replace', '--change', change, '--op-id', op, '--target',
         'spec://org.demo/eval/D#' + target, '--payload-file', 'proposal.xml', '--pin')
    payload.unlink()
