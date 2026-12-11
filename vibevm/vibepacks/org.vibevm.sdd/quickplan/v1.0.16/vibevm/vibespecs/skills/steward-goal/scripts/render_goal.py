#!/usr/bin/env python3
"""Deterministic reference renderer for quickplan GOAL files."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import tempfile
import tomllib
from typing import Any


SCHEMA = 1
CLAUDE_CONDITION_MAX_UTF16 = 4000
# Shared steward-home resolution (`user-local-state.xml#CONTEXT-RESOLUTION`).
STEWARD_HOME = Path(__file__).resolve().parents[2] / "steward-common/scripts/steward_home.py"
TERMINAL_SELECTION_STATES = {"accepted", "dropped", "superseded", "deferred"}
ROUTE_TERMINAL_STATES = {"accepted", "dropped", "superseded", "deferred"}
ALLOWED_STATES = {
    "planned",
    "ready",
    "active",
    "candidate",
    "accepted",
    "blocked",
    "deferred",
    "dropped",
    "superseded",
}
ALLOWED_KINDS = {
    "portfolio",
    "campaign",
    "phase",
    "workstream",
    "group",
    "atom",
    "gate",
    "horizon",
}
ID_RE = re.compile(r"^[A-Za-z0-9._:-]+$")
MARKER_RE = re.compile(
    r'^<!-- steward-goal schema=(?P<schema>\d+) '
    r'plan_id="(?P<plan_id>[^"]+)" '
    r'plan_revision=(?P<revision>\d+) '
    r'goal_node="(?P<goal_node>[^"]+)" '
    r'planning_profile="(?P<profile>[^"]+)" '
    r'plan_sha256="(?P<plan_sha>[0-9a-f]{64})" '
    r'claude_condition_sha256="(?P<condition_sha>[0-9a-f]{64}|unavailable)" -->$'
)

PROFILE_TEXT = {
    "ultra": (
        "Use extended reasoning across the full route; larger coherent atoms are "
        "allowed only while review and evidence remain bounded. The completeness, "
        "review and gate floor is unchanged."
    ),
    "standard": (
        "Use smaller atoms, explicit per-claim evidence and a backscan after every "
        "completed parent. The completeness, review and gate floor is unchanged."
    ),
}
CONTINUITY_TEXT = (
    "Follow the current owner instruction; status/planning-only requests, stops "
    "and scope limits govern execution. On cold start or after compact/resume, "
    "model or account change, read the complete plan and verify the actual tree, "
    "artifacts and live workers; refresh stale goal bytes. In an uninterrupted "
    "session reuse the complete validated plan while its revision and relevant "
    "input changes are accounted for; otherwise re-read it. Recover durable "
    "evidence and decisions; unfinished reasoning is not evidence. Retain accepted "
    "evidence for an unchanged exact subject and review surviving candidates "
    "before regeneration. Resolve unknown tool outcomes before replay; apply "
    "interruption-recovery retry rules to the same logical episode across "
    "restarts. Bind affected build/test targets before case filters and retain "
    "the required behavioral and consumer-contract proof. A completed atom, "
    "milestone or push does not trigger a full panel; use verification-selection "
    "for scoped checks, evidence reuse and failed/invalidated/unrun panel steps. "
    "Keep the designated final comprehensive gate. Mutation diagnostics require concrete suspicion and lower cost than "
    "the named alternative proof; their bounded episode never resets on restart. When execution "
    "is authorized, continue across accepted intermediate atoms until the requested "
    "boundary, completion, an owner-only decision, external blocker, conflicting "
    "live writer or explicit formal handoff. Context loss or worker termination "
    "is not completion. The goal is complete when every node of the route is "
    "terminal: accepted, dropped, deferred or superseded. A check the owner waived "
    "is dropped, not open. When no open node can move without an outside action, "
    "state what is needed once and stop."
)
CLAUDE_CONTINUITY = (
    "Current owner scope wins, including status/planning-only and stop. On cold "
    "start, compact/resume or model/account change read the complete plan.toml and "
    "refresh stale GOAL.md; while warm, reuse the validated full plan only with "
    "accounted-for revision/input changes. Inspect artifacts and live workers "
    "before retries; resolve unknown tool outcomes before replay. Recover durable "
    "decisions, not unfinished reasoning; unchanged exact-subject acceptance "
    "survives. Follow interruption-recovery; retry and mutation episodes survive "
    "restart. Select affected build/test targets before case filters; preserve "
    "behavior/consumer proof. Atom, milestone and push do not trigger full panels. "
    "Follow verification-selection for scoped checks and step reuse; retain the "
    "designated final comprehensive gate. Mutation diagnostics need concrete suspicion and lower cost than "
    "the named alternative proof. During authorized execution continue across intermediate atoms "
    "until the requested boundary, completion, owner-only decision, external "
    "blocker, conflicting live writer or explicit formal handoff. Process ending "
    "is not completion; the goal is met when the selected node and every "
    "descendant are terminal: accepted, dropped, deferred or superseded. Checks "
    "the owner waived are dropped, not open. If blocked on an outside action, "
    "state it once and stop."
)


class GoalError(RuntimeError):
    """A typed projection refusal."""

    def __init__(self, code: str, message: str) -> None:
        super().__init__(message)
        self.code = code


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def utf16_units(text: str) -> int:
    return len(text.encode("utf-16-le")) // 2


def collapse_ws(text: str) -> str:
    return " ".join(str(text).split())


def md_text(text: str) -> str:
    return str(text).replace("\r\n", "\n").replace("\r", "\n").replace("\n", "\n  ")


def read_bytes(path: Path, code: str) -> bytes:
    try:
        return path.read_bytes()
    except OSError as exc:
        raise GoalError(code, f"cannot read {path}: {exc}") from exc


def read_optional_bytes(path: Path, code: str) -> bytes | None:
    try:
        return path.read_bytes()
    except FileNotFoundError:
        return None
    except OSError as exc:
        raise GoalError(code, f"cannot read {path}: {exc}") from exc


def read_config(path: Path, code: str) -> dict[str, Any]:
    raw = read_optional_bytes(path, code)
    if raw is None:
        return {"schema": 1, "interaction_mode": "collab", "planning_profile": "standard"}
    return parse_toml(raw, path)


def parse_toml(raw: bytes, path: Path) -> dict[str, Any]:
    try:
        return tomllib.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as exc:
        raise GoalError("GOAL_PLAN_INVALID", f"invalid UTF-8 TOML {path}: {exc}") from exc


def require_str(row: dict[str, Any], key: str, owner: str) -> str:
    value = row.get(key)
    if not isinstance(value, str):
        raise GoalError("GOAL_PLAN_INVALID", f"{owner}.{key} must be a string")
    return value


def require_str_list(row: dict[str, Any], key: str, owner: str) -> list[str]:
    value = row.get(key)
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise GoalError("GOAL_PLAN_INVALID", f"{owner}.{key} must be a string array")
    return value


def completion_gates(row: dict[str, Any]) -> list[str]:
    """`completes_after` is optional: an absent field is no completion gate.

    It gates only this node's own acceptance and is never inherited, so every
    plan written before the field exists keeps its exact meaning.
    """
    value = row.get("completes_after")
    return list(value) if isinstance(value, list) else []


def detect_cycle(edges: dict[str, list[str]], label: str) -> None:
    visiting: set[str] = set()
    visited: set[str] = set()

    def walk(node_id: str) -> None:
        if node_id in visiting:
            raise GoalError("GOAL_PLAN_INVALID", f"{label} cycle reaches {node_id}")
        if node_id in visited:
            return
        visiting.add(node_id)
        for target in edges.get(node_id, []):
            walk(target)
        visiting.remove(node_id)
        visited.add(node_id)

    for candidate in edges:
        walk(candidate)


def validate_plan(plan: dict[str, Any]) -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[str, dict[str, Any]]]:
    if plan.get("schema") != 1:
        raise GoalError("GOAL_PLAN_INVALID", "plan schema must be 1")
    plan_id = require_str(plan, "plan_id", "plan")
    if not ID_RE.fullmatch(plan_id):
        raise GoalError("GOAL_PLAN_INVALID", "plan_id is not marker-safe")
    revision = plan.get("revision")
    if not isinstance(revision, int) or isinstance(revision, bool) or revision < 0:
        raise GoalError("GOAL_PLAN_INVALID", "plan.revision must be a non-negative integer")
    mandates = plan.get("mandate")
    nodes = plan.get("node")
    if not isinstance(mandates, list) or not all(isinstance(row, dict) for row in mandates):
        raise GoalError("GOAL_PLAN_INVALID", "plan.mandate must be an array of tables")
    if not isinstance(nodes, list) or not all(isinstance(row, dict) for row in nodes):
        raise GoalError("GOAL_PLAN_INVALID", "plan.node must be an array of tables")

    mandate_ids: set[str] = set()
    for row in mandates:
        mid = require_str(row, "id", "mandate")
        if not ID_RE.fullmatch(mid) or mid in mandate_ids:
            raise GoalError("GOAL_PLAN_INVALID", f"invalid or duplicate mandate id {mid!r}")
        mandate_ids.add(mid)
        require_str(row, "text", mid)
        require_str(row, "disposition", mid)
        require_str_list(row, "nodes", mid)

    by_id: dict[str, dict[str, Any]] = {}
    for row in nodes:
        node_id = require_str(row, "id", "node")
        if not ID_RE.fullmatch(node_id) or node_id in by_id:
            raise GoalError("GOAL_PLAN_INVALID", f"invalid or duplicate node id {node_id!r}")
        by_id[node_id] = row

    parent_edges: dict[str, list[str]] = {}
    dep_edges: dict[str, list[str]] = {}
    gate_edges: dict[str, list[str]] = {}
    for node_id, row in by_id.items():
        parent = require_str(row, "parent", node_id)
        if parent and parent not in by_id:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} has missing parent {parent}")
        parent_edges[node_id] = [parent] if parent else []
        deps = require_str_list(row, "depends_on", node_id)
        missing_deps = [dep for dep in deps if dep not in by_id]
        if missing_deps:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} has missing dependencies {missing_deps}")
        dep_edges[node_id] = deps
        if "completes_after" in row:
            require_str_list(row, "completes_after", node_id)
        gates = completion_gates(row)
        missing_gates = [gate for gate in gates if gate not in by_id]
        if missing_gates:
            raise GoalError("GOAL_PLAN_INVALID",
                            f"{node_id} has missing completion gates {missing_gates}")
        if node_id in gates:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} completes after itself")
        gate_edges[node_id] = gates
        refs = require_str_list(row, "mandates", node_id)
        missing_mandates = [mid for mid in refs if mid not in mandate_ids]
        if missing_mandates:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} has missing mandates {missing_mandates}")
        require_str_list(row, "acceptance", node_id)
        require_str_list(row, "evidence", node_id)
        require_str(row, "title", node_id)
        state = require_str(row, "state", node_id)
        kind = require_str(row, "kind", node_id)
        if state not in ALLOWED_STATES:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} has unknown state {state}")
        if kind not in ALLOWED_KINDS:
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id} has unknown kind {kind}")
        order = row.get("order")
        if not isinstance(order, int) or isinstance(order, bool):
            raise GoalError("GOAL_PLAN_INVALID", f"{node_id}.order must be an integer")

    detect_cycle(parent_edges, "parent")
    # A start gate and a completion gate can deadlock each other, so both edge
    # kinds share one acyclicity check.
    detect_cycle({key: dep_edges[key] + gate_edges[key] for key in by_id},
                 "dependency/completion-gate")
    root_node = require_str(plan, "root_node", "plan")
    current_node = require_str(plan, "current_node", "plan")
    if root_node not in by_id or current_node not in by_id:
        raise GoalError("GOAL_PLAN_INVALID", "root_node/current_node must exist")
    for mandate in mandates:
        missing_nodes = [node for node in mandate["nodes"] if node not in by_id]
        if missing_nodes:
            raise GoalError("GOAL_PLAN_INVALID", f"{mandate['id']} names missing nodes {missing_nodes}")
    return mandates, nodes, by_id


def children_map(nodes: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    children: dict[str, list[dict[str, Any]]] = {}
    for node in nodes:
        children.setdefault(node["parent"], []).append(node)
    for rows in children.values():
        rows.sort(key=lambda row: (row["order"], row["id"]))
    return children


def preorder(root_id: str, children: dict[str, list[dict[str, Any]]], by_id: dict[str, dict[str, Any]]) -> list[dict[str, Any]]:
    result: list[dict[str, Any]] = []

    def walk(node_id: str) -> None:
        result.append(by_id[node_id])
        for child in children.get(node_id, []):
            walk(child["id"])

    walk(root_id)
    return result


def campaign_ancestor(node: dict[str, Any], by_id: dict[str, dict[str, Any]]) -> bool:
    parent = node["parent"]
    while parent:
        row = by_id[parent]
        if row["kind"] == "campaign":
            return True
        parent = row["parent"]
    return False


def select_goal(settings: dict[str, Any], nodes: list[dict[str, Any]], by_id: dict[str, dict[str, Any]]) -> dict[str, Any]:
    selected = settings.get("goal_node")
    if selected is not None:
        if not isinstance(selected, str) or selected not in by_id:
            raise GoalError("GOAL_NODE_INVALID", f"unknown goal_node {selected!r}")
        node = by_id[selected]
        if node["kind"] not in {"campaign", "portfolio"} or node["state"] in TERMINAL_SELECTION_STATES:
            raise GoalError("GOAL_NODE_INVALID", f"goal_node {selected} is not an open campaign/portfolio")
        return node
    candidates = [
        node
        for node in nodes
        if node["kind"] == "campaign"
        and node["state"] not in TERMINAL_SELECTION_STATES
        and not campaign_ancestor(node, by_id)
    ]
    if len(candidates) != 1:
        raise GoalError("GOAL_NODE_AMBIGUOUS", f"expected one inferable campaign, found {len(candidates)}")
    return candidates[0]


def canonical_profile(settings: dict[str, Any], config: dict[str, Any]) -> str:
    profile = settings.get("planning_profile", config.get("planning_profile", "standard"))
    if profile in {"normal", "medium"}:
        profile = "standard"
    if profile not in PROFILE_TEXT:
        raise GoalError("GOAL_PLAN_INVALID", f"unknown planning profile {profile!r}")
    return profile


def read_advisory_toml(path: Path) -> dict[str, Any] | None:
    try:
        raw = path.read_bytes()
    except OSError:
        return None
    try:
        value = tomllib.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError):
        return None
    return value if isinstance(value, dict) else None


def formal_handoff_active(context: Path, custody: dict[str, Any]) -> bool:
    """Return true only for one coherent, matching, unterminated formal offer."""
    if custody.get("state") != "offering":
        return False
    offer_id = custody.get("offer_id")
    epoch = custody.get("epoch")
    if not isinstance(offer_id, str) or not offer_id.strip():
        return False
    if type(epoch) is not int or epoch < 0:
        return False
    if custody.get("context_id") != context.name:
        return False

    try:
        offer_paths = sorted((context / "handoffs").glob("*/offer.toml"))
    except OSError:
        return False
    matches: list[Path] = []
    for offer_path in offer_paths:
        offer = read_advisory_toml(offer_path)
        if offer is None:
            continue
        offer_schema = offer.get("schema")
        source_epoch = offer.get("source_epoch")
        proposed_epoch = offer.get("proposed_epoch")
        if (
            type(offer_schema) is not int
            or type(source_epoch) is not int
            or type(proposed_epoch) is not int
            or source_epoch < 0
            or proposed_epoch < 0
        ):
            continue
        if (
            offer_schema == SCHEMA
            and offer.get("kind") == "planned"
            and offer.get("status") == "offered"
            and offer.get("handoff_id") == offer_id
            and offer.get("context_id") == context.name
            and source_epoch == epoch
            and proposed_epoch == epoch + 1
        ):
            matches.append(offer_path.parent)
    if len(matches) != 1:
        return False
    bundle = matches[0]
    return not (bundle / "receipt.toml").exists() and not (bundle / "cancellation.toml").exists()


def unique_texts(items: list[str]) -> list[str]:
    seen: set[str] = set()
    result: list[str] = []
    for item in items:
        if item not in seen:
            seen.add(item)
            result.append(item)
    return result


def section_with_entries(label: str, entries: list[str], id_entries: list[str], budget: int) -> str:
    if not entries:
        return ""
    full = f" {label}: " + "; ".join(entries) + "."
    if utf16_units(full) <= budget:
        return full
    compact = f" {label}: " + "; ".join(id_entries) + "."
    if utf16_units(compact) <= budget:
        return compact
    prefix = f" {label}: "
    chosen: list[str] = []
    for index, entry in enumerate(id_entries):
        trial = prefix + "; ".join(chosen + [entry])
        remaining = len(id_entries) - index - 1
        suffix = f"; +{remaining} more in GOAL.md." if remaining else "."
        if utf16_units(trial + suffix) > budget:
            break
        chosen.append(entry)
    remaining = len(id_entries) - len(chosen)
    if chosen:
        suffix = f"; +{remaining} more in GOAL.md." if remaining else "."
        return prefix + "; ".join(chosen) + suffix
    fallback = f" {label}: {len(id_entries)} entries in GOAL.md."
    return fallback if utf16_units(fallback) <= budget else ""


def build_condition(selected: dict[str, Any], subtree: list[dict[str, Any]], revision: int) -> str:
    base = collapse_ws(
        f"Within current owner-authorized scope, complete campaign [{selected['id']}] "
        f"{selected['title']} exactly as the current "
        f"stewardship plan.toml revision {revision} defines. Nodes added later do not "
        "extend this condition. It is satisfied when the selected node and all its "
        "descendants at that revision are terminal, or when the latest message names "
        "an outside action that every open node awaits."
    )
    continuity = collapse_ws(CLAUDE_CONTINUITY)
    mandatory = base + " " + continuity
    if utf16_units(mandatory) > CLAUDE_CONDITION_MAX_UTF16:
        raise GoalError("GOAL_CLAUDE_BASE_TOO_LONG", "mandatory Claude goal clauses exceed 4000 UTF-16 units")

    candidates = [node for node in subtree if node["state"] == "candidate"]
    direct_route = [
        node
        for node in subtree
        if node["parent"] == selected["id"] and node["state"] not in ROUTE_TERMINAL_STATES
    ]
    remaining_budget = CLAUDE_CONDITION_MAX_UTF16 - utf16_units(base + " " + continuity)
    candidate_full = [collapse_ws(f"[{node['id']}] {node['title']}") for node in candidates]
    candidate_ids = [f"[{node['id']}]" for node in candidates]
    route_reserve = (
        utf16_units(f" Remaining top-level route: {len(direct_route)} entries in GOAL.md.")
        if direct_route
        else 0
    )
    candidate_text = section_with_entries(
        "Current candidates",
        candidate_full,
        candidate_ids,
        max(0, remaining_budget - route_reserve),
    )
    remaining_budget -= utf16_units(candidate_text)
    route_full = [collapse_ws(f"[{node['id']}] {node['title']} ({node['state']})") for node in direct_route]
    route_ids = [f"[{node['id']}]" for node in direct_route]
    route_text = section_with_entries("Remaining top-level route", route_full, route_ids, remaining_budget)
    condition = base + candidate_text + route_text + " " + continuity
    if utf16_units(condition) > CLAUDE_CONDITION_MAX_UTF16:
        raise GoalError("GOAL_CLAUDE_BASE_TOO_LONG", "bounded Claude condition unexpectedly exceeds limit")
    return condition


def render(snapshot: dict[str, Any]) -> tuple[bytes, bytes | None, dict[str, Any]]:
    plan = snapshot["plan"]
    settings = snapshot["settings"]
    mandates, nodes, by_id = validate_plan(plan)
    selected = select_goal(settings, nodes, by_id)
    children = children_map(nodes)
    subtree = preorder(selected["id"], children, by_id)
    subtree_ids = {node["id"] for node in subtree}
    profile = canonical_profile(settings, snapshot["config"])

    try:
        condition = build_condition(selected, subtree, plan["revision"])
        condition_hash = sha256(condition.encode("utf-8"))
        claude_bytes: bytes | None = ("/goal " + condition + "\n").encode("utf-8")
    except GoalError as exc:
        if exc.code != "GOAL_CLAUDE_BASE_TOO_LONG":
            raise
        condition = None
        condition_hash = "unavailable"
        claude_bytes = None

    marker = (
        f'<!-- steward-goal schema={SCHEMA} plan_id="{plan["plan_id"]}" '
        f'plan_revision={plan["revision"]} goal_node="{selected["id"]}" '
        f'planning_profile="{profile}" plan_sha256="{snapshot["plan_sha"]}" '
        f'claude_condition_sha256="{condition_hash}" -->'
    )
    lines = [marker, f"# Goal — [{selected['id']}] {selected['title']}", "", "## Outcome"]
    lines.append(f"Complete [{selected['id']}] {md_text(selected['title'])}.")
    for acceptance in selected["acceptance"]:
        lines.append(f"- Acceptance: {md_text(acceptance)}")

    referenced_mandates = {
        mid
        for node in subtree
        if node["state"] not in {"dropped", "superseded"}
        for mid in node["mandates"]
    }
    lines.extend(["", "## Governing mandates"])
    for mandate in mandates:
        if mandate["id"] in referenced_mandates:
            lines.append(
                f"- [{mandate['id']}] {mandate['disposition']} — {md_text(mandate['text'])}"
            )
    if not referenced_mandates:
        lines.append("- None.")

    accepted = [
        node
        for node in subtree
        if node["state"] == "accepted"
        and (node["parent"] not in subtree_ids or by_id[node["parent"]]["state"] != "accepted")
    ]
    lines.extend(["", "## Accepted boundary"])
    lines.extend(
        [f"- [{node['id']}] {md_text(node['title'])}" for node in accepted] or ["- None."]
    )

    candidates = [node for node in subtree if node["state"] == "candidate"]
    lines.extend(["", "## Current candidates"])
    if candidates:
        for node in candidates:
            lines.append(f"- [{node['id']}] {md_text(node['title'])}")
            for acceptance in node["acceptance"]:
                lines.append(f"  - Acceptance: {md_text(acceptance)}")
    else:
        lines.append("- None.")

    remaining = [node for node in subtree if node["state"] not in ROUTE_TERMINAL_STATES]
    lines.extend(["", "## Remaining route"])
    for node in remaining:
        deps = ", ".join(node["depends_on"]) if node["depends_on"] else "none"
        gates = completion_gates(node)
        suffix = f"; completes after: {', '.join(gates)}" if gates else ""
        lines.append(
            f"- [{node['id']}] {node['state']} — {md_text(node['title'])}; "
            f"depends on: {deps}{suffix}"
        )
    if not remaining:
        lines.append("- None.")

    deferred = [node for node in subtree if node["state"] == "deferred"]
    lines.extend(["", "## Deferred horizon"])
    if deferred:
        for node in deferred:
            lines.append(f"- [{node['id']}] {md_text(node['title'])}")
            for acceptance in node["acceptance"]:
                lines.append(f"  - Revisit/acceptance: {md_text(acceptance)}")
    else:
        lines.append("- None.")

    closure = list(selected["acceptance"])
    for node in subtree:
        if node["kind"] == "gate" and node["state"] not in ROUTE_TERMINAL_STATES:
            closure.extend(node["acceptance"])
    closure = unique_texts(closure)
    lines.extend(["", "## Completion proof"])
    lines.extend([f"- {md_text(item)}" for item in closure] or ["- No explicit proof declared."])
    lines.extend(["", "## Execution profile", PROFILE_TEXT[profile]])
    lines.extend(["", "## Continuation law", CONTINUITY_TEXT, ""])
    goal_bytes = "\n".join(lines).encode("utf-8")
    metadata = {
        "schema": SCHEMA,
        "plan_id": plan["plan_id"],
        "plan_revision": plan["revision"],
        "goal_node": selected["id"],
        "planning_profile": profile,
        "plan_sha256": snapshot["plan_sha"],
        "claude_condition_sha256": condition_hash,
        "claude_condition_utf16_units": utf16_units(condition) if condition is not None else None,
    }
    return goal_bytes, claude_bytes, metadata


def read_snapshot(context: Path) -> dict[str, Any]:
    settings_raw = read_bytes(context / "settings.toml", "GOAL_PLAN_INVALID")
    custody_raw = read_optional_bytes(context / "custody.toml", "GOAL_PLAN_INVALID")
    plan_raw = read_bytes(context / "plan.toml", "GOAL_PLAN_INVALID")
    config_path = context.parent.parent / "config.toml"
    settings = parse_toml(settings_raw, context / "settings.toml")
    custody = parse_toml(custody_raw, context / "custody.toml") if custody_raw is not None else {}
    plan = parse_toml(plan_raw, context / "plan.toml")
    config = read_config(config_path, "GOAL_PLAN_INVALID")
    return {
        "settings_raw": settings_raw,
        "custody_raw": custody_raw,
        "plan_raw": plan_raw,
        "settings": settings,
        "custody": custody,
        "formal_handoff_active": formal_handoff_active(context, custody),
        "plan": plan,
        "config": config,
        "plan_sha": sha256(plan_raw),
    }


def assert_publish_allowed(snapshot: dict[str, Any]) -> None:
    if snapshot["formal_handoff_active"]:
        raise GoalError(
            "GOAL_FORMAL_HANDOFF_ACTIVE",
            "an explicit formal handoff is offering; receipt or cancel it before publication",
        )


def inputs_unchanged(context: Path, snapshot: dict[str, Any]) -> bool:
    if read_bytes(context / "plan.toml", "GOAL_INPUT_MOVED") != snapshot["plan_raw"]:
        return False
    settings_path = context / "settings.toml"
    config_path = context.parent.parent / "config.toml"
    current_settings = parse_toml(
        read_bytes(settings_path, "GOAL_INPUT_MOVED"), settings_path
    )
    current_config = read_config(config_path, "GOAL_INPUT_MOVED")
    current_custody_raw = read_optional_bytes(context / "custody.toml", "GOAL_INPUT_MOVED")
    current_custody = (
        parse_toml(current_custody_raw, context / "custody.toml")
        if current_custody_raw is not None
        else {}
    )
    return (
        current_settings.get("goal_node") == snapshot["settings"].get("goal_node")
        and canonical_profile(current_settings, current_config)
        == canonical_profile(snapshot["settings"], snapshot["config"])
        and not formal_handoff_active(context, current_custody)
    )


def replace_if_changed(path: Path, data: bytes) -> bool:
    try:
        if path.exists() and path.read_bytes() == data:
            return False
    except OSError as exc:
        raise GoalError("GOAL_INPUT_MOVED", f"cannot inspect {path}: {exc}") from exc
    fd, temp_name = tempfile.mkstemp(prefix=f".{path.name}.new-", dir=path.parent)
    temp = Path(temp_name)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp, path)
    finally:
        try:
            temp.unlink(missing_ok=True)
        except OSError:
            pass
    return True


def current_status(context: Path, goal_bytes: bytes, claude_bytes: bytes | None) -> tuple[bool, list[str]]:
    reasons: list[str] = []
    goal_path = context / "GOAL.md"
    command_path = context / "GOAL-CLAUDE.txt"
    if not goal_path.exists() or goal_path.read_bytes() != goal_bytes:
        reasons.append("GOAL.md missing or stale")
    if claude_bytes is None:
        if command_path.exists():
            reasons.append("GOAL-CLAUDE.txt exists for unavailable adapter")
    elif not command_path.exists() or command_path.read_bytes() != claude_bytes:
        reasons.append("GOAL-CLAUDE.txt missing or stale")
    return not reasons, reasons


def context_of(args: argparse.Namespace) -> Path:
    """`--context`, or the current repository's context through the resolver."""
    if not getattr(args, "resolve", False):
        return args.context
    steward = runpy.run_path(str(STEWARD_HOME))
    try:
        result = steward["resolve"](steward["steward_home"](getattr(args, "home", None)), Path.cwd())
    except steward["StewardError"] as exc:
        raise GoalError("GOAL_CONTEXT_UNRESOLVED", f"{exc.code}: {exc}") from exc
    if result.status == "found":
        return result.context_dir
    if result.status == "ambiguous":
        names = ", ".join(candidate.context_id for candidate in result.candidates)
        raise GoalError("GOAL_CONTEXT_UNRESOLVED", f"several contexts match; name one with --context: {names}")
    raise GoalError("GOAL_CONTEXT_UNRESOLVED", "no steward context is bound to this repository")


