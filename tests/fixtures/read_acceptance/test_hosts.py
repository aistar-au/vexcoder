"""A pair shares a machine. Independent machines have separate clocks."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import repairs
import stage4
from samples import put, record, repair
from test_evidence import claimed
from test_stage4 import costs


class HostChecks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.profiles = self.root / "profiles"
        self.profiles.mkdir()

    def freeze(self, host, **fields):
        path = self.profiles / (host + ".json")
        put(self.profiles, path.name, dict(host=host, **fields))
        return stage4.digest(path.read_bytes())

    def grade(self, split=False, unknown=False, **west):
        fixtures = self.root / "fixtures"
        stage4.prepare(fixtures)
        common = dict(model="m", tokenizer="t", template="t", backend="b", quantization="q",
                      sampling="fixed", rng="seed", reasoning="off", os="local", threads=2,
                      slot=1, control_commit="1"*40, candidate_commit="2"*40, manifest=stage4.digest((fixtures/"manifest.json").read_bytes()))
        builds = [dict(control="a"*64, candidate="b"*64), dict(control="c"*64, candidate="d"*64)]
        profiles = [self.freeze(host, cpu=host, **(common | (west if host == "west" else {})), **arm)
                    for arm, host in zip(builds, ("east", "west"))]
        entries = [r for r in stage4.schedule() if r["case"] == "range"][:4]
        for i, entry in enumerate(entries):
            host = 1 if split and i == 1 else i//2
            row = dict(entry, project=stage4.PROJECT, revision=str(i))
            folder = repair(self.root, row).rename(self.root / entry["id"])
            cost = dict(costs(), turns=row["turns"], first_useful=0.2 + host/2)
            receipt = dict(assignment=entry, profile="0"*64 if unknown else profiles[host],
                           build=builds[host][entry["arm"]], complete=True, source="live", costs=cost)
            record(folder, receipt, i)
        with patch.object(stage4, "validate", return_value={"rows": entries}):
            return stage4.score(fixtures, self.root)

    def test_stage_four_times_each_host_separately(self):
        result = self.grade()
        for group in result["groups"][:2]:
            self.assertEqual(group["paired"], 2)
            self.assertIsNone(group["timing"])
            self.assertIsNone(group["totals"]["seconds"])
            for host, seconds in [("east", 0.2), ("west", 0.7)]:
                self.assertEqual(group["by_host"][host]["timing"]["first_useful"]["median"], seconds)

    def test_stage_four_rejects_a_different_candidate_commit(self):
        with self.assertRaisesRegex(ValueError, "commit"):
            self.grade(candidate_commit="3"*40)

    def test_stage_four_rejects_a_different_control_commit(self):
        with self.assertRaisesRegex(ValueError, "commit"):
            self.grade(control_commit="4"*40)

    def test_stage_four_requires_complete_commit_ids(self):
        with self.assertRaisesRegex(ValueError, "commit"):
            self.grade(candidate_commit="12345678")

    def test_stage_four_split_pair(self):
        with self.assertRaisesRegex(ValueError, "split pair"):
            self.grade(split=True)

    def test_stage_four_unknown_profile(self):
        with self.assertRaisesRegex(ValueError, "unknown profile"):
            self.grade(unknown=True)

    def cells(self, **west):
        rows = claimed()
        for i, host in enumerate(("east", "west")):
            builds = {rev: str(n+1)*64 for n, rev in enumerate(repairs.REVISIONS)}
            fields = dict(template="plain", sampling={"temperature":0}, backend="local",
                          cpu=host, memory_bytes=(16+i)*2**30, builds=builds)
            if i:
                fields.update(west)
            profile = self.freeze(host, **fields)
            for row in rows[2*i:2*i+2] + (rows[4:] if i else []):
                row.update(host=host, binary_digest=builds[row["revision"]], profile_digest=profile)
                repair(self.root, row)
        return rows

    def changed_profile(self, **fields):
        rows = self.cells(**fields)
        with self.assertRaisesRegex(ValueError, "comparison settings"):
            repairs.coverage(rows, self.root)

    def test_repair_template_must_match(self):
        self.changed_profile(template="different")

    def test_repair_backend_must_match(self):
        self.changed_profile(backend="different")

    def test_repair_sampling_must_match(self):
        self.changed_profile(sampling={"temperature":1})

    def test_repair_builds_must_match(self):
        self.changed_profile(builds={k: str(i+5)*64 for i,k in enumerate(repairs.REVISIONS)})

    def test_repair_extra_setting_must_match(self):
        self.changed_profile(seed=902)

    def test_repair_missing_setting_is_refused(self):
        self.changed_profile(backend=None)

    def test_repair_pairs_on_two_hosts(self):
        rows = self.cells()
        self.assertEqual(len(repairs.coverage(rows, self.root)["verified"]), 24)

    def test_repair_split_pair(self):
        rows = self.cells()
        for key in ("host", "binary_digest", "profile_digest"):
            rows[1][key] = rows[3][key]
        with self.assertRaisesRegex(ValueError, "split pair"):
            repairs.coverage(rows, self.root)

    def test_repair_unknown_profile(self):
        rows = self.cells()
        rows[0]["profile_digest"] = "0"*64
        with self.assertRaisesRegex(ValueError, "unknown profile"):
            repairs.coverage(rows, self.root)

    def test_two_host_schedule_keeps_all_denominators(self):
        rows = [dict(entry, host="east" if entry["seed"] == 901 else "west",
                     status="verified", verdict="verified", costs=costs(), false_completion=False)
                for entry in stage4.schedule()]
        result = stage4.summarize(rows)
        self.assertEqual(result["scheduled"], 320)
        self.assertTrue(result["proposal_met"])
        for group in result["groups"]:
            self.assertEqual(group["verified"], 20)
            self.assertEqual([v["paired"] for v in group["by_host"].values()], [10, 10])
            self.assertIsNone(group["verified_per_gib_hour"])

    def test_duplicate_host_profiles_are_ambiguous(self):
        rows = self.cells()
        self.freeze("east", builds={r: r*8 for r in repairs.REVISIONS})
        (self.profiles/"second.json").write_bytes((self.profiles/"east.json").read_bytes())
        with self.assertRaisesRegex(ValueError, "duplicate host"):
            repairs.coverage(rows, self.root)
