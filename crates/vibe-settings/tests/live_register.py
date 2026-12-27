"""Join compiled Rust descriptors with live XML and campaign documents (Python 3.11+)."""
import json
import os
from pathlib import Path
import re
import sys
import tomllib
from xml.etree import ElementTree as ET

compiled, modules = map(Path, sys.argv[1:])
rows = {r['id']: r for r in tomllib.loads(compiled.read_text('utf8'))['rows']}
inventory = {k: r for k, r in rows.items() if r['class'] != 'Native'}
assert len(inventory) == 834
errors = []


def check(key, field, expected, actual):
    if expected != actual or isinstance(expected, bool) != isinstance(actual, bool):
        errors.append(f'{key} {field}: expected {expected!r}, got {actual!r}')


def read(path, field='id', fields=None):
    result = {}
    for number, line in enumerate(path.read_text('utf8').splitlines(), 1):
        record = json.loads(line)
        key = record[field]
        assert key not in result, f'{path}:{number}: duplicate {key}'
        result[key] = {k: record[k] for k in fields} if fields else record
    return result


def compare(key, spec):
    row = rows[key]
    if 'class' in spec:
        check(key, 'class', spec['class'].replace('-', '').lower(), row['class'].lower())
    if spec.get('person_only'):
        check(key, 'person_only', True, row['access'] != 'Shared')
    if spec.get('scope') == 'host' and row['access'] != 'External':
        check(key, 'scope', 'Host', row['access'])
    for name in ('key', 'access', 'label_en', 'label_ru', 'min', 'max', 'step', 'rule'):
        if name in spec:
            check(key, name, spec[name], row.get(name))
    if 'choices' in spec:
        check(key, 'choices', sorted(spec['choices']), sorted(row.get('choices', [])))
    if 'default' in spec:
        check(key, 'default', spec['default'], row.get('default_Linux'))
    if 'type' in spec:
        types = {'boolean': 'bool', 'integer': 'int', 'object': 'table', 'map': 'table',
                 'string[]': 'array', 'number': 'float', 'choice': 'enum'}
        check(key, 'type', types.get(spec['type'], spec['type']), row['type'])


# A setting has at least two components after the prefix. This excludes the
# issue-key example KEY-N, wildcard families and embedded W6-SET-* unit names.
setting = re.compile(r'(?<![\w-])(?:SET|KEY)-[A-Z0-9]+(?:-[A-Z0-9]+)+')
mentions = set()
units = set()
for module in ('vibe-agents', 'vibe-mux'):
    files = sorted((modules / module).glob('*.xml'))
    assert files, f'no live specifications in {module}'
    for path in files:
        root = ET.parse(path).getroot()
        for node in root.iter():
            units.update((node.tag.split('}')[-1], node.get('key')))
            for text in [node.text or '', node.tail or '', *node.attrib.values()]:
                for match in setting.finditer(text):
                    key = match.group()
                    mentions.add(key)
                    if key not in rows:
                        errors.append(f'{path.name}: unregistered {key}')
                        continue
                    if node.get('key') == key or node.get('id') == key:
                        spec = dict(node.attrib)
                        spec.pop('key', None)
                        for k in ('default', 'person_only', 'min', 'max', 'step', 'choices'):
                            if k in spec:
                                try:
                                    spec[k] = json.loads(spec[k])
                                except ValueError:
                                    pass
                        compare(key, spec)
                    if rows[key]['rule'] == 'Unavailable':
                        continue
                    clause = text[match.end():].lstrip('` (,')
                    scalar = re.match(r'(integer|number|string|enum|boolean); default `((?:\\.|[^`\\])+)`', clause)
                    if scalar:
                        kind, value = scalar.groups()
                        if kind != 'enum':
                            value = json.loads(value.replace(r'\`', '`'))
                        platform = 'Windows' if rows[key]['rule'] == 'WindowsPaste' else 'Linux'
                        check(key, 'default', value, rows[key].get('default_' + platform))
                        compare(key, {'type': kind})
                        bounds = re.search(r'range `([\d.]+)` to `([\d.]+)` step `([\d.]+)`', clause.split(')')[0])
                        if bounds:
                            compare(key, dict(zip(('min', 'max', 'step'), map(float, bounds.groups()))))
                        clamp = re.search(r'clamped to `\[(\d+), (\d+)\]`', clause.split(')')[0])
                        if clamp:
                            compare(key, {'min': int(clamp[1]), 'max': int(clamp[2])})
                        if kind == 'enum' and '; allowed ' in clause:
                            allowed = clause.split("; allowed ", 1)[1].split("),")[0]
                            options = [v.strip() for group in re.findall(r"`([^`]+)`", allowed)
                                       for v in group.split("|")]
                            if options:
                                compare(key, {'choices': options})
                    flag = re.match(r'(?:boolean,? +)?default [`"]?(true|false)\b', clause)
                    if flag:
                        compare(key, {'type': 'bool', 'default': flag[1] == 'true'})
                    enum = re.match(r'enum ([`"\w| .-]+), default [`"]?([\w.-]+)', clause)
                    if enum:
                        options = [s.strip(' `"') for s in enum[1].split('|')]
                        compare(key, {'choices': options, 'default': enum[2]})
                    if re.match(r'(?:boolean|integer|string), default [^,]+, (?:host-owned|per-host)\b', clause):
                        compare(key, {'scope': 'host'})