def run(args: argparse.Namespace) -> dict[str, Any]:
    context = context_of(args).resolve()
    if not context.is_dir():
        raise GoalError("GOAL_PLAN_INVALID", f"context directory not found: {context}")
    last_moved = False
    for attempt in range(2):
        snapshot = read_snapshot(context)
        goal_bytes, claude_bytes, metadata = render(snapshot)
        current, reasons = current_status(context, goal_bytes, claude_bytes)
        can_write = False
        try:
            assert_publish_allowed(snapshot)
            can_write = True
        except GoalError:
            can_write = False
        if args.check:
            return {
                **metadata,
                "current": current,
                "reasons": reasons,
                "can_write": can_write,
                "goal_path": str(context / "GOAL.md"),
                "claude_goal_path": str(context / "GOAL-CLAUDE.txt"),
            }
        if not can_write:
            raise GoalError(
                "GOAL_FORMAL_HANDOFF_ACTIVE",
                "an explicit formal handoff is offering; goal publication is fenced",
            )
        if not inputs_unchanged(context, snapshot):
            last_moved = True
            continue
        command_changed = False
        command_path = context / "GOAL-CLAUDE.txt"
        if claude_bytes is None:
            if command_path.exists():
                command_path.unlink()
                command_changed = True
        else:
            command_changed = replace_if_changed(command_path, claude_bytes)
        goal_changed = replace_if_changed(context / "GOAL.md", goal_bytes)
        rendered_goal, rendered_command, second_meta = render(snapshot)
        if rendered_goal != goal_bytes or rendered_command != claude_bytes or second_meta != metadata:
            raise GoalError("GOAL_INPUT_MOVED", "second in-memory render was not byte-identical")
        current, reasons = current_status(context, goal_bytes, claude_bytes)
        if not current:
            raise GoalError("GOAL_INPUT_MOVED", "; ".join(reasons))
        return {
            **metadata,
            "current": True,
            "can_write": True,
            "goal_changed": goal_changed,
            "claude_goal_changed": command_changed,
            "goal_path": str(context / "GOAL.md"),
            "claude_goal_path": str(context / "GOAL-CLAUDE.txt"),
        }
    if last_moved:
        raise GoalError("GOAL_INPUT_MOVED", "inputs moved during both bounded snapshots")
    raise GoalError("GOAL_INPUT_MOVED", "unable to obtain a coherent snapshot")


def parser() -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(description=__doc__)
    source = result.add_mutually_exclusive_group(required=True)
    source.add_argument("--context", type=Path, help="steward context directory")
    source.add_argument("--resolve", action="store_true",
                        help="resolve the context of the repository in the current directory")
    result.add_argument("--home", type=Path, help="steward home for --resolve; default <settings dir>/steward")
    result.add_argument(
        "--holder-id",
        help="deprecated compatibility metadata; not an ordinary publication gate",
    )
    result.add_argument(
        "--session-id",
        help="deprecated compatibility metadata; not an ordinary publication gate",
    )
    result.add_argument("--check", action="store_true", help="diagnose only; never write")
    return result


def main() -> int:
    args = parser().parse_args()
    try:
        result = run(args)
    except GoalError as exc:
        print(json.dumps({"ok": False, "code": exc.code, "message": str(exc)}, ensure_ascii=False))
        return 2
    print(json.dumps({"ok": True, **result}, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("current", True) else 3


if __name__ == "__main__":
    raise SystemExit(main())
