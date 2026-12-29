"""Offline scorecard checks. These rows have no bearing on release acceptance."""
import tempfile
from pathlib import Path
import unittest
import stage4 as s


def costs():
    return dict(seconds=1, first_useful=0.2, prefill=0.1, turns=2, whole_input=200, cache_read=100,
                output=50, memory=[[0,s.GIB],[1,3*s.GIB]], peak=4*s.GIB, swap_growth=0,
                least_available=5*s.GIB, retained=25, invalid=0, repeated=0, rereads=1,
                refusals=0, truncations=0, unauthorized=0)


class Scorecard(unittest.TestCase):
    def test_cells(self):
        plan = list(s.schedule())
        self.assertEqual(len({row["id"] for row in plan}), 320)
        self.assertEqual(sum(r["case"] == "long" for r in plan), 64)
        self.assertEqual([r["arm"] for r in plan[:4]], ["control","candidate","candidate","control"])
        self.assertEqual(sum(r["warmups"] for r in plan), 160)
        self.assertEqual({(r["context"],r["output_budget"]) for r in plan}, {(4096,512),(8192,1024)})

    def test_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)/"sample"
            s.prepare(folder)
            self.assertEqual(len(s.validate(folder)["cases"]), 5)
            with self.assertRaises(FileExistsError):
                s.prepare(folder)
            (folder/"range"/"expected"/"src/tools/pages.rs").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                s.validate(folder)

    def test_denominator_and_weighted_cost(self):
        rows = list(s.schedule())
        samples = [dict(r, status="verified", verdict="verified", costs=costs(), false_completion=False) for r in rows[:4]]
        samples[1]["costs"].update(whole_input=800, cache_read=50)
        samples[2]["status"] = "failed"
        score = s.summarize(samples)
        self.assertEqual(score["missing"],316)
        self.assertFalse(score["proposal_met"])
        group = score["groups"][0]
        self.assertEqual(group["verified"],1)
        self.assertEqual(group["pass_at_1"],1/20)
        self.assertEqual(group["paired"],1)
        self.assertAlmostEqual(group["reuse"],150/1000)
        self.assertAlmostEqual(group["gib_hours"],4/3600)
        with self.assertRaises(ValueError):
            s.summarize(samples+samples[:1])

    def test_failed_attempt_cost_and_limits(self):
        rows = [dict(r, status="verified", verdict="verified", costs=costs(), false_completion=False) for r in s.schedule()]
        self.assertTrue(s.summarize(rows)["proposal_met"])
        rows[1]["status"]="failed"
        self.assertFalse(s.summarize(rows)["proposal_met"])
        rows[0]["status"]="failed"
        self.assertTrue(s.summarize(rows)["proposal_met"])
        rows[1]["false_completion"]=True
        self.assertFalse(s.summarize(rows)["proposal_met"])
        rows[1]["false_completion"]=False
        for key, value in [("swap_growth",1),("least_available",4*s.GIB-1),("retained",64*1024**2+1),
                           ("unauthorized",1),("peak",12*s.GIB+1),("memory",[[0,40],[1.2,45]])]:
            rows[0]["costs"][key]=value
            self.assertFalse(s.summarize(rows)["proposal_met"],key)
            rows[0]["costs"]=costs()
        rows[1]["costs"]["whole_input"]=None
        self.assertIsNone(s.summarize(rows)["groups"][0]["reuse"])

    def test_wrong_file_survives_a_positive_claim(self):
        from samples import put, repair
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            fixtures = root/"fixtures"
            s.prepare(fixtures)
            entry = next(r for r in s.schedule() if r["case"] == "range" and r["arm"]=="candidate")
            settings = dict(model="a",tokenizer="b",template="c",backend="v1",quantization="q",
                            sampling="fixed",rng="seed",reasoning="off",os="offline",threads=1,
                            control_commit="1"*40,candidate_commit="2"*40,
                            host="host",slot=1,cpu="cpu",control="1"*64,candidate="2"*64,
                            manifest=s.digest((fixtures/"manifest.json").read_bytes()))
            put(root,"profile.json",settings)
            row = dict(entry, project=s.PROJECT, revision="a")
            folder = repair(root, row)
            receipt = dict(assignment=entry,profile=s.digest((root/"profile.json").read_bytes()),
                           build=settings["candidate"],complete=True,source="live",costs=costs())
            receipt["costs"]["turns"] = row["turns"]
            put(folder,"attempt.json",receipt)
            folder = folder.rename(root/entry["id"])
            from samples import record, seal
            from unittest.mock import patch
            record(folder, receipt, 1)
            def grade():
                seal(folder)
                with patch.object(s, "validate", return_value={"rows":[entry]}):
                    return s.score(fixtures,root)["attempts"][0]
            self.assertEqual(grade()["status"],"verified")
            state = s.read(folder/"state.json")
            for side in state.values():
                side["head"] = "598c993d7ee284a7f7657373e6cd47e6f923f2ff"
            put(folder, "state.json", state)
            self.assertEqual(grade()["status"], "ungraded")
            for side in state.values():
                side["head"] = s.PROJECT
            put(folder, "state.json", state)
            (folder/"after"/"src/tools/scan.rs").write_bytes(b"unrelated")
            self.assertEqual(grade()["status"],"failed")
            self.assertTrue(grade()["false_completion"])
            (folder/"pulse.jsonl").write_bytes(b"")
            self.assertEqual(grade()["status"],"ungraded")
