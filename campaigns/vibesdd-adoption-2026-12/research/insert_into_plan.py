#!/usr/bin/env python3
"""Safely insert VIBESDD-ADOPTION campaign (1 campaign + 4 phases + 16 groups + 60 atoms) into steward plan.toml."""
import json
import shutil
import sys
import tomllib
from datetime import datetime, timezone
from pathlib import Path

CTX = Path("/home/olegchir/.vibe/steward/contexts/3211e1fa-8e38-41b4-8aed-b0e17fcaadd3")
PLAN_TOML = CTX / "plan.toml"
RESEARCH = Path("/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research")
MANDATE_ID = "OWNER-VIBESDD-ADOPTION-20261203"

MILESTONES = [
    (10, "ADOPT-WORKFLOW", "Wave 1 Core: pure vibe-workflow crate, portable store, 3-level ControlLevel, digest-bound approvals, diagnose and CLI", []),
    (20, "ADOPT-HOST-NEON", "Wave 1 Host & Packages: working-rules@1.0.14 (Neon v1.4), sealed vibesdd@1.0.15, AI-native accelerator seam, host Wave 1 bridge", ["ADOPT-WORKFLOW"]),
    (30, "ADOPT-ANTISLOP", "Wave 2 Anti-Slop & Upgrade: observational telemetry, auto-control ratchet script, Track D (DCE/DSE/DTE + Cold Skeptic), Track U, DESLOP-01..03", ["ADOPT-HOST-NEON"]),
    (40, "ADOPT-EXTERNAL", "Wave 3 MCP & External Migrations: 7 MCP tools + read-only native Prompts, Track F (OpenSpec/SpecKit/Kiro/Schemas), Track R Brownfield, MIG-01..05", ["ADOPT-ANTISLOP"]),
]


