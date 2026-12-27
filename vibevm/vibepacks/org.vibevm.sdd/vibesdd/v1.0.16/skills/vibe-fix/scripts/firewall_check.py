#!/usr/bin/env python3
"""Read-only product audit gates. Python 3.11+; no external dependencies."""

import argparse
from collections import Counter
from hashlib import sha256
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import tomllib
from urllib.parse import unquote, urlsplit


def require(condition, message):
    if not condition:
        raise ValueError(message)


def public(text, words=()):
    folded = unquote(text).replace('\\', '/').casefold()
    for word in ('private/', *words):
        require(word.casefold() not in folded, f'forbidden text: {word}')


def relative(name):
    path = Path(name)
    require(name and not path.anchor and '..' not in path.parts, f'unsafe path: {name}')
    return path


def evidence(root, name):
    path = root / relative(name)
    resolved = path.resolve(strict=True)
    require(resolved.is_relative_to(root.resolve()) and resolved.is_file(), f'invalid file: {path}')
    public(resolved.relative_to(root.resolve()).as_posix())
    return resolved


def blind(args):
    root = args.blind_dir
    raw = evidence(root, 'manifest.json').read_bytes()
    print(f'manifest_sha256={sha256(raw).hexdigest()}')
    manifest = json.loads(raw)
    forbidden = ['visible_summary', *args.stop_words]
    public(raw.decode(), forbidden)
    public(json.dumps(manifest, ensure_ascii=False), forbidden)
    checked = set()
    for row in manifest['files']:
        name = row['id']
        if name.lower().endswith('.png') or row.get('mime') == 'image/png':
            require(name not in checked, f'duplicate PNG: {name}')
            digest = sha256(evidence(root, name).read_bytes()).hexdigest()
            require(digest == row['sha256'], f'wrong sha256: {name}')
            checked.add(name)
    require(checked, 'no PNGs in files')
    for index, step in enumerate(manifest.get('steps', []), 1):
        if step.get('before_png') != step.get('after_png'):
            action = step.get('action')
            if isinstance(action, dict):
                action = action.get('kind')
            labels = (step.get('action_neutral'), action, step.get('label'), step.get('step_label'))
            if not any(isinstance(value, str) and value.strip() for value in labels):
                message = f'step {index}: missing neutral action'
                require(not args.require_actions, message)
                print(f'WARN: {message}')
        for name in [step.get('before_png'), step.get('after_png'), *step.get('transient_refs', [])]:
            if name and name not in checked:
                raise ValueError(f'unlisted frame: {name}')
    print(f'PASS blind: {len(checked)} PNGs')


class Captures(HTMLParser):
    def __init__(self):
        super().__init__()
        self.sources = []

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if key == 'src' and value:
                public(value)
                url = urlsplit(value)
                path = unquote(url.path).removeprefix('./')
                if not url.scheme and not url.netloc and path.startswith('captures/'):
                    self.sources.append(path)


def report(args):
    html = args.report_html.read_text(encoding='utf-8')
    public(html)
    parser = Captures()
    parser.feed(html)
    parser.close()
    for path in parser.sources:
        evidence(args.cycle_dir, path)
    print(f'PASS report: {len(parser.sources)} capture references')


def read(path):
    with path.open('rb') as stream:
        return tomllib.load(stream)


