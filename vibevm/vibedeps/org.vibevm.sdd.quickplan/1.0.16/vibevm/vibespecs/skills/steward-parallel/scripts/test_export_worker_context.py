"""Exercise the installed coordinator interface with disposable private inputs."""

from contextlib import chdir, redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import export_worker_context as exporter
from test_parallel_frontier import plan


SCRIPT = Path(exporter.__file__).resolve()
PRIVATE = 'personal-not-for-the-packet'


class WorkerContextTests(unittest.TestCase):
    def test_only_bound_node_is_exported_privately(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp).resolve()
            output = folder / 'packet.json'
            args = ['--resolve', '--home', str(folder / PRIVATE), '--out', str(output)]
            with patch.object(exporter, 'posix_backend', return_value=False), \
                    patch.object(exporter, 'snapshot', side_effect=AssertionError('resolved on unsupported host')):
                self.assertEqual(self.invoke(args), (2, '', 'UNSUPPORTED_PLATFORM\n'))
                self.assertEqual(list(folder.iterdir()), [])
            if os.name != 'posix':
                return
            env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
            env.update(HOME=str(folder), XDG_CONFIG_HOME=str(folder), GIT_CONFIG_NOSYSTEM='1')
            with patch.dict(os.environ, env, clear=True):
                self.check_posix(folder)

    def invoke(self, args, callback=None):
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            status = exporter.main(args, before_recheck=callback)
        return status, out.getvalue(), err.getvalue()

    def check_posix(self, folder):
        repo = folder / 'checkout'
        nested = repo / 'nested'
        nested.mkdir(parents=True)
        home = folder / PRIVATE
        context = home / 'contexts' / 'primary'
        context.mkdir(parents=True)
        directory = folder / 'delivery'
        directory.mkdir(mode=0o700)
        output = directory / 'node.json'

        def git(*args):
            return subprocess.run(['git', '-C', str(repo), *args], check=True,
                                  text=True, capture_output=True).stdout.strip()

        git('init', '-q')
        def revision(label):
            git('-c', 'user.name=Tester', '-c', 'user.email=test@example.invalid',
                'commit', '--allow-empty', '-qm', label)
            return git('rev-parse', 'HEAD')

        base, candidate = revision('base'), revision('candidate')
        binding = context / 'binding.toml'
        binding_bytes = f'schema=2\ncontext_id="primary"\nrepository_id="{base}"\n'.encode()
        binding.write_bytes(binding_bytes)
        source = context / 'plan.toml'
        data = plan()
        selected = data['node'][1]
        selected.update(title='Review résumé', acceptance=['inspect docs/guide.md'],
                        read_paths=['docs'], write_paths=['src'], notes=PRIVATE)
        data['node'][2].update(title=PRIVATE, read_paths=['sibling/input'], write_paths=['sibling/output'])
        (context / 'settings.toml').write_text(f'note="{PRIVATE}"', encoding='utf-8')
        tasks = context / 'tasks.json'
        def group(reads):
            return json.dumps({'tasks': [{'id': 'A', 'read_paths': reads, 'write_paths': ['./src']}]})
        tasks.write_text(group(['docs']), encoding='utf-8')
        bindings = context / 'bindings.json'

        def arguments():
            lines = [f'{k}={json.dumps(v, ensure_ascii=False)}' for k, v in data.items() if k != 'node']
            for row in data['node']:
                lines.append('[[node]]')
                lines.extend(f'{k}={json.dumps(v, ensure_ascii=False)}' for k, v in row.items())
            raw = '\n'.join(lines).encode()
            source.write_bytes(raw)
            digest = hashlib.sha256(raw).hexdigest()
            bindings.write_text(json.dumps({'schema': 1, 'plan_id': 'sample', 'plan_revision': 3,
                'plan_sha256': digest, 'tasks': [{'id': 'A', 'read_paths': ['./docs/guide.md'],
                                                  'write_paths': ['src\\entry']}] }), encoding='utf-8')
            return ['--resolve', '--home', str(home), '--plan-id', 'sample', '--plan-revision', '3',
                    '--plan-sha256', digest, '--node', 'A', '--base', base, '--candidate', candidate,
                    '--out', str(output)]

        args = arguments()
        inputs = ['--task-file', str(tasks), '--bindings', str(bindings)]
        def saved():
            return {p: p.read_bytes() for p in home.rglob('*') if p.is_file()}

        def refuse(argv, change=None, existing=()):
            self.assertEqual(self.invoke(argv, change), (2, '', 'EXPORT_REFUSED\n'))
            self.assertCountEqual(directory.iterdir(), existing)

        with chdir(nested):
            before = saved()
            run = subprocess.run([sys.executable, '-B', str(SCRIPT), *args, *inputs],
                                 text=True, capture_output=True)
            self.assertEqual((run.returncode, run.stdout, run.stderr), (0, '', ''))
            self.assertEqual(json.loads(output.read_text(encoding='utf-8')), {
                'node_id': 'A', 'title': 'Review résumé', 'acceptance': ['inspect docs/guide.md'],
                'read_paths': ['docs/guide.md'], 'write_paths': ['src/entry'],
                'pinned_revisions': {'base': base, 'candidate': candidate},
            })
            for obj, mode in [(directory, 0o700), (output, 0o600)]:
                self.assertEqual((obj.stat().st_uid, stat.S_IMODE(obj.stat().st_mode)), (os.geteuid(), mode))
            self.assertEqual(before, saved())
            packet = output.read_bytes()
            refuse(args, existing=[output])
            self.assertEqual(output.read_bytes(), packet)
            output.unlink()
            for label, field, value in [('plan', source, before[source] + b'\n# new bytes'),
                                        ('binding', binding, binding_bytes + b'project_name="changed"\n')]:
                with self.subTest(changed=label):
                    def replace():
                        fresh = context / 'replacement'
                        fresh.write_bytes(value)
                        fresh.replace(field)
                    refuse(args, replace)
                    self.assertEqual(field.read_bytes(), value)
                    field.write_bytes(before[field])
            for option, value in [('--node', 'unknown'), ('--node', 'ROOT'), ('--base', 'HEAD'),
                                  ('--candidate', '0' * len(base)), ('--plan-id', 'stale'),
                                  ('--plan-revision', '4'), ('--plan-sha256', 'a' * 64)]:
                with self.subTest(option=option, value=value):
                    changed = args.copy()
                    changed[args.index(option) + 1] = value
                    refuse(changed)
            binding.unlink()
            refuse(args)
            binding.write_bytes(binding_bytes)
            peer = context.with_name('peer')
            peer.mkdir()
            (peer / binding.name).write_bytes(binding_bytes.replace(b'primary', b'peer'))
            refuse(args)
            (peer / binding.name).unlink()
            peer.rmdir()
            tasks.write_text(group(['other']), encoding='utf-8')
            refuse(args + inputs)
            tasks.write_bytes(before[tasks])
            with patch.dict(selected):
                del selected['write_paths']
                refuse(arguments())
            for field, private in [('title', str(context)), ('acceptance', [f'inspect {home}/secret']),
                                   ('acceptance', ['see ~\\.vibe\\steward']),
                                   ('acceptance', ['inspect ${VIBE_SETTINGS}/steward']),
                                   ('acceptance', ['inspect ..\\steward\\contexts']),
                                   ('title', 'inspect ' + str(folder / 'personal')),
                                   ('read_paths', ['.vibe/steward/notes'])]:
                with self.subTest(field=field, private=private), patch.dict(selected, {field: private}):
                    refuse(arguments())
            args = arguments()
            directory.chmod(0o750)
            refuse(args)
            directory.chmod(0o700)
            with patch.object(exporter.os, 'geteuid', return_value=directory.stat().st_uid + 1):
                refuse(args)
            output.symlink_to(source)
            refuse(args, existing=[output])
            self.assertTrue(output.is_symlink())
            output.unlink()
            alias = folder / 'alias'
            alias.symlink_to(folder, target_is_directory=True)
            for parent in [alias / directory.name, nested, context]:
                parent.chmod(0o700)
                changed = args.copy()
                changed[args.index('--out') + 1] = str(parent / output.name)
                refuse(changed)
                self.assertFalse((parent / output.name).exists())
            self.assertEqual(before, saved())
