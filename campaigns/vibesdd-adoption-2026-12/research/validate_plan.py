#!/usr/bin/env python3
"""Process Neon v1.4 §9.1 mechanical validator for VIBESDD-ADOPTION Mode 2 entries."""
import json
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

REPO = Path("/data/git/vibevm")
CAMP = REPO / "campaigns/vibesdd-adoption-2026-12"
ENTRIES_DIR = CAMP / "entries"
RESEARCH = CAMP / "research"
PLAN_TOML = Path("/home/olegchir/.vibe/steward/contexts/3211e1fa-8e38-41b4-8aed-b0e17fcaadd3/plan.toml")

MILESTONES = [
    ("ADOPT-WORKFLOW", "PROP-093-workflow-driver-and-control-levels.xml", 7),
    ("ADOPT-HOST-NEON", "PROP-094-host-adoption-neon-and-accelerators.xml", 4),
    ("ADOPT-ANTISLOP", "PROP-095-antislop-distillation-and-upgrade.xml", 7),
    ("ADOPT-EXTERNAL", "PROP-096-mcp-prompts-and-external-migration.xml", 6),
]

SHARED_FILES = {
    "Cargo.toml",
    "conform.toml",
    "crates/vibe-cli/src/cli/command.rs",
    "crates/vibe-cli/src/main.rs",
    "crates/vibe-cli/src/command_progress.rs",
    "crates/vibe-mcp/src/lib.rs",
    "crates/vibe-mcp/src/tools.rs",
    "crates/vibe-mcp/tests/strict_arguments_sweep.rs",
    "vibe.toml",
    "fixtures/vibesdd-adoption-evals/manifest.toml",
    "fixtures/vibesdd-adoption-evals/check.py",
}

FORBIDDEN_WORDS = [
    re.compile(r"\bTBD\b"),
    re.compile(r"\bif appropriate\b", re.I),
    re.compile(r"\bas needed\b", re.I),
]

errors = []
warnings = []

# 1. Load existing plan.toml node IDs (excluding our own already-inserted campaign nodes)
plan_data = tomllib.loads(PLAN_TOML.read_text())
existing_ids = {
    n["id"]
    for n in plan_data.get("node", [])
    if "OWNER-VIBESDD-ADOPTION-20261203" not in n.get("mandates", [])
}
existing_mandates = {
    m["id"]
    for m in plan_data.get("mandate", [])
    if m["id"] != "OWNER-VIBESDD-ADOPTION-20261203"
}
print(f"Loaded plan.toml rev={plan_data.get('revision')} other_nodes={len(existing_ids)} other_mandates={len(existing_mandates)}")

# 2. Load normative PROP-093..096 facts (and verify canonical PROP-043 requires)
CANON_KINDS = ["specification", "implementation", "verification", "documentation", "decision", "research", "plan", "disposition", "external"]
KIND_RANK = {k: i for i, k in enumerate(CANON_KINDS)}
all_spec_facts = {}
fact_requires = {}
for ms, prop_file, expected_n in MILESTONES:
    prop_short = prop_file.split("-")[0] + "-" + prop_file.split("-")[1]
    root = ET.parse(REPO / "vibevm/vibespecs/common" / prop_file).getroot()
    facts = []
    for el in root.iter():
        if el.attrib.get("fact") == "true":
            fid = el.tag.split("}")[-1]
            facts.append(fid)
            req = el.attrib.get("requires", "")
            parts = req.split(",") if req else []
            if not parts or any(p not in KIND_RANK for p in parts) or parts != sorted(set(parts), key=lambda x: KIND_RANK[x]):
                errors.append(f"{prop_short}#{fid}: invalid or missing canonical PROP-043 requires={req!r}")
            if el.attrib.get("status", "").endswith("/void") and req:
                errors.append(f"{prop_short}#{fid}: forbidden requires on void fact")
            fact_requires[fid] = req
    assert len(facts) == expected_n, f"{prop_file}: expected {expected_n} facts, got {len(facts)}"
    for f in facts:
        all_spec_facts[f"{prop_short}#{f}"] = (ms, prop_file)

# 3. Load all 4 entries.json files
phase_ids = {ms for ms, _, _ in MILESTONES}
group_ids = set()
entry_ids = []
entries_by_id = {}
entries_by_ms = {}

for ms, _, _ in MILESTONES:
    idx_path = RESEARCH / f"{ms}.entries.json"
    if not idx_path.exists():
        errors.append(f"MISSING index: {idx_path}")
        continue
    rows = json.loads(idx_path.read_text())
    entries_by_ms[ms] = rows
    print(f"  {ms}: {len(rows)} entries")
    for row in rows:
        eid = row["id"]
        gid = row["group"]
        group_ids.add(gid)
        entry_ids.append(eid)
        if eid in entries_by_id:
            errors.append(f"DUPLICATE entry id: {eid}")
        entries_by_id[eid] = (ms, row)

# 4. Pairwise disjointness across campaign, phases, groups, entries, and existing plan.toml
new_all_ids = ["VIBESDD-ADOPTION"] + list(phase_ids) + list(group_ids) + entry_ids
if len(new_all_ids) != len(set(new_all_ids)):
    seen = set()
    for x in new_all_ids:
        if x in seen:
            errors.append(f"ID COLLISION inside campaign: {x}")
        seen.add(x)

for x in new_all_ids:
    if x in existing_ids:
        errors.append(f"ID COLLISION with existing plan.toml: {x}")

if "OWNER-VIBESDD-ADOPTION-20261203" in existing_mandates:
    errors.append("Mandate OWNER-VIBESDD-ADOPTION-20261203 already exists in plan.toml")

