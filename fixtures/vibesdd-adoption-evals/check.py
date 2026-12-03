"""Read evidence only. Oracle commands name their stdout/stderr by artifact role."""
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

SUITE = Path(__file__).absolute().parent
# Optional compiled-in semantic checks, keyed by (track, case_id). Never import case code.
CASE_GRADERS = {}


def need(ok, message):
    if not ok:
        raise ValueError(message)


def fields(obj, names):
    need(type(obj) is dict and obj.keys() == set(names.split()), f"expected fields: {names}")


def name(s):
    need(isinstance(s, str) and re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", s)
         and not s.endswith(".") and not re.fullmatch(r"CON|PRN|AUX|NUL|(?:COM|LPT)[1-9]",
                                                       s.partition('.')[0], re.I), f"unsafe name: {s!r}")
    return s


def unlinked(p):
    need(".." not in p.parts and not any(a.is_symlink() or getattr(a, 'is_junction', lambda: False)()
                                          for a in (p, *p.parents)), f"unsafe path: {p}")
    return p


def read(p):
    need(unlinked(p).is_file() and p.stat().st_nlink == 1, f"missing or linked file: {p}")
    return p.read_bytes()


def child(root, rel):
    return root.joinpath(*(name(part) for part in rel.split("/")))


def unique(items):
    result = dict(items)
    need(len(result) == len(items), "duplicate JSON member")
    return result


def parse(data):
    return json.loads(data, object_pairs_hook=unique, parse_constant=lambda c: need(False, c))


def manifest():
    doc = tomllib.loads(read(SUITE / "manifest.toml").decode())
    fields(doc, "schema cases" if "cases" in doc else "schema")
    rows = doc.get("cases", [])
    need(type(doc['schema']) is int and doc['schema'] == 1 and type(rows) is list, "invalid manifest")
    cases, dirs = {}, set()
    for row in rows:
        fields(row, "id track dir")
        i, d, t = name(row['id']), name(row['dir']), row['track']
        need(i not in cases and d not in dirs and t in ('deslop', 'mig'), "invalid registration")
        cases[i] = (t, SUITE / d)
        dirs.add(d)
    need(dirs == {p.name for p in SUITE.iterdir() if unlinked(p).is_dir()}, "case directories differ")
    for d in dirs:
        for p in (SUITE / d).rglob('*'):
            need(unlinked(p).is_dir() or p.is_file() and p.stat().st_nlink == 1, f"unsafe fixture: {p}")
    return cases


def score(data, rule, directory):
    if isinstance(rule, str):  # Exact text, including an explicit empty diff/stream.
        return data == rule.encode()
    if 'file' in rule:
        fields(rule, 'file')
        return data == read(child(directory, rule['file']))
    fields(rule, 'json_fields')
    obj = parse(data)
    need(rule['json_fields'], 'empty wire assertions')
    for path, expected in rule['json_fields'].items():
        value = obj
        for key in path.split('/'):
            value = value[int(key)] if isinstance(value, list) else value[key]
        if json.dumps(value, sort_keys=True) != json.dumps(expected, sort_keys=True):
            return False
    return True


def grade(case_id, root, cases):
    track, directory = cases[case_id]
    oracle = parse(read(directory / 'oracle.json'))['arms']
    run = parse(read(root / 'run.json'))
    fields(run, 'schema case_id track arms')
    need(type(run['schema']) is int and run['schema'] == 1 and run['case_id'] == case_id
         and run['track'] == track and type(run['arms']) is list and run['arms'], 'wrong run identity')
    used, seen, observations = {root / 'run.json'}, set(), {}
    for arm in run['arms']:
        fields(arm, 'id commands artifacts')
        aid = name(arm['id'])
        need(aid in oracle and aid not in observations, 'unexpected or duplicate arm')
        expected = oracle[aid]
        roles, paths = {}, {}
        for a in arm['artifacts']:
            fields(a, 'role path sha256')
            role, rel = name(a['role']), a['path']
            p = child(root, rel)
            need(p not in used and role not in roles, 'reused artifact path or role')
            data = read(p)
            need(hashlib.sha256(data).hexdigest() == a['sha256'], f'digest differs: {rel}')
            roles[role], paths[rel] = data, role
            used.add(p)
        need(roles.keys() == expected['roles'].keys(), f'artifact roles differ: {aid}')
        for role, data in roles.items():
            need(score(data, expected['roles'][role], directory), f'oracle mismatch: {aid}/{role}')
        commands = []
        for c in arm['commands']:
            fields(c, 'argv exit stdout stderr')
            need(type(c['exit']) is int and type(c['argv']) is list and c['argv']
                 and all(type(s) is str for s in c['argv']), 'invalid command')
            observed = dict(c)
            for stream in ('stdout', 'stderr'):
                rel = c[stream]
                need(rel in paths and rel not in seen, 'invalid command stream')
                seen.add(rel)
                observed[stream] = paths[rel]
            commands.append(observed)
        need(commands and commands == expected['commands'], f'commands differ: {aid}')
        observations[aid] = roles
    need(observations.keys() == oracle.keys(), 'missing arm')
    if verifier := CASE_GRADERS.get((track, case_id)):
        need(verifier(directory, observations) is True, f'case assertions failed: {case_id}')


if __name__ == '__main__':
    try:
        cases = manifest()
        if sys.argv[1:] == ['--verify-manifest']:
            print('manifest verified')
        elif len(sys.argv) == 3:
            grade(sys.argv[1], Path(sys.argv[2]).absolute(), cases)
        else:
            sys.exit('usage: check.py --verify-manifest | CASE_ID RUN_DIR')
    except (OSError, ValueError, TypeError, KeyError, IndexError, AttributeError) as error:
        sys.exit(f'DESLOP-EVAL-CORPUS: {error}')