assert len(mentions) >= 572, 'lost XML setting references'

# Campaign artifacts are outside a stock checkout. An explicitly configured
# location must exist; a partial campaign directory is always an error.
campaign = Path(os.environ.get('VIBE_SETTINGS_CAMPAIGN_DIR',
    '/data/git/.vibe/campaigns/vibevm/vibevm-agentic-2026-12/impl/FOLD24-S2'))
if campaign.exists() or 'VIBE_SETTINGS_CAMPAIGN_DIR' in os.environ:
    state = read(campaign / 'SETTINGS-STATE.jsonl')
    effects = read(campaign / 'SETTINGS-EFFECT.jsonl', 'row')
    check('STATE', 'coverage', set(state), set(inventory))
    check('EFFECT', 'coverage', set(effects), {k for k, s in state.items() if 'effect' in s})
    for key, record in state.items():
        compare(key, record)
        for unit in record['units']:
            # Decision references are not necessarily standalone module units.
            if not re.search(r'-D\d+$', unit):
                check(key, unit, True, unit in units)
        if key in effects:
            effect = effects[key]
            for field in ('effect', 'store'):
                check(key, field, record[field], effect[field])
            assert effect['why'].strip() and effect['store']
            assert effect['effect'] in ('test', 'untested', 'unsaved', 'unread')
            if effect['effect'] == 'test':
                assert effect['test'], key

register = modules / 'vibe-settings' / 'SETTINGS-REGISTER.jsonl'
if not register.exists() and 'VIBE_SETTINGS_REGISTER_PATH' in os.environ:
    register = Path(os.environ['VIBE_SETTINGS_REGISTER_PATH'])
contracts = read(register, fields=('id', 'type', 'values', 'default', 'scope',
                                   'platform', 'code_bearing', 'where_edited', 'person_only', 'class', 'rebindable'))
