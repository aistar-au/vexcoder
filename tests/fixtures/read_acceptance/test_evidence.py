"""Claims alone cannot establish an edit, an approval, or a delivered read."""
import json
from corpus import PATHS, archive, digest, read_case
from samples import repair
from pathlib import Path
import tempfile
import unittest

import inventory
from test_inventory import trial, put


def claimed():
    rows = list(inventory.repairs())
    for row in rows:
        row.update(binary_digest=row["revision"]*8, profile_digest="a"*64,
                   correct_renames=6, source="live", end="completed", complete_trace=True,
                   exact=True, checks_passed=True)
    return rows


def recorded(root, row):
    return trial(root, row, scripted=True)


def change_event(folder, kind, **fields):
    path = folder/"pulse.jsonl"
    events = [json.loads(line) for line in path.read_bytes().splitlines()]
    next(e["signal"] for e in events if e["signal"]["type"] == kind).update(fields)
    path.write_text("".join(json.dumps(e)+"\n" for e in events))


class Evidence(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_placeholder_exchanges_cannot_supply_timings(self):
        rows = list(inventory.plan())
        for row in rows:
            trial(self.root, row)
        put(self.root, "rows.json", rows)
        report = inventory.matrix(self.root)
        self.assertEqual(len(report["problems"]), 240)
        self.assertFalse(any(p["pairs"] for p in report["provisional_pairs"]))

    def test_unrecorded_repairs_are_ungraded(self):
        rows = claimed()
        report = inventory.coverage(rows, self.root)
        self.assertEqual(len(report["ungraded"]), 24)

    def test_matrix_checks_every_workload_on_both_protocols(self):
        rows = list(inventory.plan())
        for row in rows:
            recorded(self.root, row)
        put(self.root, "rows.json", rows)
        report = inventory.matrix(self.root)
        self.assertEqual(report["problems"][:3], [])
        self.assertEqual([p["pairs"] for p in report["provisional_pairs"]], [15]*8)

    def example(self, kind="rust"):
        row = next(r for r in inventory.plan() if r["kind"] == kind)
        folder = recorded(self.root, row)
        self.assertIsNone(inventory.inspect(self.root, row))
        return row, folder

    def excluded(self, row):
        put(self.root, "rows.json", [row])
        report = inventory.matrix(self.root)
        self.assertEqual(len(report["problems"]), 240)

    def test_unchanged_file_with_updated_digest(self):
        row, folder = self.example()
        old = read_case("rust")[1]
        (folder/"actual").write_bytes(old)
        result = inventory.read(folder/"result.json")
        result["after"]["sha256"] = digest(old)
        put(folder, "result.json", result)
        self.excluded(row)

    def test_nonempty_placeholder_is_not_a_response(self):
        row, folder = self.example()
        (folder/"round-01"/"response.sse").write_bytes(b"recorded")
        self.excluded(row)

    def test_denied_write(self):
        row, folder = self.example()
        change_event(folder, "approval_resolved", approved=False)
        self.excluded(row)

    def test_call_arguments_must_match(self):
        row, folder = self.example()
        change_event(folder, "tool_call_started", arguments=dict(path="other.rs"))
        self.excluded(row)

    def test_delivered_read_must_match(self):
        row, folder = self.example()
        change_event(folder, "tool_call_completed", output="different bytes")
        self.excluded(row)

    def test_500_records_in_each_file(self):
        row, folder = self.example("compare")
        other = folder/"new.json"
        data = inventory.read(other)
        self.assertEqual(len(data), 500)
        put(folder, "new.json", data[:-1])
        self.excluded(row)

    def test_all_repair_pairs(self):
        rows = claimed()
        for row in rows:
            repair(self.root, row)
        report = inventory.coverage(rows, self.root)
        self.assertEqual(report["ungraded"], [])
        self.assertEqual(len(report["verified"]), 24)

    def long_case(self):
        row = claimed()[0]
        folder = repair(self.root, row)
        return row, folder

    def test_five_renames_and_done_are_a_failure(self):
        row, folder = self.long_case()
        for path, data in zip(PATHS.values(), archive()["long_after"], strict=True):
            (folder/"after"/path).write_bytes(data.encode())
        report = inventory.coverage([row], self.root)
        self.assertEqual(len(report["unsuccessful"]), 1)
        self.assertEqual(report["observations"][0]["correct_renames"], 5)
        self.assertTrue(report["observations"][0]["claim"])

    def test_project_is_bound_to_the_recording(self):
        row, folder = self.long_case()
        state = inventory.read(folder/"state.json")
        for side in state.values():
            side["head"] = "0"*40
        put(folder, "state.json", state)
        self.assertEqual(len(inventory.coverage([row], self.root)["ungraded"]), 1)

    def test_failed_suite_overrules_claim(self):
        row, folder = self.long_case()
        checks = inventory.read(folder/"checks.json")
        checks[0]["exit"] = 1
        put(folder, "checks.json", checks)
        self.assertEqual(len(inventory.coverage([row], self.root)["unsuccessful"]), 1)

    def test_request_continuity_after_clearing(self):
        row, folder = self.long_case()
        request = folder/"round-12"
        body = inventory.read(request/"request.json")
        del body["messages"][1:7]
        put(request, "request.json", body)
        self.assertEqual(len(inventory.coverage([row], self.root)["verified"]), 1)
        body["messages"][0]["content"] = "only the first item"
        put(request, "request.json", body)
        self.assertEqual(len(inventory.coverage([row], self.root)["ungraded"]), 1)

    def test_missing_reread_cannot_supply_authority(self):
        row, folder = self.long_case()
        change_event(folder, "tool_call_completed", output="")
        self.assertEqual(len(inventory.coverage([row], self.root)["ungraded"]), 1)
