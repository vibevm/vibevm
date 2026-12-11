"""Read Track F evidence; never stage an import or edit an OpenSpec file."""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path


class Review(ValueError):
    pass


def need(ok, message):
    if not ok:
        raise Review(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':'))


def safe(root, rel):
    path = root / rel
    need(not Path(rel).is_absolute() and '..' not in Path(rel).parts and path.resolve() == path,
         f'unsafe path: {rel}')
    return path


def run(root, *args):
    out = subprocess.run(args, cwd=root, capture_output=True, check=False,
                         env={**{k: v for k, v in os.environ.items() if not k.startswith('GIT_')},
                              'GIT_NO_LAZY_FETCH': '1', 'GIT_NO_REPLACE_OBJECTS': '1',
                              'GIT_OPTIONAL_LOCKS': '0', 'GIT_ALLOW_PROTOCOL': ''})
    need(out.returncode == 0, f'{args[1:3]}: {(out.stderr or out.stdout).decode(errors="replace").strip()}')
    return out.stdout


def git(root, *args):
    return run(root, 'git', '--git-dir=.git', *args)


def committed(root, rev, rel):
    data = safe(root, rel).read_bytes()
    need(git(root, 'cat-file', 'blob', f'{rev}:{rel}') == data, f'dirty or uncommitted {rel}')
    return data


def domain(report):
    rows = [r['import_preview'] for r in report['domains'] if r.get('import_preview', {}).get('domain') == 'openspec']
    need(len(rows) == 1, 'no unique openspec domain')
    return rows[0]


def baseline(view):
    rows = [r for r in view['candidates'] if r['origin_space'] == 'baseline'
            and re.fullmatch(r'openspec/specs/[^/]+/spec\.md', r['source_path'])]
    need(len({r['locator'] for r in rows}) == len(rows), 'ambiguous source range')
    return {r['locator']: r for r in rows}


def inventory(source, view):
    by_dir = {c['directory']: c for c in view['changes']}
    active, archived = [], []
    changes = safe(source, 'openspec/changes')
    if changes.exists():
        for path in sorted(changes.iterdir()):
            if path.name == 'archive' or not path.is_dir():
                continue
            directory = path.relative_to(source).as_posix()
            c = by_dir.get(directory, {})
            files = {f.relative_to(path).as_posix(): sha(safe(source, f.relative_to(source)).read_bytes())
                     for f in sorted(path.rglob('*')) if f.is_file()}
            active.append(dict(id='openspec:' + path.name, writer='openspec', files=files,
                               capabilities=sorted({p.split('/')[1] for p in files if p.startswith('specs/') and len(p.split('/')) > 2}),
                               deltas=c.get('operations', []), tasks=c.get('work_items', [])))
        archive = safe(source, 'openspec/changes/archive')
        if archive.exists():
            archived = [p.name for p in sorted(archive.iterdir()) if p.is_dir()]
    return active, archived


RECORD = 'vibevm/graduations/openspec.toml'
MAPPING = 'openspec/observations/import.json'
ENROLLED_VIBESDD = ('org.vibevm.sdd/vibesdd', 'org.vibevm.world/vibesdd')
KEY = ('foreign_source', 'foreign_revision', 'content_sha256', 'foreign_unit', 'native_target')


def unique(rows, why):
    need(len(rows) == 1, why)
    return rows[0]


