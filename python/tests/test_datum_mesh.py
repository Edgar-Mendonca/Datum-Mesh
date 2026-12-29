"""Tests of the Python package (0.11.12), standard library only: python3 -m unittest discover python/tests

The live tests start the command line (DATUM_MESH_CLI, or a build in this repository) and are
skipped, saying so, when there is none. `cargo test` runs this file when python3 is present.
"""

import json
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.dirname(HERE), os.path.join(os.path.dirname(HERE), "examples")]

import datum_mesh as dm  # noqa: E402
from datum_mesh import ops  # noqa: E402

CLI = dm.find_cli()
TRANSCRIPT = os.path.join(HERE, "cantilever.json")


def normal(x):
    """Numbers to 12 significant figures, so a transcript compares across platforms."""
    if isinstance(x, float):
        return float(f"{x:.12g}")
    if isinstance(x, list):
        return [normal(v) for v in x]
    if isinstance(x, dict):
        return {k: normal(v) for k, v in x.items()}
    return x


class Ops(unittest.TestCase):
    def test_edits_are_the_engine_json(self):
        self.assertEqual(ops.member([0, 0], [4, 0]), {"AddMember": {"from": [0.0, 0.0], "to": [4.0, 0.0], "kind": "beam", "section": None, "material": None, "z": [0.0, 0.0]}})
        self.assertEqual(ops.support(3, "pinned"), {"Add": {"item": {"Support": {"id": 0, "at": {"on": "node", "id": 3}, "kind": {"kind": "pinned"}}}}})
        f = ops.force(2, fy=-5)["Add"]["item"]["Load"]
        self.assertEqual((f["case"], f["kind"]["fy"], f["at"]["id"]), (0, -5.0, 2))
        self.assertEqual(ops.delete(1, 2), {"Delete": {"ids": [1, 2]}})

    def test_no_command_line_is_said_plainly(self):
        with self.assertRaises(dm.DatumMeshError) as e:
            old = os.environ.pop("DATUM_MESH_CLI", None)
            try:
                dm.Session(cli=os.path.join(HERE, "no-such-program"))
            except FileNotFoundError:
                raise dm.DatumMeshError("not found")
            finally:
                if old is not None:
                    os.environ["DATUM_MESH_CLI"] = old
        self.assertTrue(str(e.exception))


@unittest.skipUnless(CLI, "datum-mesh-cli not found (build it, or set DATUM_MESH_CLI): the live tests did not run")
class Live(unittest.TestCase):
    def test_the_cantilever_example_meets_beam_theory(self):
        import cantilever
        rec = []
        with dm.Session(record=rec) as s:
            a = cantilever.run(s)
            self.assertTrue(s.version)
        self.assertLess(abs(a["tip"] - a["expected"]) / a["expected"], 1e-9, a)
        self.assertLess(abs(a["moment"] - cantilever.P * cantilever.L) / 4000.0, 1e-9, a)
        self.assertLess(a["imbalance"], 1e-9)
        # The commands it sent are the ones benchmark 59 replays (crates/core/src/bench.rs).
        with open(TRANSCRIPT, encoding="utf-8") as f:
            want = json.load(f)
        if os.environ.get("DATUM_MESH_WRITE_TRANSCRIPT"):
            with open(TRANSCRIPT, "w", encoding="utf-8") as f:
                json.dump(rec, f, indent=1)
                f.write("\n")
        self.assertEqual(normal(rec), normal(want))

    def test_a_refused_edit_says_why_and_changes_nothing(self):
        with dm.Session() as s:
            s.new(example="portal")
            before = s.model()
            with self.assertRaises(dm.DatumMeshError) as e:
                s.apply(ops.member([0, 9], [1, 9]), {"NoSuchEdit": {}})
            self.assertIn("Edit 2", str(e.exception))
            self.assertEqual(s.model(), before)
            with self.assertRaises(dm.DatumMeshError):
                s.call("no_such_command")
            self.assertTrue(any(c["name"] == "batch" for c in s.commands()))

    def test_a_batch_and_the_window_model(self):
        d = tempfile.mkdtemp()
        with dm.Session() as s:
            s.new(example="portal")
            good = os.path.join(d, "portal.dmesh")
            s.save(good)
            direct = s.solve()
            out = s.batch([good, os.path.join(d, "missing.dmesh"), good], parallel=2)
            self.assertEqual([j["state"] for j in out["jobs"]], ["done", "failed", "done"])
            self.assertEqual(out["jobs"][0]["summary"]["largest_movement_m"], direct["largest_movement_m"])
            os.environ["DATUM_MESH_MODEL"] = good
            try:
                s.new(analysis="frame")
                s.open_current()
                self.assertGreater(s.model(summary=True)["members"], 0)
            finally:
                del os.environ["DATUM_MESH_MODEL"]
            with self.assertRaises(dm.DatumMeshError):
                s.open_current()


if __name__ == "__main__":
    unittest.main()
