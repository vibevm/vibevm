#!/usr/bin/env python3
"""Offline demo verification. Run with Python 3.11+ (stdlib tomllib)."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest

DEMO = Path(__file__).resolve().parent
APP = DEMO / 'mini-steam-pkg'
PACKAGE = APP / 'package'
VERSIONS = ['1.0.0', '1.1.0']
ALIASES = ('snake', 'terminal-snake', '1001', 'appid-1001')
CAPS = ['search', 'resolve', 'versions', 'install', 'uninstall']
PROTOCOL = 'vibe-pkg-provider/1'


def run(path, *args, data=None, env=None):
    p = subprocess.run([sys.executable, '-I', str(path), *args], input=data, text=True,
                       encoding='utf-8', capture_output=True, timeout=10, env=env)
    if p.returncode:
        raise AssertionError(f'{path.name} {args} exited {p.returncode}: {p.stderr}')
    return p.stdout.strip()


class Demo(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Compare with the checked-in deliverables, not just two fresh builds.
        originals = {p.name: p.read_bytes() for p in PACKAGE.iterdir()}
        run(APP / 'build_package.py')
        rebuilt = {p.name: p.read_bytes() for p in PACKAGE.iterdir()}
        if rebuilt != originals or set(rebuilt) != {'vibe.toml', 'payload.tar.gz'}:
            raise AssertionError('Stale or non-reproducible package; inspect and rebuild')
        cls.manifest = tomllib.loads(rebuilt['vibe.toml'].decode())
        cls.digest = hashlib.sha256(rebuilt['payload.tar.gz']).hexdigest()
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.root = Path(tmp.name)
        cls.provider = cls.root / 'mini_steam_provider.py'
        expected = {f'catalog/snake-{v}/snake.py': DEMO / f'catalog/snake-{v}/snake.py' for v in VERSIONS}
        expected['mini_steam_provider.py'] = APP / 'src/mini_steam_provider.py'
        with tarfile.open(PACKAGE / 'payload.tar.gz', 'r:gz') as tar:
            if sorted(tar.getnames()) != sorted(expected):
                raise AssertionError('Unexpected payload inventory')
            for entry in tar:
                if not entry.isfile() or entry.mode != 0o755:
                    raise AssertionError(f'Unexpected entry: {entry.name}')
                data = tar.extractfile(entry).read()
                if data != expected[entry.name].read_text(encoding='utf-8').encode():
                    raise AssertionError(f'Stale payload: {entry.name}')
                path = cls.root / entry.name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)

    def setUp(self):
        self.env = os.environ.copy()
        for key in ('MINI_STEAM_CATALOG_PHASE', 'MINI_STEAM_RECEIPT_LOG'):
            self.env.pop(key, None)

    def request(self, op, **fields):
        text = run(self.provider, '--vibe-provider-rpc', env=self.env,
                   data=json.dumps(dict(protocol=PROTOCOL, op=op, **fields)))
        *events, result = [json.loads(line) for line in text.splitlines()]
        if op != 'install':
            self.assertEqual(events, [])
        self.assertEqual(result.pop('protocol'), PROTOCOL)
        return events, result

    def success(self, op, **fields):
        _, result = self.request(op, **fields)
        self.assertIs(result.pop('ok'), True, result)
        return result

    def not_found(self, op, **fields):
        events, result = self.request(op, **fields)
        self.assertEqual(events, [])
        self.assertIs(result['ok'], False)
        self.assertEqual(result['code'], 'not_found')
        self.assertTrue(result['message'])

    def check_game(self, path, version):
        suffix = ' [Golden Edition]' if version == '1.1.0' else ''
        self.assertEqual(run(path, '--version'), 'Terminal Snake ' + version + suffix)
        score = 8 if suffix else 1
        self.assertEqual(run(path, '--self-test'), f'SNAKE_SELF_TEST_OK version={version} score={score}')

    def test_games(self):
        for v in VERSIONS:
            self.check_game(DEMO / f'catalog/snake-{v}/snake.py', v)

    def test_manifest(self):
        manifest = self.manifest
        self.assertEqual(manifest['package'], dict(group='org.arcade', name='mini-steam', version='1.0.0',
                         epoch=1, kind='app', description='Mini-Steam external app ecosystem provider for VibeVM',
                         license='UPL-1.0'))
        self.assertEqual(manifest['application']['id'], 'mini-steam')
        self.assertEqual(manifest['package_provider'], [dict(id='steam', title='Mini-Steam Arcade Store',
                         namespace_group='io.arcade.steam', protocol=PROTOCOL, capabilities=CAPS,
                         transport=dict(kind='cli', launcher='mini-steam-provider'))])
        options = manifest['installer_options']
        self.assertCountEqual([(o['platform'], o['arch']) for o in options],
                              [(p, a) for p in ('linux', 'macos') for a in ('aarch64', 'x86_64')] + [('windows', 'x86_64')])
        for option in options:
            self.assertEqual(option['installation'], dict(type='tar_gz', source='payload.tar.gz', sha256=self.digest))
            launcher, = option['launchers']
            self.assertEqual(launcher['id'], 'mini-steam-provider')
            self.assertEqual(launcher['executable'], 'command:python' if option['platform'] == 'windows' else 'command:python3')
            self.assertEqual(launcher['args'], ['$app_root/mini_steam_provider.py'])
            self.assertEqual(option['public_commands'], [dict(name='mini-steam', launcher=launcher['id'])])

    def test_catalog(self):
        self.assertEqual(self.success('info'), dict(provider_id='steam', title='Mini-Steam Arcade Store', capabilities=CAPS))
        self.assertIn('Mini-Steam Arcade Store', run(self.provider, 'info', env=self.env))
        for phase, available in [('all', VERSIONS), ('v1_only', VERSIONS[:1])]:
            self.env['MINI_STEAM_CATALOG_PHASE'] = phase
            for args in [('catalog',), ('search', 'APPLE')]:
                self.assertIn('snake@' + available[-1], run(self.provider, *args, env=self.env))
            for query in ['', 'SNAkE', 'Terminal S', 'Orchard', 'ARCADE', 'ID-1001']:
                hit, = self.success('search', query=query, limit=1)['hits']
                self.assertEqual((hit['name'], hit['external_id'], hit['version']), ('snake', '1001', available[-1]))
            self.assertEqual(self.success('search', query='', limit=0)['hits'], [])
            self.assertEqual(self.success('search', query='absent', limit=10)['hits'], [])
            for alias in ALIASES:
                self.assertEqual(self.success('versions', query=alias), dict(name='snake', versions=available))
                self.assertEqual(self.success('resolve', query=alias)['version'], available[-1])

    def test_resolution(self):
        for platform in ['linux', 'macos', 'windows']:
            for req in [None, '', '*', '^1.0', '>=1.0, <2', '=1.1.0', '1.0.0', '=1.0.0', '~1.0', '1.0.*']:
                item = self.success('resolve', query='appid-1001', version_req=req, platform=platform, arch='x86_64')
                self.assertEqual(item['version'], '1.0.0' if req in ['1.0.0', '=1.0.0', '~1.0', '1.0.*'] else '1.1.0')
                self.assertEqual((item['external_id'], item['name'], item['license']), ('1001', 'snake', 'UPL-1.0'))
                self.assertTrue(item['title'] and item['description'])
                exe = 'command:python' if platform == 'windows' else 'command:python3'
                self.assertEqual(item['commands'], [dict(name='snake', executable=exe, args=['$app_root/snake.py'], gui=False)])

    def test_lifecycle(self):
        with tempfile.TemporaryDirectory() as work:
            log = Path(work) / 'receipt.log'
            self.env['MINI_STEAM_RECEIPT_LOG'] = str(log)
            for v, phase in zip(VERSIONS, ['v1_only', 'all']):
                self.env['MINI_STEAM_CATALOG_PHASE'] = phase
                stage = Path(work) / v
                stage.mkdir()
                identity = dict(name='snake', external_id='1001', version=v)
                events, result = self.request('install', **identity, stage_dir=str(stage), offline=False)
                self.assertEqual(result, dict(ok=True, installed_files=['snake.py']))
                game = stage / 'snake.py'
                size = game.stat().st_size
                self.assertEqual([(e['event'], e['bytes'], e['total']) for e in events],
                                 [('progress', 0, size), ('progress', size, size)])
                if os.name == 'posix':
                    self.assertEqual(game.stat().st_mode & 0o777, 0o755)
                self.check_game(game, v)
                self.assertEqual(self.success('uninstall', **identity, app_root=str(stage)), {})
            self.assertEqual(log.read_text().splitlines(), ['uninstall:snake@' + v for v in VERSIONS])

    def test_not_found(self):
        for op in ('versions', 'resolve'):
            self.not_found(op, query='not a game')
        self.not_found('resolve', query='snake', version_req='^2.0')
        self.env['MINI_STEAM_CATALOG_PHASE'] = 'v1_only'
        self.not_found('resolve', query='snake', version_req='=1.1.0')
        with tempfile.TemporaryDirectory() as stage:
            identity = dict(name='snake', external_id='1001', version='1.0.0')
            for change in [dict(name='other'), dict(external_id='404'), dict(version='2.0.0'), dict(version='1.1.0')]:
                self.not_found('install', **(identity | change), stage_dir=stage)
            self.assertEqual(list(Path(stage).iterdir()), [])


if __name__ == '__main__':
    unittest.main(verbosity=2)