def toml_str(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def toml_str_list(items: list[str]) -> str:
    return "[" + ", ".join(toml_str(x) for x in items) + "]"


raw = PLAN_TOML.read_text()
data = tomllib.loads(raw)
if data["revision"] != 1491:
    sys.exit(f"ERROR: expected plan.toml revision 1491, found {data['revision']}")
if any(n["id"] == "VIBESDD-ADOPTION" for n in data["node"]):
    sys.exit("ERROR: VIBESDD-ADOPTION already exists in plan.toml")

# Backup before touching
backup = CTX / "plan.toml.bak-rev1491"
if not backup.exists():
    shutil.copy2(PLAN_TOML, backup)

now_iso = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
updated = raw.replace("revision = 1491", "revision = 1492", 1)
updated = updated.replace(f'updated_at = "{data["updated_at"]}"', f'updated_at = "{now_iso}"', 1)

mandate_block = (
    "\n[[mandate]]\n"
    f"id = {toml_str(MANDATE_ID)}\n"
    'source = "owner-chat:2026-12-03:vibesdd-adoption-product-freeze"\n'
    'text = "Adopt, migrate, upgrade, and semantically distill legacy/existing/external projects into modern VibeSDD via a CLI-first then MCP stateful Prompt Broker (PROP-093..096) with 3-level ControlLevel (strict / yolo-arch-guard default / yolo), optional AI-native Stack Accelerator, Process Neon v1.4 on-demand in working-rules@1.0.14, sealed vibesdd@1.0.15, Track D (DCE + DSE + DTE + Cold Skeptic + auto-control ratchet script), Track U, Track F, Track R, and Wave 1 mixed-version adoption on /data/git/vibevm."\n'
    'disposition = "accepted-owner-request"\n'
    'nodes = ["VIBESDD-ADOPTION"]\n'
)

# Insert mandate block cleanly right before the first [[node]] section
first_node_idx = updated.index("\n[[node]]\n")
updated = updated[:first_node_idx] + mandate_block + updated[first_node_idx:]

blocks = []

# Campaign node
blocks.append(
    "\n[[node]]\n"
    'id = "VIBESDD-ADOPTION"\n'
    'parent = "VIBEVM-ROADMAP"\n'
    "order = 27\n"
    'kind = "campaign"\n'
    'title = "VibeSDD Adoption, Upgrade, Anti-Slop (DCE/DSE/DTE) & External Migration Platform"\n'
    'state = "planned"\n'
    'zoom = "expanded"\n'
    'depends_on = ["VIBESDD-PLATFORM"]\n'
    f"mandates = {toml_str_list([MANDATE_ID])}\n"
    'acceptance = ["Close all 4 milestones (ADOPT-WORKFLOW, ADOPT-HOST-NEON, ADOPT-ANTISLOP, ADOPT-EXTERNAL) against campaigns/vibesdd-adoption-2026-12/CONTRACT.md, PLAN.md, and PROP-093..096; pass all DESLOP-01..03 and MIG-01..05 offline evals, keep PROP-091/PROP-092 12-case evals and vibesdd@1.0.14 untouched and green, and pass all central gates (check-codegen, conform check 0 new, specmap --check, vibe check 0 errors)."]\n'
    "write = []\n"
    "evidence = []\n"
    'note = "Planned via Process Neon v1.4 Mode 2 (60 atoms across 4 phases, 16 capabilities; 27 F0 + 124 Stage F findings closed); workspace: campaigns/vibesdd-adoption-2026-12/"\n'
)

total_atoms = 0
total_groups = 0

for phase_order, ms_id, ms_title, ms_deps in MILESTONES:
    rows = json.loads((RESEARCH / f"{ms_id}.entries.json").read_text())
    blocks.append(
        "\n[[node]]\n"
        f"id = {toml_str(ms_id)}\n"
        'parent = "VIBESDD-ADOPTION"\n'
        f"order = {phase_order}\n"
        'kind = "phase"\n'
        f"title = {toml_str(ms_title)}\n"
        'state = "planned"\n'
        f"depends_on = {toml_str_list(ms_deps)}\n"
        f"mandates = {toml_str_list([MANDATE_ID])}\n"
        'acceptance = ["Close every entry of this milestone\'s capabilities as accepted, dropped or deferred with reasons."]\n'
        "write = []\n"
        "evidence = []\n"
    )

    # Preserve group encounter order
    groups_order = []
    groups_title = {}
    groups_rows = {}
    for row in rows:
        gid = row["group"]
        if gid not in groups_rows:
            groups_order.append(gid)
            groups_title[gid] = row["group_title"]
            groups_rows[gid] = []
        groups_rows[gid].append(row)

    for g_idx, gid in enumerate(groups_order, start=1):
        g_rows = groups_rows[gid]
        total_groups += 1
        blocks.append(
            "\n[[node]]\n"
            f"id = {toml_str(gid)}\n"
            f"parent = {toml_str(ms_id)}\n"
            f"order = {g_idx * 10}\n"
            'kind = "group"\n'
            f"title = {toml_str(groups_title[gid])}\n"
            'state = "planned"\n'
            "depends_on = []\n"
            f"mandates = {toml_str_list([MANDATE_ID])}\n"
            f"acceptance = {toml_str_list([f'Complete the {len(g_rows)} entries of this capability.'])}\n"
            "write = []\n"
            "evidence = []\n"
        )
        for a_idx, row in enumerate(g_rows, start=1):
            total_atoms += 1
            eid = row["id"]
            blocks.append(
                "\n[[node]]\n"
                f"id = {toml_str(eid)}\n"
                f"parent = {toml_str(gid)}\n"
                f"order = {row.get('order', a_idx * 10)}\n"
                'kind = "atom"\n'
                f"title = {toml_str(row['title'])}\n"
                'state = "planned"\n'
                f"depends_on = {toml_str_list(row.get('depends_on', []))}\n"
                f"mandates = {toml_str_list([MANDATE_ID])}\n"
                f"acceptance = {toml_str_list([row['check']])}\n"
                f"write = {toml_str_list(row.get('write', []))}\n"
                "evidence = []\n"
                f"note = {toml_str(f'brief: campaigns/vibesdd-adoption-2026-12/entries/{eid}.md')}\n"
            )

final_text = updated.rstrip() + "\n" + "".join(blocks)

# Validate before writing
parsed = tomllib.loads(final_text)
all_ids = [n["id"] for n in parsed["node"]]
assert len(all_ids) == len(set(all_ids)), "Duplicate node ID after insertion!"
assert len(parsed["node"]) == len(data["node"]) + 1 + len(MILESTONES) + total_groups + total_atoms
assert len(parsed["mandate"]) == len(data["mandate"]) + 1

PLAN_TOML.write_text(final_text)
print(f"SUCCESS: plan.toml updated rev {data['revision']} -> {parsed['revision']}")
print(f"Inserted: 1 mandate + 1 campaign + {len(MILESTONES)} phases + {total_groups} groups + {total_atoms} atoms = {1 + len(MILESTONES) + total_groups + total_atoms} nodes (total nodes={len(parsed['node'])})")