# 5. 1:1 file parity with entries/*.md
disk_mds = {p.stem for p in ENTRIES_DIR.glob("*.md")}
idx_set = set(entry_ids)
if disk_mds != idx_set:
    missing_disk = idx_set - disk_mds
    extra_disk = disk_mds - idx_set
    if missing_disk:
        errors.append(f"In JSON but missing .md: {sorted(missing_disk)}")
    if extra_disk:
        errors.append(f"Extra .md not in JSON: {sorted(extra_disk)}")

# 6. Validate each entry file + deps + flips + shared files
valid_dep_targets = idx_set | group_ids | phase_ids
flips = {}

for eid, (ms, row) in entries_by_id.items():
    md_path = ENTRIES_DIR / f"{eid}.md"
    if not md_path.exists():
        continue
    txt = md_path.read_text()

    # Check header & commit SHA
    if "04a7a88ee48c460d3547cbfea075ed0f06b4e653" not in txt:
        errors.append(f"{eid}: missing baseline commit SHA 04a7a88ee48c460d3547cbfea075ed0f06b4e653")

    # Check Outcome == title
    m_out = re.search(r"^\*\*Outcome\.\*\*\s*(.+)$", txt, re.M)
    if not m_out:
        errors.append(f"{eid}: missing **Outcome.** line")
    elif m_out.group(1).strip() != row["title"].strip():
        errors.append(f"{eid}: title != Outcome:\n  json: {row['title']!r}\n  md:   {m_out.group(1).strip()!r}")

    # Check cargo-test-ran.sh
    if "tools/cargo-test-ran.sh" not in row["check"]:
        errors.append(f"{eid}: check missing tools/cargo-test-ran.sh: {row['check']}")

    # Check depends_on validity and cross-milestone discipline
    for dep in row.get("depends_on", []):
        if dep not in valid_dep_targets:
            errors.append(f"{eid}: invalid depends_on {dep!r}")
        elif dep in entries_by_id and entries_by_id[dep][0] != ms:
            errors.append(f"{eid}: cross-milestone entry dependency {dep!r} (should depend on capability group ID)")

    # Check protected paths
    for w in row.get("write", []):
        if "fixtures/vibesdd-evals/" in w or w == "fixtures/vibesdd-evals":
            errors.append(f"{eid}: FORBIDDEN write to locked fixtures/vibesdd-evals/: {w}")
        if "vibesdd/v1.0.14" in w:
            errors.append(f"{eid}: FORBIDDEN write to immutable vibesdd/v1.0.14: {w}")
        if ms != "ADOPT-HOST-NEON" and "vibesdd/v1.0.15" in w:
            errors.append(f"{eid}: FORBIDDEN write to sealed vibesdd/v1.0.15 outside M2: {w}")
        if w.endswith("specmap.json") or w in {"AGENTS.md", "GEMINI.md", "CLAUDE.md"}:
            errors.append(f"{eid}: FORBIDDEN write to lead-only file: {w}")

    # Check shared-file serialization line
    touched_shared = [w for w in row.get("write", []) if w in SHARED_FILES]
    if touched_shared and "run one after another" not in txt:
        warnings.append(f"{eid}: writes shared file(s) {touched_shared} without 'run one after another' sentence")

    # Check forbidden open-decision patterns
    for pat in FORBIDDEN_WORDS:
        if pat.search(txt):
            warnings.append(f"{eid}: matches forbidden phrase {pat.pattern!r}")

    # Check fact flips and stale literal tags stripping requires
    for m_flip in re.finditer(r"Status:\s*([A-Z0-9-]+)\s+becomes\s+`?impl/done`?", txt):
        fact_name = m_flip.group(1)
        # Find matching PROP
        matches = [k for k in all_spec_facts if k.endswith(f"#{fact_name}")]
        if not matches:
            errors.append(f"{eid}: unknown flipped fact {fact_name!r}")
        else:
            fk = matches[0]
            flips.setdefault(fk, []).append(eid)
            if f'<{fact_name} fact="true" status="spec/done">' in txt or f'<{fact_name} fact="true" status="impl/done">' in txt:
                errors.append(f"{eid}: stale literal tag for {fact_name} omits requires=\"{fact_requires.get(fact_name, '')}\"")

# 7. Check all 24 normative facts have exactly 1 impl/done flip
for fk in sorted(all_spec_facts):
    owners = flips.get(fk, [])
    if len(owners) == 0:
        errors.append(f"UNFLIPPED normative fact: {fk}")
    elif len(owners) > 1:
        errors.append(f"DUPLICATE impl/done flip for {fk}: {owners}")

# 8. DAG cycle check (expand group deps to group members)
group_members = {}
for eid, (_, row) in entries_by_id.items():
    group_members.setdefault(row["group"], []).append(eid)

adj = {}
for eid, (_, row) in entries_by_id.items():
    deps = []
    for d in row.get("depends_on", []):
        if d in entries_by_id:
            deps.append(d)
        elif d in group_members:
            deps.extend(group_members[d])
    adj[eid] = deps

state = {}
def dfs(u, path):
    state[u] = 1
    for v in adj.get(u, []):
        if state.get(v) == 1:
            errors.append(f"CYCLE detected: {' -> '.join(path + [v])}")
        elif state.get(v, 0) == 0:
            dfs(v, path + [v])
    state[u] = 2

for eid in entries_by_id:
    if state.get(eid, 0) == 0:
        dfs(eid, [eid])

print(f"\nSummary: {len(entries_by_id)} entries, {len(group_ids)} groups, {len(flips)}/{len(all_spec_facts)} facts flipped")
print(f"Errors: {len(errors)}, Warnings: {len(warnings)}")
for e in errors:
    print("  ERROR:", e)
for w in warnings:
    print("  WARN:", w)
sys.exit(1 if errors else 0)
