#!/usr/bin/env python3
"""Rebuild the Mini-Steam package from exactly three reviewed Python scripts."""
import gzip
import hashlib
import io
from pathlib import Path
import tarfile

ROOT = Path(__file__).resolve().parent
PACKAGE = ROOT / 'package'
FILES = {'mini_steam_provider.py': ROOT / 'src/mini_steam_provider.py'}
for version in ('1.0.0', '1.1.0'):
    name = f'catalog/snake-{version}/snake.py'
    FILES[name] = ROOT.parent / name


def archive():
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode='wb', filename='', mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode='w|', format=tarfile.USTAR_FORMAT) as tar:
            for name, path in sorted(FILES.items()):
                # Git checkouts on Windows may use CRLF. Ship identical LF scripts.
                data = path.read_text(encoding='utf-8').encode('utf-8')
                entry = tarfile.TarInfo(name)
                entry.size, entry.mode = len(data), 0o755
                tar.addfile(entry, io.BytesIO(data))
    return out.getvalue()


def manifest(digest):
    text = '''[package]
group = "org.arcade"
name = "mini-steam"
version = "1.0.0"
epoch = 1
kind = "app"
description = "Mini-Steam external app ecosystem provider for VibeVM"
license = "UPL-1.0"

[application]
id = "mini-steam"

[[package_provider]]
id = "steam"
title = "Mini-Steam Arcade Store"
namespace_group = "io.arcade.steam"
protocol = "vibe-pkg-provider/1"
capabilities = ["search", "resolve", "versions", "install", "uninstall"]

[package_provider.transport]
kind = "cli"
launcher = "mini-steam-provider"
'''
    for platform, label in [('linux', 'Linux'), ('macos', 'macOS'), ('windows', 'Windows')]:
        for arch in (['x86_64'] if platform == 'windows' else ['x86_64', 'aarch64']):
            python = 'python' if platform == 'windows' else 'python3'
            text += f'''
[[installer_options]]
id = "{platform}-{arch.replace('_', '-')}"
name = "{label} {arch}"
platform = "{platform}"
platform_name = "{label}"
arch = "{arch}"
public_commands = [{{ name = "mini-steam", launcher = "mini-steam-provider" }}]

[installer_options.installation]
type = "tar_gz"
source = "payload.tar.gz"
sha256 = "{digest}"

[[installer_options.launchers]]
id = "mini-steam-provider"
name = "Mini-Steam"
kind = "command"
executable = "command:{python}"
args = ["$app_root/mini_steam_provider.py"]
default = true
'''
    return text


def main():
    PACKAGE.mkdir(exist_ok=True)
    expected = {'vibe.toml', 'payload.tar.gz'}
    if PACKAGE.is_symlink() or any(p.name not in expected or not p.is_file() or p.is_symlink()
                                   for p in PACKAGE.iterdir()):
        raise SystemExit('Unexpected content in package/; inspect before rebuilding.')
    payload = archive()
    digest = hashlib.sha256(payload).hexdigest()
    (PACKAGE / 'payload.tar.gz').write_bytes(payload)
    (PACKAGE / 'vibe.toml').write_bytes(manifest(digest).encode('utf-8'))
    print(f'Mini-Steam 1.0.0 payload.tar.gz sha256={digest}')


if __name__ == '__main__':
    main()