def check_evidence(root, node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in ('evidence_pngs', 'evidence_reviews'):
                require(isinstance(value, list), f'expected array: {key}')
                for name in value:
                    evidence(root, name)
            else:
                check_evidence(root, value)
    elif isinstance(node, list):
        for item in node:
            check_evidence(root, item)


def check_globs(packet):
    require(packet['repos'], 'missing repositories')
    for repo in packet['repos']:
        base = Path(repo['path']).resolve(strict=True)
        require(base.is_dir() and repo['code_globs'], f'missing repo or patterns: {base}')
        for pattern in repo['code_globs']:
            relative(pattern)
            # Older pathlib releases yield directories only for a terminal **.
            glob = pattern + '/*' if pattern.split('/')[-1] == '**' else pattern
            require(any(p.is_file() and p.resolve().is_relative_to(base) for p in base.glob(glob)),
                    f'no file matches {base} / {pattern}')


def build_reports(root, paths, item, found, closed):
    key = item['id']
    guards = item.get('paired_regression_guards', [])
    if not any(g.startswith('CI / release build:') for g in guards):
        return False
    # Build drift is discovered by the driver, not a visual critic.
    if not any(p.match(f'cycles/cycle-{found:03d}/captures/*/driver-report.md') for p in paths):
        return False
    for path in paths:
        if len(path.parts) != 3 or not path.match('campaigns/*/*-report.md'):
            continue
        report = (root / path).read_text(encoding='utf-8')
        if not re.search(rf"(?<![\w-]){re.escape(key)}(?![\w-])", report):
            continue
        for witness in root.glob(f'cycles/cycle-{closed:03d}/captures/*/private/technical-witness.json'):
            capture = witness.parents[1].relative_to(root).as_posix()
            if (capture + '/' in report and witness.resolve().is_relative_to(root.resolve())
                    and witness.is_file()):
                digest = json.loads(witness.read_bytes()).get('binary_sha256', '')
                if re.fullmatch(r'[0-9a-fA-F]{64}', digest):
                    return True
    return False


def latest_debts(ledger):
    latest = {item['id']: item for item in ledger['items']}
    require(len(latest) == len(ledger['items']), 'duplicate debt ID')
    for event in ledger.get('events', []):
        require(event['debt_id'] in latest, 'unknown debt event')
        latest[event['debt_id']] = event
    return latest


def check_pmi(args):
    ledger = read(args.campaign_root / 'registry/debt-ledger.toml')
    latest = latest_debts(ledger)
    waves = {item['id']: item['wave'] for item in ledger['items']}
    registry = read(args.pmi_registry)
    cases = registry['cases']
    counts = Counter(total=len(cases), demo=0, qa=0, READY_CLEAN=0,
                     BLOCKED_BY_WAVE0=0, READY_WITH_CAVEATS=0)
    for case in cases:
        key = case['id']
        refs = case['debt_ids']
        require(isinstance(refs, list), f'{key}: expected debt_ids list')
        open_waves = set()
        for ref in refs:
            require(ref in latest, f'{key}: unknown debt ID {ref}')
            if latest[ref]['status'] in ('open', 'in-fix'):
                open_waves.add(latest[ref].get('wave', waves[ref]))
        expected = 'READY_CLEAN'
        if open_waves:
            expected = 'BLOCKED_BY_WAVE0' if 'Wave 0' in open_waves else 'READY_WITH_CAVEATS'
        require(case['readiness_status'] == expected,
                f"{key}: readiness_status {case['readiness_status']}, expected {expected}")
        require(case['pack'] in ('demo', 'qa'), f'{key}: unknown PMI pack')
        counts[case['pack']] += 1
        counts[expected] += 1
    summary = registry['summary']
    for key, expected in counts.items():
        require(type(summary.get(key)) is int and summary[key] == expected,
                f'summary.{key}: {summary.get(key)}, expected {expected}')
    require(not summary.keys() - counts.keys(), 'unexpected PMI summary counters')
    print(f'PASS pmi: {counts["READY_CLEAN"]}/{len(cases)} READY_CLEAN')


def registries(args):
    root = args.campaign_root
    names = ('targets', 'roles', 'surfaces', 'journeys', 'dependencies', 'debt-ledger')
    data = {name: read(root / 'registry' / f'{name}.toml') for name in names}
    check_evidence(root, data)
    number = read(root / 'GROUP-STATE.toml')['active_cycle']
    cycle = root / 'cycles' / f'cycle-{number:03d}'
    expected = read(cycle / 'CYCLE-STATE.toml')['denominator']['total_atomic_surfaces']
    surfaces = data['surfaces']['surfaces']
    require(len({s['id'] for s in surfaces}) == len(surfaces), 'duplicate surface ID')
    kinds = Counter(s['kind'] for s in surfaces)
    require(not kinds.keys() - {'surface', 'group'}, 'unknown surface kind')
    count = kinds['surface']
    require(count and count == expected, f'atomic denominator: {count} vs {expected}')
    pmi = cycle / 'pmi/pmi-registry.toml'
    if pmi.exists():
        check_evidence(root, read(pmi))
    items = data['debt-ledger']['items']
    latest = latest_debts(data['debt-ledger'])
    for edge in data["dependencies"]["dependencies"]:
        refs = edge.get("debt_ids", [])
        require(isinstance(refs, list) and all(k in latest for k in refs),
                f"{edge['id']}: invalid dependency debt IDs")
    totals = Counter(row['status'] for row in latest.values())
    expected_ids = set()
    for item in items:
        key = item['id']
        row = latest[key]
        status = row['status']
        if status == 'verified-fixed':
            found, closed = item['found_in_cycle'], row.get('closed_in_cycle')
            require(type(found) is int and type(closed) is int and 0 < found <= closed,
                    f'{key}: invalid closure cycle')
            for field, folder in [('evidence_reviews', 'reviews'), ('evidence_pngs', 'captures')]:
                paths = {evidence(root, name).relative_to(root.resolve())
                         for source in (item, row) for name in source.get(field, [])}
                if field == 'evidence_pngs':
                    paths = {p for p in paths if p.suffix.lower() == '.png'}
                elif build_reports(root, paths, item, found, closed):
                    continue
                require(len(paths) >= 2 and all(
                    any(p.is_relative_to(f'cycles/cycle-{n:03d}/{folder}') for p in paths)
                    for n in (found, closed)), f'{key}: missing initial or closure {field}')
        # A frozen handoff retains its IDs as work progresses.
        if status == 'open' or (status in ('in-fix', 'verified-fixed')
                                and item.get('found_in_cycle', number) == number):
            expected_ids.add(key)
    assigned = Counter()
    for path in sorted(cycle.glob('handoff/*/TARGET-REPOS.toml')):
        packet = read(path)
        check_evidence(root, packet)
        assigned.update(packet['debt_ids'])
        if args.check_globs:
            check_globs(packet)
    duplicates = sorted(k for k, n in assigned.items() if n > 1)
    require(not duplicates, f'duplicate handoff IDs: {duplicates}')
    require(expected_ids == assigned.keys(), f'handoff mismatch: {sorted(expected_ids ^ assigned.keys())}')
    print(f'PASS registries: {count} atomic surfaces, {totals["open"]} open debts, '
          f'{totals["verified-fixed"]} verified-fixed, check_globs={args.check_globs}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    b = commands.add_parser('blind')
    b.add_argument('blind_dir', type=Path)
    b.add_argument('--stop-words', nargs='+', default=[])
    b.add_argument('--require-actions', action='store_true', help='fail on unlabeled frame changes')
    b.set_defaults(run=blind)
    r = commands.add_parser('report')
    r.add_argument('report_html', type=Path)
    r.add_argument('cycle_dir', type=Path)
    r.set_defaults(run=report)
    reg = commands.add_parser('registries', aliases=['registry'])
    reg.add_argument('campaign_root', type=Path)
    reg.add_argument('--check-globs', action='store_true')
    reg.set_defaults(run=registries)
    pmi = commands.add_parser('pmi', help='verify PMI readiness against current debts')
    pmi.add_argument('campaign_root', type=Path)
    pmi.add_argument('pmi_registry', type=Path)
    pmi.set_defaults(run=check_pmi)
    args = parser.parse_args()
    try:
        args.run(args)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RuntimeError) as error:
        parser.exit(1, f'FAIL: {error}\n')


if __name__ == '__main__':
    main()
