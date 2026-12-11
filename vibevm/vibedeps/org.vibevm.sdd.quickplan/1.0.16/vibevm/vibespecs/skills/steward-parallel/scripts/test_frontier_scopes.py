"""Exercise inline path declarations through the public analysis entry point."""

import copy
from pathlib import Path
import tempfile
import unittest

from test_parallel_frontier import RAW_HASH, frontier, metadata, plan


class InlineSafetyTests(unittest.TestCase):
    def test_inline_conflict_matrix_and_unknowns(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            writer = metadata(writes=["tree"])
            reader = metadata(reads=["tree/leaf"])

            def analyze(left, right, *, active=False, bindings=None):
                p = plan()
                p["node"][1].update(left)
                p["node"][2].update(right)
                if active:
                    p["node"][2]["state"] = "active"
                tasks = {}
                before = copy.deepcopy((p, tasks, bindings))
                result = frontier.analyze(p, tasks, repo, bindings, plan_sha256=RAW_HASH)
                self.assertEqual((p, tasks, bindings), before)
                self.assertFalse(result["dispatch_authorized"])
                return result

            for left, right, code in [(writer, metadata(writes=["tree/leaf"]), "WRITE_WRITE"),
                                      (writer, reader, "WRITE_READ"), (reader, writer, "READ_WRITE"),
                                      (reader, reader, None), (writer, metadata(reads=["trees"]), None)]:
                with self.subTest(left=left, right=right):
                    result = analyze(left, right)
                    self.assertEqual([c["code"] for c in result["conflicts"]], [code] if code else [])
                    self.assertEqual(result["proposed_batches"], [["A"], ["B"]] if code else [["A", "B"]])

            for invalid in [{"write_paths": []}, {"read_paths": []},
                            {"read_paths": "tree", "write_paths": []},
                            {"read_paths": [], "write_paths": [1]},
                            metadata(writes=["tree/*"]), metadata(reads=["../other"])]:
                with self.subTest(invalid=invalid):
                    result = analyze(invalid, invalid)
                    self.assertEqual(result["proposed_batches"], [])
                    for row in result["ready"]:
                        self.assertEqual((row["perimeter_origin"], row["scope_source"], row["issues"]),
                                         ("unknown", "inline", ["PATH_UNKNOWN"]))
                    result = analyze(reader, invalid, active=True)
                    self.assertEqual(result["conflicts"][0]["code"], "PERIMETER_UNKNOWN")
                    self.assertEqual(result["proposed_batches"], [])

            if repo.drive == "":  # No symlink privileges needed on POSIX.
                (repo / "loop").symlink_to("loop")
                result = analyze(reader, metadata(reads=["loop/item"]), active=True)
                self.assertEqual(result["active"][0]["issues"], ["PATH_UNKNOWN"])
                self.assertEqual(result["proposed_batches"], [])

            demand = {"id": "device", "mode": "exclusive"}
            outer = dict(writer, resources=[demand])
            self.assertIsNone(analyze(outer, outer)["ready"][0]["resources"])
            bindings = dict(schema=1, plan_id="sample", plan_revision=3, plan_sha256=RAW_HASH,
                            tasks=[dict(id=k, **metadata(writes=[f"tree/{k}"]), resources=[dict(demand)])
                                   for k in ("A", "B")])
            result = analyze(outer, outer, bindings=bindings)
            self.assertEqual([c["code"] for c in result["conflicts"]], ["RESOURCE_EXCLUSIVE"])
            self.assertEqual(result["proposed_batches"], [["A"], ["B"]])
            for row in bindings["tasks"]:
                row["resources"][0]["mode"] = "shared"
            result = analyze(outer, outer, bindings=bindings)
            self.assertEqual(result["proposed_batches"], [["A", "B"]])
            for row in result["ready"]:
                self.assertTrue(row["resource_capacity_unknown"])
                self.assertEqual((row["scope_source"], row["perimeter_origin"]), ("inline", "bound"))
            bindings["tasks"][0]["write_paths"] = ["."]
            with self.assertRaises(frontier.FrontierError) as caught:
                analyze(outer, outer, bindings=bindings)
            self.assertEqual(caught.exception.code, "BINDINGS_INVALID")