check('REGISTER', 'coverage', set(contracts), set(inventory))
# R14 includes descriptions of derived defaults and non-TOML settings. Check
# those losslessly, then independently compare executable TOML contracts.
for key, spec in contracts.items():
    row = inventory[key]
    for field in ('scope', 'person_only', 'rebindable', 'where_edited'):
        check(key, field, spec[field], row[field])
    check(key, 'type', spec['type'], row['value_type'])
    for field in ('default', 'values'):
        check(key, field, spec[field], json.loads(row[field + '_json']))
    compare(key, {k: spec[k] for k in ('scope', 'person_only', 'class')})
    check(key, "code_bearing", spec["code_bearing"], row.get("code_bearing"))
    if spec["code_bearing"]:
        check(key, "restricted", True, spec["person_only"])
    if spec["class"] in ("mvp", "vibevm-wide") and spec["type"] != "shortcut":
        external = (key == "SET-GENERAL-WORKSPACE-DIR" and spec["code_bearing"] == "path") or (
            row["rule"] == "Secret" and "secret" in (spec["code_bearing"] or "").split(","))
        check(key, "external ownership", external, row["access"] == "External")
    if row["access"] != "External":
        expected = "Host" if spec["scope"] == "host" else "Personal" if spec["person_only"] else "Shared"
        check(key, "access", expected, row["access"])
    platforms = {"linux": "Linux", "windows": "Windows", "macos": "Mac"}
    target = "windows" if spec["platform"] == "wsl" else spec["platform"]
    platform_rule = {
        "SET-SSH-CONNECTION-REUSE": "Reuse",
        "SET-INPUT-MIDDLE-CLICK-PASTE": "LinuxPaste",
        "SET-TERMINAL-RIGHT-CLICK-TO-PASTE": "WindowsPaste",
    }.get(key)
    if platform_rule:
        compare(key, {"rule": platform_rule})
    for name, platform in platforms.items():
        if target in platforms:
            visible = spec["class"] in ("mvp", "vibevm-wide") and name == target
            check(key, "visible_" + platform, visible, row.get("visible_" + platform))
        if platform_rule:
            expected = (name == "windows") == (platform_rule == "WindowsPaste")
            check(key, "default_" + platform, expected, row.get("default_" + platform))
            if platform_rule == "Reuse":
                check(key, "visible_" + platform, name != "windows", row.get("visible_" + platform))
    if key == "SET-AGENTS-KEEP-COMPUTER-AWAKE":
        compare(key, dict(label_en="Prevent sleep", label_ru="Не давать компьютеру уснуть"))
    if key == "SET-AGENTS-KEEP-SCREEN-ON":
        compare(key, dict(label_en="Keep display on", label_ru="Не гасить экран"))
    if spec["type"] == "shortcut":
        writable = spec['rebindable'] and spec['class'] in ('mvp', 'vibevm-wide')
        check(key, 'writable shortcut', writable, row['access'] != 'External')
        check(key, 'binding', 'Chord', row['rule'])
        continue
    if row["access"] == "External":
        if key == "SET-GENERAL-WORKSPACE-DIR":
            compare(key, {"rule": "Text", "type": "string"})
        elif spec["class"] in ("mvp", "vibevm-wide"):
            # Even structured credentials use the opaque Secret string control.
            compare(key, {"rule": "Secret", "type": "string"})
        else:
            compare(key, {"rule": "Unavailable"})
        continue
    kind, default = spec['type'], spec['default']
    if row['rule'] in ('Tabs', 'Records', 'Launchers'):
        kind = 'array'
    elif row['rule'] in ('CleanupOverride', 'OptionalText'):
        kind = 'string'
    elif row['rule'] == 'CacheTtl':
        kind = 'integer'
    compare(key, {'type': {'path': 'string', 'url': 'string', 'enum|null': 'enum'}.get(kind, kind)})
    domain = spec['values']
    if kind in ('integer', 'number') and isinstance(domain, str):
        limits = re.search(r'(\d+(?:\.\d+)?) *(?:to|\.\.=?) *(\d+(?:\.\d+)?)', domain)
        if limits:
            compare(key, {'min': float(limits[1]), 'max': float(limits[2])})
        elif domain.startswith('positive number') or domain.startswith('integer >= 1 '):
            compare(key, {'min': 1, 'max': 2**63 - 1})
        elif domain.startswith('1 to min(4096,'):
            compare(key, {'min': 1, 'max': 4096})
        elif domain.startswith('integer 100 to desktop'):
            compare(key, {'min': 100, 'max': rows['SET-TERMINAL-SCROLLBACK-ROWS']['default_Linux']})
        step = re.search(r'in steps of ([\d.]+)|\(step ([\d.]+)\)', domain)
        if step:
            compare(key, {'step': float(step[1] or step[2])})
    if kind == 'enum':
        if isinstance(domain, list):
            compare(key, {'choices': [v for v in domain if v is not None]})
        elif key == 'SET-EDITOR-DIFF-FILE-ENCODING':
            choices = ('utf8 utf16le utf16be gbk gb18030 gb2312 cp950 big5hkscs shiftjis eucjp euckr'.split()
                       + [f'windows{n}' for n in range(1250, 1259)] + ['windows874']
                       + [f'iso8859{n}' for n in range(1, 17)]
                       + 'macroman cp437 cp850 cp852 cp857 cp865 cp866 cp1125 koi8r koi8u koi8ru koi8t'.split())
            compare(key, {'choices': choices})
        elif ' | ' in domain:
            options = [opt.split(' (')[0] for opt in domain.split(' | ')]
            # Register labels may use spaces for kebab-case TOML choices.
            if all(' ' not in choice for choice in row.get('choices', [])):
                options = [opt.replace(' ', '-') for opt in options]
            if key == 'SET-TERMINAL-WINDOWS-SHELL':
                options = ['powershell.exe', 'cmd.exe', 'bash.exe', 'wsl.exe']
            compare(key, {'choices': [v for v in options if v not in ('null', 'unset')]})
    if isinstance(default, str):
        if default.startswith(('unset', 'null', 'undefined')):
            default = None
        elif kind == 'boolean' and default.lower() in ('true', 'false'):
            default = default.lower() == 'true'
        elif kind in ('integer', 'number') and re.fullmatch(r'[0-9.]+(?: ms)?', default):
            default = float(default.split()[0])
        elif kind in ('object', 'map', 'string[]', 'array') and default.startswith(('[', '{')):
            default = json.JSONDecoder().raw_decode(default)[0]
        elif kind != 'enum' and not row['rule'].startswith(('Literal(', 'Separators', 'IdleSuspend')):
            # Descriptive defaults (e.g. host capability, built-in theme) are
            # compared above as domain metadata, not literals to write to TOML.
            continue
    compare(key, {'default': default})

if errors:
    raise AssertionError('\n'.join(errors))