class Graduation:
    def __init__(self, args):
        self.a = args
        self.src = Path(args.source).resolve(strict=True)
        self.dst = Path(args.destination).resolve()
        need(self.dst == self.src or not (self.dst.is_relative_to(self.src) or self.src.is_relative_to(self.dst)),
             'use one mixed root or disjoint roots')
        self.file = safe(self.dst, RECORD)
        self.original = self.file.read_bytes() if self.file.exists() else b'schema = 1\n'
        self.book = tomllib.loads(self.original.decode())
        need(self.book['schema'] == 1, 'unsupported graduation ledger')
        self.accepted = self.book.get('accepted', [])
        self.authority = self.book.get('capability', [])
        self.src_report = self.cli(self.src, 'workflow', 'diagnose')
        self.view = domain(self.src_report)
        self.foreign = baseline(self.view)
        self.rev = git(self.src, 'log', '-1', '--format=%H', '--', 'openspec').decode().strip() if self.view['subject_revision'] else None
        self.open, self.archive = inventory(self.src, self.view)
        self.blockers = []
        self.mapped = {}
        self.writer = {p['name']: p for p in self.authority if p['foreign_source'] == str(self.src)}
        need(len(self.writer) == sum(p['foreign_source'] == str(self.src) for p in self.authority), 'ambiguous writer map')
        try:
            self.prerequisites()
        except (ValueError, KeyError, OSError) as exc:
            self.blockers.append(str(exc))

    def cli(self, root, *args):
        return json.loads(run(root, self.a.vibe_bin, '--offline', '--json', *args))

    def prerequisites(self):
        need(self.rev, 'original openspec tree has no committed revision')
        report = self.src_report if self.src == self.dst else self.cli(self.dst, 'workflow', 'diagnose')
        self.native = domain(report)
        root = unique([r for r in report['domains'] if r['domain'] == '.'], 'missing native domain')
        need(root['project_process'] == 'vibesdd' and root['installed'], 'native process not explicitly enrolled and installed')
        self.base = self.native['subject_revision']
        manifest = tomllib.loads(committed(self.dst, self.base, 'vibe.toml').decode())
        deps = manifest['requires']['packages']
        need(any(k.split(':')[-1] in ENROLLED_VIBESDD for k in deps),
             'missing qualified org.vibevm.sdd/vibesdd@=1.0.16 dependency')
        self.project = manifest['project']['group'] + '/' + manifest['project']['name']
        self.pins = {'manifest': sha(safe(self.dst, 'vibe.toml').read_bytes()),
                     'lock': sha(committed(self.dst, self.base, 'vibe.lock')),
                     'mapping': sha(committed(self.dst, self.base, MAPPING))}
        self.mapped = baseline(self.native)
        self.units_by_target = {}

    def unit_matches(self, target):
        if target not in self.units_by_target:
            report = self.cli(self.dst, 'units', '--space', 'baseline', '--address-prefix', target)
            need(not report['truncated'], 'ambiguous truncated target inventory')
            self.units_by_target[target] = [u['digest'] for u in report['units'] if u['address'] == target]
        return self.units_by_target[target]

    def pin(self, row):
        match = self.mapped.get(row['locator'], {})
        target = match.get('target')
        return dict(zip(KEY, (str(self.src), self.rev, row['source_sha256'], row['locator'], target)))

    def current(self, target):
        hits = self.unit_matches(target)
        need(len(hits) <= 1, 'ambiguous native target')
        return hits[0] if hits else None

    def preview(self):
        caps = {}
        for loc, row in self.foreign.items():
            name = row['source_path'].split('/')[2]
            item = self.pin(row)
            target = item['native_target']
            item.update(title=row['title'], member=row['source_id'], source_path=row['source_path'],
                        expected_outcome=self.mapped.get(loc, {}).get('expected_output'),
                        prior_review=[a['native_change_id'] for a in self.accepted if a['foreign_source'] == str(self.src) and a['foreign_unit'] == loc],
                        destination_postimage=self.current(target) if target and not self.blockers else None)
            caps.setdefault(name, []).append(item)
        return dict(capabilities={name: dict(members=members, writer_before='vibesdd' if name in self.writer else 'openspec',
                        proposed_writer='vibesdd only on explicit cutover', conflicts=[c for c in self.open if not c['capabilities'] or name in c['capabilities']])
                    for name, members in caps.items()}, open_changes=self.open, archive_provenance_only=self.archive,
                    diagnostics=self.view['diagnostics'], missing=self.blockers, destination=str(self.dst), destination_pins=getattr(self, 'pins', {}))

    def review(self, plan):
        need(not self.blockers, '; '.join(self.blockers))
        cap = plan['capability']
        live = self.preview()['capabilities'][cap]
        need(plan['destination'] == str(self.dst) and plan['destination_pins'] == self.pins, 'destination binding drift')
        need(plan['conflicts'] == live['conflicts'], 'open-change inventory drift')
        need(not any(d.get('severity') == 'error' for d in self.view['diagnostics']), 'unresolved source diagnostics')
        expected = {r['foreign_unit']: r for r in live['members']}
        reviewed = {r['foreign_unit']: r for r in plan['members']}
        need(reviewed.keys() == expected.keys() and len(reviewed) == len(plan['members']), 'incomplete or duplicate reviewed set')
        if cap in self.writer:
            need(self.writer[cap]['review_sha256'] == sha(encode(plan).encode()), 'capability already transferred under a different review')
        for loc, item in reviewed.items():
            now = expected[loc]
            need(all(item[k] == now[k] for k in KEY), f'original or mapping drift: {loc}')
            row = self.foreign[loc]
            committed(self.src, self.rev, row['source_path'])
            if item['decision'] == 'import':
                m = self.mapped[loc]
                need(m['mapping'] == 'proposed' and m['source_sha256'] == row['source_sha256'] and
                     m['source_id'] == row['source_id'], f'missing or divergent native snapshot: {loc}')
                committed(self.dst, self.base, m['source_path'])
                target = item['native_target']
                doc, anchor = target.split('#')
                prefix = f'spec://{self.project}/'
                need(doc.startswith(prefix) and anchor, 'target outside destination')
                rel = doc[len(prefix):] + '.xml'
                need(Path(rel).name != 'principles.xml', 'principles are not a graduation target')
                self.cli(self.dst, 'spec', 'fmt', '--check', rel)
            else:
                need(item['decision'] in ('exclude-final', 'blocked', 'rework') and item['owner'].strip() and item['rationale'].strip(),
                     f'missing owner disposition: {loc}')
        # The owner selects the member in the context of this complete capability review.
        # Handoffs are acknowledged separately, at cutover. A native-only commit or
        # recording a sibling must not change the original selection's rationale.
        self.review_digest = sha(encode({k: plan[k] for k in ('capability', 'destination', 'destination_pins', 'members', 'conflicts')}).encode())
        return reviewed

    def state(self, row):
        """Find allocated imports even if close succeeded before ledger publication."""
        hits = []
        sessions = safe(self.dst, '.vibe/workflows')
        for d in sorted(sessions.glob('wf-*')):
            status = self.cli(self.dst, 'workflow', 'status', '--session', d.name)
            if status.get('track') != 'import':
                continue
            gen = safe(self.dst, f'.vibe/workflows/{d.name}/generations/{int(status["generation"])}')
            cursor = json.loads(safe(gen, 'evidence/frontier.json').read_bytes())
            evidence = cursor['evidence']
            selected = evidence['row']
            if row['foreign_unit'] == selected['locator'] or row['native_target'] == selected['target']:
                hits.append((status, gen, cursor, evidence))
        changes = safe(self.dst, 'vibevm/vibespecs/changes')
        expected = {'import-' + s['session_id'] for s, *_ in hits}
        for path in changes.glob('import-wf-*/change.toml'):
            if path.parent.name not in expected:
                manifest = tomllib.loads(safe(self.dst, path.relative_to(self.dst)).read_text())
                title = manifest['change']['title']
                need(not title.startswith('Import ' + row['native_target'] + ' from ') and
                     ' from ' + row['foreign_unit'] + ';' not in title, 'orphan native change: ' + path.parent.name)
        return hits

    def verified(self, row, state):
        s, gen, cursor, evidence = state
        change = 'import-' + s['session_id']
        need(s['outcome'] == 'completed' and s['step_id'] == 'complete' and s['predecessor_step_id'] == 'close-import'
             and s['control_level'] == 'strict', f'recover {change}: strict import not Completed')
        digest = cursor['approval']
        need(re.fullmatch('[0-9a-f]{64}', digest), 'missing approved digest')
        folder = safe(gen, 'effects/' + digest)
        raw = safe(folder, 'effect_manifest.json').read_bytes()
        effect = json.loads(raw)
        receipt = json.loads(safe(folder, 'receipt.json').read_bytes())
        r = evidence['row']
        need(sha(raw) == digest == receipt['effect_manifest_sha256'] and receipt['approval_mode'] == 'strict' and
             receipt['provenance'] == 'human-confirmed' and receipt['proof'] and effect['session_id'] == s['session_id'] and
             effect['step_id'] == 'review-import' and effect['base_revision'] == evidence['base'] == s['base_revision'] and
             effect['selection'] == evidence['request_hash'] and effect['project'] == self.project and
             effect['candidate_sha256'] == [row['content_sha256']] and r['origin_space'] == 'baseline' and
             r['locator'] == row['foreign_unit'] and r['target'] == row['native_target'], 'native evidence differs from selection')
        # The signed rationale binds the ORIGINAL checkout, not just its copied bytes.
        need(evidence['title'].endswith(': ' + self.rationale(row)) and effect['gate_reason'] == evidence['title'], 'original source binding differs')
        for artifact in effect['tests']:
            need(sha(safe(self.dst, artifact['path']).read_bytes()) == artifact['sha256'], 'approved operation changed')
        closure = safe(self.dst, f'vibevm/vibespecs/changes/{change}/closure.toml').read_bytes()
        document = tomllib.loads(closure.decode())
        op = unique(document['operation'], 'expected one closed operation')
        need(document['change'] == change and op['id'] == 'op-import' and op['target'] == row['native_target'] and
             op['result'] == self.current(op['target']), 'closed target/result no longer matches approved member')
        return {**{k: row[k] for k in KEY}, 'native_change_id': change, 'closure_sha256': sha(closure),
                'operation': op['id'], 'result': op['result'], 'effect_sha256': digest}

    def rationale(self, row):
        return 'Graduate reviewed member ' + encode([row[k] for k in KEY] + [self.review_digest])

    def lookup(self, row, recording=False):
        prior = [a for a in self.accepted if (a['foreign_source'] == row['foreign_source'] and a['foreign_unit'] == row['foreign_unit']) or a['native_target'] == row['native_target']]
        need(len(prior) <= 1 and all(all(a[k] == row[k] for k in KEY) for a in prior), 'ambiguous acceptance or source divergence')
        hits = self.state(row)
        if prior or hits:
            state = unique(hits, 'missing or ambiguous native import; recover before selecting')
            result = self.verified(row, state)
            if prior:
                need(prior == [result], 'recorded closure or effect drift')
                return 'accepted', result
            need(recording, 'completed but unrecorded; reverify with record, not another start')
            _, gen, cursor, _ = state
            effect = json.loads(safe(gen, 'effects/' + cursor['approval'] + '/effect_manifest.json').read_bytes())
            fold = unique(effect['fold'], 'expected one approved document')
            need(sha(safe(self.dst, fold['path']).read_bytes()) == fold['after'], 'approved postimage differs; recover the closed import')
            return 'record', result
        need(not recording, 'no completed import')
        need(self.current(row['native_target']) == row['destination_postimage'], 'native member changed since review')
        document = row['native_target'].split('#')[0].removeprefix(f'spec://{self.project}/')
        committed(self.dst, self.base, f'vibevm/vibespecs/{document}.xml')
        return 'eligible', dict(rationale=self.rationale(row), creation_key='graduate-' + sha(self.rationale(row).encode()))

    def publish(self, table, row):
        # Append to the observed bytes so unrelated records, comments and order survive.
        def toml(v):
            if isinstance(v, dict):
                return '{' + ', '.join(k + ' = ' + toml(s) for k, s in v.items()) + '}'
            if isinstance(v, list):
                return '[' + ', '.join(map(toml, v)) + ']'
            need(isinstance(v, str), 'unexpected ledger value')
            return json.dumps(v, ensure_ascii=False)
        suffix = '\n[[' + table + ']]\n' + ''.join(k + ' = ' + toml(v) + '\n' for k, v in row.items())
        data = self.original + suffix.encode()
        tomllib.loads(data.decode())
        self.file.parent.mkdir(exist_ok=True)
        lock = self.file.with_suffix('.lock')
        with lock.open('xb'):
            try:
                current = self.file.read_bytes() if self.file.exists() else b'schema = 1\n'
                need(current == self.original, 'concurrent ledger update; repeat lookup')
                with tempfile.NamedTemporaryFile(dir=self.file.parent, delete=False) as out:
                    name = out.name
                    try:
                        out.write(data)
                        out.flush()
                        os.fsync(out.fileno())
                    except BaseException:
                        os.unlink(name)
                        raise
                try:
                    os.replace(name, self.file)
                finally:
                    Path(name).unlink(missing_ok=True)
            finally:
                lock.unlink()

    def execute(self):
        if self.a.action == 'preview':
            return self.preview()
        plan = json.loads(Path(self.a.review).read_bytes())
        reviewed = self.review(plan)
        if self.a.action == 'cutover':
            handoffs = plan.get('handoffs', [])
            need(all(h['owner'].strip() and h['native_followup'].strip() for h in handoffs) and
                 sorted(h['change_id'] for h in handoffs) == sorted(c['id'] for c in plan['conflicts']), 'unresolved upstream conflict')
            refs, dispositions = [], []
            for loc, r in reviewed.items():
                if r['decision'] == 'import':
                    state, item = self.lookup(r)
                    need(state == 'accepted', f'partial native work: {loc}')
                    refs.append({k: item[k] for k in ('foreign_unit', 'native_change_id', 'closure_sha256')})
                else:
                    need(r['decision'] == 'exclude-final', f'unsettled member: {loc}')
                    dispositions.append({k: r[k] for k in ('foreign_unit', 'decision', 'owner', 'rationale')})
            need(refs, 'no native norm to transfer')
            cap = dict(name=plan['capability'], foreign_source=str(self.src), foreign_revision=self.rev, writer='vibesdd',
                       members=list(reviewed), closures=refs, dispositions=dispositions, handoffs=handoffs, review_sha256=sha(encode(plan).encode()))
            if cap['name'] in self.writer:
                need(cap == self.writer[cap['name']], 'prior authority differs')
            else:
                self.publish('capability', cap)
            return cap
        row = reviewed[self.a.member]
        need(row['decision'] == 'import', 'not selected for normative import')
        if self.a.action == 'recheck':
            for previous in self.accepted:
                sibling = reviewed.get(previous['foreign_unit'])
                if previous['foreign_source'] == str(self.src) and sibling is not None:
                    need(sibling['decision'] == 'import' and self.lookup(sibling)[0] == 'accepted', 'previously accepted member drifted')
            s, gen, cursor, evidence = unique(self.state(row), 'missing or ambiguous staged import')
            need(s['session_id'] == self.a.session and s['control_level'] == 'strict' and
                 s['step_id'] in ('plan-import', 'apply-import') and s['base_revision'] == self.base,
                 'wrong session, revision or step')
            need(evidence['row'] == self.mapped[row['foreign_unit']] and evidence['title'].endswith(': ' + self.rationale(row)),
                 'selection changed')
            digest = cursor['approval']
            need(re.fullmatch('[0-9a-f]{64}', digest), 'missing approval')
            folder = safe(gen, 'effects/' + digest)
            raw = safe(folder, 'effect_manifest.json').read_bytes()
            effect = json.loads(raw)
            receipt = json.loads(safe(folder, 'receipt.json').read_bytes())
            need(sha(raw) == digest == receipt['effect_manifest_sha256'] and receipt['proof'] and
                 receipt['provenance'] == 'human-confirmed' and receipt['approval_mode'] == 'strict', 'approval differs')
            for artifact in effect['tests']:
                need(sha(safe(self.dst, artifact['path']).read_bytes()) == artifact['sha256'], 'staged operation drift')
            fold = unique(effect['fold'], 'unexpected effect')
            need(sha(committed(self.dst, self.base, fold['path'])) == fold['before'] and
                 self.current(row['native_target']) == row['destination_postimage'], 'target drift')
            return dict(status='fresh', native_change_id='import-' + self.a.session, effect_sha256=digest)
        action, item = self.lookup(row, self.a.action == 'record')
        if action == 'record':
            self.publish('accepted', item)
        return {'status': action, **item}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('action', choices=['preview', 'lookup', 'recheck', 'record', 'cutover'])
    for flag in ('source', 'destination', 'vibe-bin'):
        p.add_argument('--' + flag, required=True)
    p.add_argument('--review', type=Path)
    p.add_argument('--member')
    p.add_argument('--session')
    a = p.parse_args()
    if a.action != 'preview' and not a.review or a.action in ('lookup', 'record') and not a.member:
        p.error('supply the reviewed file and, for row operations, its exact member locator')
    print(json.dumps(Graduation(a).execute(), ensure_ascii=False, indent=2))


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, KeyError, IndexError, TypeError) as error:
        sys.exit(f'Review required: {error}')
