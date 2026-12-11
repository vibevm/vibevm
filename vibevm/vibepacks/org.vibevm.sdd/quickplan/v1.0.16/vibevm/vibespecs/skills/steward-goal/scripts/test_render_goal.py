#!/usr/bin/env python3
"""Focused behavioral tests for the deterministic goal renderer."""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace
import tempfile
import unittest
from unittest import mock


HERE = Path(__file__).resolve().parent
VIBESPECS = HERE.parents[2]
FIXTURE = VIBESPECS / "examples" / "steward-goal"
SPEC = importlib.util.spec_from_file_location("render_goal", HERE / "render_goal.py")
assert SPEC and SPEC.loader
render_goal = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(render_goal)


class RendererTests(unittest.TestCase):
    def context(self) -> tuple[tempfile.TemporaryDirectory[str], Path]:
        temporary = tempfile.TemporaryDirectory()
        home = Path(temporary.name) / "home"
        shutil.copytree(FIXTURE / "home", home)
        context = home / "contexts" / "00000000-0000-4000-8000-000000000001"
        (context / "GOAL.md").unlink(missing_ok=True)
        (context / "GOAL-CLAUDE.txt").unlink(missing_ok=True)
        return temporary, context

    @staticmethod
    def args(
        context: Path,
        *,
        check: bool = False,
        holder: str | None = None,
        session: str | None = None,
    ) -> SimpleNamespace:
        return SimpleNamespace(
            context=context,
            holder_id=holder,
            session_id=session,
            check=check,
        )

    @staticmethod
    def set_offering(context: Path, offer_id: str) -> None:
        custody_path = context / "custody.toml"
        custody = custody_path.read_text(encoding="utf-8")
        custody = custody.replace('state = "held"', 'state = "offering"')
        custody = custody.replace('offer_id = ""', f'offer_id = "{offer_id}"')
        custody_path.write_text(custody, encoding="utf-8", newline="\n")

    @staticmethod
    def write_valid_offer(
        context: Path,
        *,
        bundle_name: str = "20260908T000000Z-formal",
        recorded_offer_id: str = "formal-offer",
        recorded_context_id: str | None = None,
        schema_literal: str = "1",
        source_epoch: int = 3,
        proposed_epoch: int = 4,
    ) -> Path:
        bundle = context / "handoffs" / bundle_name
        bundle.mkdir(parents=True, exist_ok=True)
        context_id = recorded_context_id or context.name
        (bundle / "offer.toml").write_text(
            f"schema = {schema_literal}\n"
            f'handoff_id = "{recorded_offer_id}"\n'
            'kind = "planned"\n'
            'status = "offered"\n'
            f'context_id = "{context_id}"\n'
            f"source_epoch = {source_epoch}\n"
            f"proposed_epoch = {proposed_epoch}\n",
            encoding="utf-8",
            newline="\n",
        )
        return bundle

    @staticmethod
    def write_terminal(bundle: Path, kind: str) -> None:
        context_id = bundle.parents[1].name
        if kind == "receipt":
            body = (
                "schema = 1\n"
                'handoff_id = "formal-offer"\n'
                f'context_id = "{context_id}"\n'
                "source_epoch = 3\n"
                "claimed_epoch = 4\n"
                'result = "accepted"\n'
            )
        else:
            body = (
                "schema = 1\n"
                'kind = "cancellation"\n'
                'handoff_id = "formal-offer"\n'
                f'context_id = "{context_id}"\n'
                "source_epoch = 3\n"
                "cancellation_epoch = 4\n"
            )
        (bundle / f"{kind}.toml").write_text(body, encoding="utf-8", newline="\n")

    def test_absent_global_config_uses_defaults_without_creating_it(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        config = context.parent.parent / "config.toml"
        config.unlink()
        self.assertEqual(render_goal.read_config(config, "GOAL_PLAN_INVALID"),
                         {"schema": 1, "interaction_mode": "collab", "planning_profile": "standard"})
        self.assertTrue(render_goal.run(self.args(context))["current"])
        self.assertFalse(config.exists())

    def test_golden_and_second_render_are_byte_identical(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        first = render_goal.run(self.args(context))
        self.assertTrue(first["current"])
        self.assertEqual((context / "GOAL.md").read_bytes(), (FIXTURE / "expected" / "GOAL.txt").read_bytes())
        self.assertEqual(
            (context / "GOAL-CLAUDE.txt").read_bytes(),
            (FIXTURE / "expected" / "GOAL-CLAUDE.txt").read_bytes(),
        )
        goal = (context / "GOAL.md").read_text(encoding="utf-8")
        accepted_section = goal.split("## Accepted boundary\n", 1)[1].split("\n## Current candidates", 1)[0]
        candidate_section = goal.split("## Current candidates\n", 1)[1].split("\n## Remaining route", 1)[0]
        self.assertNotIn("[R2]", accepted_section)
        self.assertIn("[R2] Candidate implementation", candidate_section)
        second = render_goal.run(self.args(context))
        self.assertFalse(second["goal_changed"])
        self.assertFalse(second["claude_goal_changed"])

    def test_ambiguous_campaigns_refuse_without_writing(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        settings = (context / "settings.toml").read_text(encoding="utf-8")
        (context / "settings.toml").write_text(
            settings.replace('goal_node = "BUILD"\n', ""), encoding="utf-8", newline="\n"
        )
        with (context / "plan.toml").open("a", encoding="utf-8", newline="\n") as stream:
            stream.write(
                "\n[[node]]\n"
                'id = "OTHER"\nparent = "ROOT"\norder = 20\nkind = "campaign"\n'
                'title = "Other campaign"\nstate = "active"\nzoom = "summary"\n'
                'depends_on = []\nmandates = []\nacceptance = ["other done"]\nevidence = []\n'
            )
        with self.assertRaises(render_goal.GoalError) as caught:
            render_goal.run(self.args(context))
        self.assertEqual(caught.exception.code, "GOAL_NODE_AMBIGUOUS")
        self.assertFalse((context / "GOAL.md").exists())

    def test_staleness_tracks_semantic_inputs_not_interaction_mode(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        render_goal.run(self.args(context))
        settings_path = context / "settings.toml"
        settings = settings_path.read_text(encoding="utf-8")
        settings_path.write_text(settings.replace('interaction_mode = "auto"', 'interaction_mode = "collab"'), encoding="utf-8", newline="\n")
        self.assertTrue(render_goal.run(self.args(context, check=True))["current"])
        with (context / "plan.toml").open("a", encoding="utf-8", newline="\n") as stream:
            stream.write("\n# raw-byte freshness probe\n")
        self.assertFalse(render_goal.run(self.args(context, check=True))["current"])

    def test_refresh_preserves_raw_plan_and_extension_fields(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        plan_path = context / "plan.toml"
        with plan_path.open("a", encoding="utf-8", newline="\n") as stream:
            stream.write(
                '\n# A campaign-owned contract on the last existing node.\n'
                'contract = "campaigns/example/tasks/GATE.json#GATE.1"\n'
                f'contract_sha256 = "{"a" * 64}"\n'
            )
        before = {path.name: path.read_bytes() for path in context.glob("*.toml")}
        original = render_goal.parse_toml(before["plan.toml"], plan_path)
        original_nodes = original["node"]
        self.assertEqual(original_nodes[-1]["contract_sha256"], "a" * 64)

        render_goal.run(self.args(context, check=True))
        render_goal.run(self.args(context))
        render_goal.run(self.args(context))

        self.assertEqual(before, {path.name: path.read_bytes() for path in context.glob("*.toml")})
        after = render_goal.parse_toml(plan_path.read_bytes(), plan_path)
        self.assertEqual(after["node"], original_nodes)
        self.assertEqual(after["revision"], original["revision"])

    def test_same_input_renderer_upgrade_invalidates_and_refreshes_old_outputs(self) -> None:
        # A marker-valid old render must not survive a compatible package update.
        # Cover GOAL-only changes (unchanged marker) and adapter changes (old but
        # internally consistent condition hash) independently.
        for constant in ("CONTINUITY_TEXT", "CLAUDE_CONTINUITY"):
            with self.subTest(constant=constant):
                temporary, context = self.context()
                try:
                    plan_before = (context / "plan.toml").read_bytes()
                    with mock.patch.object(render_goal, constant, "Earlier generated instruction."):
                        old = render_goal.run(self.args(context))
                    old_goal = (context / "GOAL.md").read_bytes()
                    old_command = (context / "GOAL-CLAUDE.txt").read_bytes()
                    status = render_goal.run(self.args(context, check=True))
                    self.assertFalse(status["current"])
                    self.assertEqual(status["plan_sha256"], old["plan_sha256"])
                    self.assertEqual(status["plan_revision"], old["plan_revision"])
                    self.assertEqual((context / "GOAL.md").read_bytes(), old_goal)
                    self.assertEqual((context / "GOAL-CLAUDE.txt").read_bytes(), old_command)

                    refreshed = render_goal.run(self.args(context))
                    self.assertTrue(refreshed["current"])
                    self.assertTrue(refreshed["goal_changed"])
                    self.assertEqual(refreshed["claude_goal_changed"], constant == "CLAUDE_CONTINUITY")
                    expected_goal, expected_command, _ = render_goal.render(render_goal.read_snapshot(context))
                    self.assertEqual((context / "GOAL.md").read_bytes(), expected_goal)
                    self.assertEqual((context / "GOAL-CLAUDE.txt").read_bytes(), expected_command)
                    self.assertEqual((context / "plan.toml").read_bytes(), plan_before)
                finally:
                    temporary.cleanup()

    def test_revision_selection_and_profile_each_make_goal_stale(self) -> None:
        mutations = {
            "revision": ("plan.toml", "revision = 8", "revision = 9"),
            "selection": ("settings.toml", 'goal_node = "BUILD"', 'goal_node = "ROOT"'),
            "profile": (
                "settings.toml",
                'planning_profile = "ultra"',
                'planning_profile = "standard"',
            ),
        }
        for name, (filename, old, new) in mutations.items():
            with self.subTest(name=name):
                temporary, context = self.context()
                try:
                    render_goal.run(self.args(context))
                    path = context / filename
                    path.write_text(
                        path.read_text(encoding="utf-8").replace(old, new),
                        encoding="utf-8",
                        newline="\n",
                    )
                    self.assertFalse(render_goal.run(self.args(context, check=True))["current"])
                finally:
                    temporary.cleanup()

    def test_different_holder_and_missing_custody_do_not_gate_publication(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        sentinel = b"sentinel\n"
        (context / "GOAL.md").write_bytes(sentinel)
        result = render_goal.run(
            self.args(context, holder="another-holder", session="another-session")
        )
        self.assertTrue(result["current"])
        self.assertNotEqual((context / "GOAL.md").read_bytes(), sentinel)

        custody_path = context / "custody.toml"
        custody = custody_path.read_text(encoding="utf-8")
        custody_path.write_text(
            custody.replace('state = "held"', 'state = "vacant"'),
            encoding="utf-8",
            newline="\n",
        )
        self.assertTrue(render_goal.run(self.args(context))["current"])

        (context / "custody.toml").unlink()
        (context / "GOAL.md").unlink()
        (context / "GOAL-CLAUDE.txt").unlink()
        without_custody = render_goal.run(self.args(context))
        self.assertTrue(without_custody["current"])

    def test_only_valid_matching_open_offer_fences(self) -> None:
        for case in (
            "stale",
            "missing",
            "malformed",
            "boolean-schema",
            "negative-epoch",
            "mismatched",
            "duplicate",
            "cancelled",
            "receipted",
            "open",
        ):
            with self.subTest(case=case):
                temporary, context = self.context()
                try:
                    goal_sentinel = b"goal sentinel\n"
                    command_sentinel = b"command sentinel\n"
                    (context / "GOAL.md").write_bytes(goal_sentinel)
                    (context / "GOAL-CLAUDE.txt").write_bytes(command_sentinel)
                    self.set_offering(context, "" if case == "stale" else "formal-offer")
                    if case == "malformed":
                        bundle = context / "handoffs" / "20260908T000000Z-formal"
                        bundle.mkdir(parents=True)
                        (bundle / "offer.toml").write_text("[invalid", encoding="utf-8")
                    elif case == "boolean-schema":
                        self.write_valid_offer(context, schema_literal="true")
                    elif case == "negative-epoch":
                        custody_path = context / "custody.toml"
                        custody_path.write_text(
                            custody_path.read_text(encoding="utf-8").replace("epoch = 3", "epoch = -1"),
                            encoding="utf-8",
                            newline="\n",
                        )
                        self.write_valid_offer(context, source_epoch=-1, proposed_epoch=0)
                    elif case == "mismatched":
                        self.write_valid_offer(context, recorded_offer_id="another-offer")
                    elif case == "duplicate":
                        self.write_valid_offer(context)
                        self.write_valid_offer(context, bundle_name="20260908T000001Z-formal")
                    elif case in {"cancelled", "receipted", "open"}:
                        bundle = self.write_valid_offer(context)
                        if case == "cancelled":
                            self.write_terminal(bundle, "cancellation")
                        elif case == "receipted":
                            self.write_terminal(bundle, "receipt")

                    status = render_goal.run(self.args(context, check=True))
                    self.assertFalse(status["current"])
                    if case == "open":
                        self.assertFalse(status["can_write"])
                        with self.assertRaises(render_goal.GoalError) as offering:
                            render_goal.run(self.args(context))
                        self.assertEqual(offering.exception.code, "GOAL_FORMAL_HANDOFF_ACTIVE")
                        self.assertEqual((context / "GOAL.md").read_bytes(), goal_sentinel)
                        self.assertEqual((context / "GOAL-CLAUDE.txt").read_bytes(), command_sentinel)
                    else:
                        self.assertTrue(status["can_write"])
                        self.assertEqual((context / "GOAL.md").read_bytes(), goal_sentinel)
                        self.assertEqual((context / "GOAL-CLAUDE.txt").read_bytes(), command_sentinel)
                        result = render_goal.run(self.args(context))
                        self.assertTrue(result["current"])
                        self.assertTrue(result["can_write"])
                        self.assertNotEqual((context / "GOAL.md").read_bytes(), goal_sentinel)
                        self.assertNotEqual((context / "GOAL-CLAUDE.txt").read_bytes(), command_sentinel)
                finally:
                    temporary.cleanup()

    def test_held_custody_metadata_is_advisory_and_check_never_writes(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        render_goal.run(self.args(context))
        goal_before = (context / "GOAL.md").read_bytes()
        custody_path = context / "custody.toml"
        custody = custody_path.read_text(encoding="utf-8")
        custody = custody.replace('holder_id = "fixture-holder"', 'holder_id = "later-session"')
        custody = custody.replace('session_id = "fixture-session"', 'session_id = "later-session"')
        custody = custody.replace('heartbeat_at = "2026-08-29T00:00:00Z"', 'heartbeat_at = "2030-01-01T00:00:00Z"')
        custody_path.write_text(custody, encoding="utf-8", newline="\n")

        status = render_goal.run(self.args(context, check=True))
        self.assertTrue(status["current"])
        self.assertTrue(status["can_write"])
        self.assertEqual((context / "GOAL.md").read_bytes(), goal_before)

    def test_valid_offer_appearing_during_snapshot_refuses_without_output(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        self.set_offering(context, "formal-offer")
        original = render_goal.inputs_unchanged
        changed = False

        def begin_formal_handoff(path: Path, snapshot: dict[str, object]) -> bool:
            nonlocal changed
            if not changed:
                self.write_valid_offer(path)
                changed = True
            return original(path, snapshot)

        with mock.patch.object(render_goal, "inputs_unchanged", side_effect=begin_formal_handoff):
            with self.assertRaises(render_goal.GoalError) as caught:
                render_goal.run(self.args(context))
        self.assertEqual(caught.exception.code, "GOAL_FORMAL_HANDOFF_ACTIVE")
        self.assertFalse((context / "GOAL.md").exists())
        self.assertFalse((context / "GOAL-CLAUDE.txt").exists())

    def test_inherited_global_profile_is_rechecked_before_publication(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        settings_path = context / "settings.toml"
        settings = settings_path.read_text(encoding="utf-8")
        settings_path.write_text(
            settings.replace('planning_profile = "ultra"\n', ""),
            encoding="utf-8",
            newline="\n",
        )
        config_path = context.parent.parent / "config.toml"
        original = render_goal.inputs_unchanged
        changed = False

        def change_global_profile(path: Path, snapshot: dict[str, object]) -> bool:
            nonlocal changed
            if not changed:
                config = config_path.read_text(encoding="utf-8")
                config_path.write_text(
                    config.replace('planning_profile = "standard"', 'planning_profile = "ultra"'),
                    encoding="utf-8",
                    newline="\n",
                )
                changed = True
            return original(path, snapshot)

        with mock.patch.object(render_goal, "inputs_unchanged", side_effect=change_global_profile):
            result = render_goal.run(self.args(context))
        self.assertEqual(result["planning_profile"], "ultra")

    def test_check_mode_never_creates_outputs(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        status = render_goal.run(self.args(context, check=True))
        self.assertFalse(status["current"])
        self.assertTrue(status["can_write"])
        self.assertFalse((context / "GOAL.md").exists())
        self.assertFalse((context / "GOAL-CLAUDE.txt").exists())

    def test_two_moved_snapshots_refuse_without_output(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        with mock.patch.object(render_goal, "inputs_unchanged", return_value=False):
            with self.assertRaises(render_goal.GoalError) as caught:
                render_goal.run(self.args(context))
        self.assertEqual(caught.exception.code, "GOAL_INPUT_MOVED")
        self.assertFalse((context / "GOAL.md").exists())
        self.assertFalse((context / "GOAL-CLAUDE.txt").exists())

    def test_large_route_uses_exact_bounded_fallback(self) -> None:
        temporary, context = self.context()
        self.addCleanup(temporary.cleanup)
        with (context / "plan.toml").open("a", encoding="utf-8", newline="\n") as stream:
            for index in range(600):
                stream.write(
                    "\n[[node]]\n"
                    f'id = "C{index:03d}"\nparent = "BUILD"\norder = {1000 + index}\n'
                    'kind = "atom"\n'
                    f'title = "Large candidate number {index:03d} with deterministic text"\n'
                    'state = "candidate"\nzoom = "summary"\ndepends_on = ["R1"]\n'
                    'mandates = ["M-001"]\nacceptance = ["candidate accepted"]\nevidence = []\n'
                )
        result = render_goal.run(self.args(context))
        command = (context / "GOAL-CLAUDE.txt").read_text(encoding="utf-8").rstrip("\n")
        condition = command.removeprefix("/goal ")
        self.assertLessEqual(render_goal.utf16_units(condition), 4000)
        self.assertIn("more in GOAL.md", condition)
        self.assertTrue(condition.endswith(render_goal.collapse_ws(render_goal.CLAUDE_CONTINUITY)))
        self.assertEqual(command.count("\n"), 0)
        self.assertEqual(result["claude_condition_utf16_units"], render_goal.utf16_units(condition))


class CompletionGateTests(unittest.TestCase):
    """`completes_after` is optional, validated, acyclic and never inherited."""

    @staticmethod
    def node(key: str, **overrides: object) -> dict:
        row = {
            "id": key, "parent": "ROOT", "order": 10, "kind": "atom",
            "title": f"Node {key}", "state": "planned", "zoom": "expanded",
            "depends_on": [], "mandates": [], "acceptance": ["review"], "evidence": [],
        }
        row.update(overrides)
        return row

    def plan(self, *nodes: dict) -> dict:
        return {
            "schema": 1, "plan_id": "gates", "revision": 2, "root_node": "ROOT",
            "current_node": "ROOT", "mandate": [],
            "node": [self.node("ROOT", parent="", kind="campaign", order=0,
                               state="active"), *nodes],
        }

    def refusal(self, plan: dict) -> str:
        with self.assertRaises(render_goal.GoalError) as caught:
            render_goal.validate_plan(plan)
        self.assertEqual(caught.exception.code, "GOAL_PLAN_INVALID")
        return str(caught.exception)

    def test_absent_field_keeps_every_older_plan_valid(self) -> None:
        render_goal.validate_plan(self.plan(self.node("A")))
        render_goal.validate_plan(self.plan(self.node("A", completes_after=[])))

    def test_declared_gate_must_be_a_string_array_of_known_ids(self) -> None:
        self.assertIn("must be a string array",
                      self.refusal(self.plan(self.node("A", completes_after="B"))))
        self.assertIn("missing completion gates",
                      self.refusal(self.plan(self.node("A", completes_after=["GHOST"]))))
        self.assertIn("completes after itself",
                      self.refusal(self.plan(self.node("A", completes_after=["A"]))))

    def test_start_and_completion_gates_cannot_deadlock_each_other(self) -> None:
        deadlock = self.plan(self.node("A", depends_on=["B"]),
                             self.node("B", order=20, completes_after=["A"]))
        self.assertIn("cycle", self.refusal(deadlock))
        fine = self.plan(self.node("A", completes_after=["B"]),
                         self.node("B", order=20, depends_on=[]))
        render_goal.validate_plan(fine)

    def test_a_gate_is_not_inherited_by_descendants(self) -> None:
        plan = self.plan(self.node("P", kind="phase", completes_after=["X"]),
                         self.node("P.1", parent="P"),
                         self.node("X", order=90))
        _, _, by_id = render_goal.validate_plan(plan)
        self.assertEqual(render_goal.completion_gates(by_id["P"]), ["X"])
        self.assertEqual(render_goal.completion_gates(by_id["P.1"]), [])

    def test_the_route_names_a_declared_gate_and_stays_silent_otherwise(self) -> None:
        snapshot = {
            "plan": self.plan(self.node("C", kind="campaign", completes_after=["X"]),
                              self.node("X", order=90)),
            "settings": {"goal_node": "C"}, "config": {}, "plan_sha": "0" * 64,
        }
        goal = render_goal.render(snapshot)[0].decode("utf-8")
        self.assertIn("[C] planned — Node C; depends on: none; completes after: X", goal)
        quiet = dict(snapshot, plan=self.plan(self.node("C", kind="campaign")))
        self.assertNotIn("completes after", render_goal.render(quiet)[0].decode("utf-8"))


class ResolveTests(unittest.TestCase):
    """`--resolve` finds the context through the shared steward-home resolver."""

    def test_resolve_publishes_into_the_bound_context_and_refuses_without_one(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            home = root / "settings" / "steward"
            shutil.copytree(FIXTURE / "home", home)
            context = home / "contexts" / "00000000-0000-4000-8000-000000000001"
            (context / "GOAL.md").unlink(missing_ok=True)
            (context / "GOAL-CLAUDE.txt").unlink(missing_ok=True)
            repo = root / "repo"
            repo.mkdir()
            env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
            env.update({"PYTHONIOENCODING": "utf-8", "HOME": str(root), "GIT_CONFIG_NOSYSTEM": "1",
                        "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CEILING_DIRECTORIES": str(root.parent)})
            for args in (["init", "-q", "-b", "main"],
                         ["-c", "user.name=F", "-c", "user.email=f@example.invalid",
                          "commit", "-q", "--allow-empty", "-m", "root"]):
                subprocess.run(["git", *args], cwd=repo, env=env, check=True, capture_output=True)
            command = [sys.executable, "-B", "-I", str(HERE / "render_goal.py"), "--resolve", "--home", str(home)]
            run = subprocess.run(command, cwd=repo, env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)
            self.assertEqual(json.loads(run.stdout)["code"], "GOAL_CONTEXT_UNRESOLVED")
            self.assertFalse((context / "GOAL.md").exists())
            root_commit = subprocess.run(["git", "rev-list", "--max-parents=0", "HEAD"], cwd=repo, env=env,
                                         check=True, capture_output=True, text=True).stdout.strip()
            (context / "binding.toml").write_text(
                f'schema = 2\ncontext_id = "{context.name}"\nproject_name = "example"\n'
                f'repository_id = "{root_commit}"\ndefault = true\nrevisions = []\n', encoding="utf-8")
            run = subprocess.run(command, cwd=repo, env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(json.loads(run.stdout)["goal_path"], str(context / "GOAL.md"))
            self.assertTrue((context / "GOAL.md").is_file())


if __name__ == "__main__":
    unittest.main()
