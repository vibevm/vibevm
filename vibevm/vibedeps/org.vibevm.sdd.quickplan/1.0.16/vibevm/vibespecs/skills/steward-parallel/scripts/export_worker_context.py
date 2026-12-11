"""Coordinator-only disclosure of one leaf from the bound checkout."""

import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import stat
import subprocess
import sys
import tomllib

from frontier_context import resolved_inputs
from parallel_frontier import bind_scopes, display_path, joined_scope, validate_plan


class Refusal(ValueError):
    pass


def need(condition):
    if not condition:
        raise Refusal


class Parser(argparse.ArgumentParser):
    def error(self, message):
        # argparse's default diagnostic includes caller-supplied values.
        raise Refusal


def posix_backend():
    return os.name == 'posix'


def snapshot(home):
    plan, repo = resolved_inputs(home)
    need(Path.cwd().is_relative_to(repo))
    with plan.with_name('binding.toml').open('rb') as binding:
        st = os.fstat(binding.fileno())
        identity = (st.st_dev, st.st_ino, binding.read())
    raw = plan.read_bytes()
    return (repo, plan.absolute(), identity, hashlib.sha256(raw).hexdigest()), raw


def commit(repo, oid):
    need(re.fullmatch(r'(?:[a-f0-9]{40}|[a-f0-9]{64})', oid))
    result = subprocess.run(
        ['git', '--no-replace-objects', '-C', str(repo), 'rev-parse', '--verify', oid + '^{commit}'],
        env={**os.environ, 'GIT_NO_LAZY_FETCH': '1'}, capture_output=True, check=False,
    )
    need(result.returncode == 0 and result.stdout.strip() == oid.encode('ascii'))
    return oid


def read_tasks(paths, nodes):
    tasks = {}
    for path in paths:
        rows = json.loads(path.read_bytes())['tasks']
        need(isinstance(rows, list))
        for row in rows:
            key = row['id']
            need(key in nodes and key not in tasks)
            tasks[key] = row
    return tasks


# Reject path-like private text rather than rewriting the owner's acceptance.
# Fold both path separators, including on POSIX. Shell variables are opaque:
# their expansion cannot be established to be a public repository path.
PRIVATE_TEXT = re.compile(
    r'[$~`]|%[\w()]+%|(?:^|[^\w./-])/|//|[a-z]:/|(?:^|[^\w-])(?:\.vibe|steward|contexts)/',
    re.IGNORECASE,
)


def public_value(text, home):
    need(isinstance(text, str) and text.isprintable())
    portable = text.replace('\\', '/')
    need(not PRIVATE_TEXT.search(portable))
    # An explicit home may use an arbitrary name rather than 'steward'.
    need(str(home) not in portable and not re.search(
        r'(?<![\w.-])' + re.escape(home.name) + r'(?=/|$)', portable))
    return text


def project(args, state, raw):
    repo, plan_path, _, digest = state
    need(args.plan_sha256 == digest)
    plan = tomllib.loads(raw.decode('utf-8'))
    nodes, children, _ = validate_plan(plan)
    need((args.plan_id, args.plan_revision) == (plan['plan_id'], plan['revision']))
    need(args.node in nodes and not children[args.node])
    tasks = read_tasks(args.task_file, nodes)
    scopes = {key: joined_scope(node, tasks, repo) for key, node in nodes.items()}
    if args.bindings:
        bindings = json.loads(args.bindings.read_bytes())
        need(isinstance(bindings, dict))
        bind_scopes(bindings, scopes, plan, repo, digest)
    scope = scopes[args.node]
    need(scope['origin'] in {'declared', 'bound'})
    node = nodes[args.node]
    home = plan_path.parents[2].resolve(strict=True)

    def public(value):
        return public_value(value, home)

    def paths(keys):
        for parts in keys:
            need(not repo.joinpath(*parts).is_relative_to(home))
        return [public(display_path(parts)) for parts in keys]

    return {
        'node_id': public(args.node), 'title': public(node['title']),
        'read_paths': paths(scope['reads']), 'write_paths': paths(scope['writes']),
        'acceptance': [public(value) for value in node['acceptance']],
        'pinned_revisions': {'base': commit(repo, args.base), 'candidate': commit(repo, args.candidate)},
    }


@contextmanager
def private_directory(path):
    # Walk from the root using directory descriptors. No ancestor (or the
    # immediate parent) can redirect an open through a symbolic link.
    flags = os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY
    fd = os.open(path.anchor, flags)
    try:
        for name in path.parts[1:]:
            child = os.open(name, flags, dir_fd=fd)
            os.close(fd)
            fd = child
        st = os.fstat(fd)
        need(st.st_uid == os.geteuid() and stat.S_IMODE(st.st_mode) == 0o700)
        yield fd
    finally:
        os.close(fd)


def publish(out, state, packet, revalidate):
    out = out.absolute()
    repo, plan, _, _ = state
    need(out.name and '..' not in out.parts)
    parent = out.parent.resolve(strict=True)
    need(not any(parent.is_relative_to(tree) for tree in (repo, plan.parents[2].resolve(strict=True))))
    payload = (json.dumps(packet, ensure_ascii=False, indent=2) + '\n').encode('utf-8')
    with private_directory(out.parent) as directory:
        # The hard link publishes a fully written file, and cannot replace an
        # existing name. Creation, linking and cleanup use the same parent fd.
        name = '.packet-' + secrets.token_hex(16)
        need(name != out.name)
        fd = os.open(name, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=directory)
        try:
            with os.fdopen(fd, 'wb') as stream:
                os.fchmod(fd, 0o600)
                st = os.fstat(fd)
                need(st.st_uid == os.geteuid() and stat.S_IMODE(st.st_mode) == 0o600)
                stream.write(payload)
            revalidate()
            with private_directory(out.parent) as current:
                need(os.path.samestat(os.fstat(current), os.fstat(directory)))
                os.link(name, out.name, src_dir_fd=directory, dst_dir_fd=directory, follow_symlinks=False)
        finally:
            os.unlink(name, dir_fd=directory)


def main(argv=None, *, before_recheck=None):
    if not posix_backend():
        print('UNSUPPORTED_PLATFORM', file=sys.stderr)
        return 2
    parser = Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--resolve', action='store_true', required=True)
    parser.add_argument('--home', type=Path)
    parser.add_argument('--plan-id', required=True)
    parser.add_argument('--plan-revision', required=True, type=int)
    parser.add_argument('--plan-sha256', required=True)
    parser.add_argument('--node', required=True)
    parser.add_argument('--base', required=True)
    parser.add_argument('--candidate', required=True)
    parser.add_argument('--out', required=True, type=Path)
    parser.add_argument('--task-file', action='append', type=Path, default=[])
    parser.add_argument('--bindings', type=Path)
    try:
        args = parser.parse_args(argv)
        state, raw = snapshot(args.home)
        packet = project(args, state, raw)

        def revalidate():
            if before_recheck is not None:
                before_recheck()
            need(snapshot(args.home)[0] == state)

        publish(args.out, state, packet, revalidate)
    except (ValueError, OSError, RuntimeError, TypeError, KeyError, AttributeError, IndexError):
        # Even upstream validation errors can contain private plan values.
        print('EXPORT_REFUSED', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
