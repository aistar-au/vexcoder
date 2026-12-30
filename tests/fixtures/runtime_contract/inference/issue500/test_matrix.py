"""Scripted evidence for one client and one pulse."""
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import matrix


class ReadCounters(unittest.TestCase):
    def test_each_row_records_the_actual_loading_mode(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            args = ["server", "--load-mode", "mmap", "--no-repack"]
            (folder / "server.json").write_text(json.dumps(args))
            self.assertEqual(matrix.server_settings(folder), dict(command=args, no_repack=True))
            (folder / "server.json").write_text('["server"]')
            self.assertFalse(matrix.server_settings(folder)["no_repack"])

    def test_wrong_results_are_scored_and_only_three_consecutive_gaps_stop(self):
        check = matrix.Continuity()
        for grade in [False, False, True, False, True, True, False, False]:
            check.record(dict(graded=grade, fulfilled=False, false_success=True))
        with self.assertRaisesRegex(RuntimeError, "Three consecutive"):
            check.record(dict(graded=False))

    def test_request_count_uses_recorded_exchanges_when_debug_log_omits_attempts(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for i in range(2):
                exchange = folder / f"round-{i:02}"
                exchange.mkdir()
                (exchange / "request.json").write_text("{}")
            row = matrix.requests(folder)
            self.assertEqual(row["attempts"], 2)
            self.assertIsNone(row["rewrites"])

    def measure(self, report, samples=(100, 120), finish=True):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "vex.log").write_text(report)
            pids = {}
            with patch.object(matrix, "disk_bytes", side_effect=samples):
                counters = matrix.Counters(pids)
                end = counters.start(41)
                if finish:
                    end()
            self.assertEqual(pids, {"vex": 41})
            row = counters.collect(folder)
            raw = json.loads((folder / "read-counters.json").read_text())
            self.assertEqual(raw["pid"], 41)
            self.assertEqual(raw["before"], samples[0])
            self.assertEqual(raw["after"], samples[1] if finish else None)
            return row

    def test_client_and_disk_bytes_are_independent(self):
        self.assertEqual(self.measure("VEX_READ_METRICS 41 300 7 101\n"),
                         dict(bytes_scanned=300, retained_bytes=7, peak_read_bytes=101, os_disk_reads=20))

    def test_zero_is_measured(self):
        self.assertEqual(set(self.measure("VEX_READ_METRICS 41 0 0 0\n", (0, 0)).values()), {0})

    def test_missing_ambiguous_and_unrelated_samples(self):
        for text in ("", "VEX_READ_METRICS 41 40 2 10\n" * 2, "VEX_READ_METRICS 42 40 2 10\n",
                     "VEX_READ_METRICS 41 40 20 10\n", "VEX_READ_METRICS 41 40\n"):
            result = self.measure(text)
            self.assertEqual(result.pop("os_disk_reads"), 20)
            self.assertEqual(set(result.values()), {None})
        for samples in ((None, 3), (4, 2), (1, None)):
            self.assertIsNone(self.measure("", samples)["os_disk_reads"])
        self.assertEqual(set(self.measure("VEX_READ_METRICS 41 1 0 1\n", finish=False).values()), {None})

    def test_local_accounting(self):
        if matrix.sys.platform in ("linux", "darwin"):
            sample = matrix.disk_bytes(os.getpid())
            self.assertIsInstance(sample, int)
            self.assertGreaterEqual(sample, 0)

    @unittest.skipUnless(os.getenv("VEX") and os.getenv("SOURCE"), "requires a built client and source tree")
    def test_scripted_pages_on_both_protocols(self):
        import scripted_model
        edits = matrix.edits
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            base = edits.prepare(out)
            task = edits.tasks(base)["middle"]
            for protocol in edits.ENDPOINTS:
                with self.subTest(protocol=protocol):
                    sample = matrix.Counters({})
                    with scripted_model.served(edits, "middle", task, task[2], "right") as url:
                        result = edits.trial(out, base, url, "middle", task, protocol,
                                             dict(VEX_READ_METRICS="1", VEX_TOOLS="targeted"), sample.start)
                    self.assertTrue(result["fulfilled"], result.get("error"))
                    folder = out / f"{task[0]}-middle" / protocol
                    row = sample.collect(folder)
                    self.assertGreater(row["bytes_scanned"], 0)
                    self.assertGreater(row["peak_read_bytes"], 0)
                    self.assertGreaterEqual(row["peak_read_bytes"], row["retained_bytes"])
                    if matrix.sys.platform in ("linux", "darwin"):
                        self.assertGreaterEqual(row["os_disk_reads"], 0)
                    self.assertEqual(row, matrix.Counters({}).collect(folder))

    def test_deadline_and_single_use_directory(self):
        from datetime import datetime
        from zoneinfo import ZoneInfo
        zone = ZoneInfo("Australia/Sydney")
        with tempfile.TemporaryDirectory() as tmp:
            first = Path(tmp) / "sample"
            matrix.claim(first, datetime(2026, 12, 31, 6, 29, tzinfo=zone).timestamp(), 0)
            with self.assertRaises(FileExistsError):
                matrix.claim(first, 1, 0)
            with self.assertRaises(TimeoutError):
                matrix.claim(first / "late", 5, 5)

    def test_cancellation_needs_a_result(self):
        self.assertFalse(matrix.edits.paired(["first"], []))
        self.assertFalse(matrix.edits.paired(["first","first"], ["first"]))
        self.assertTrue(matrix.edits.paired(["first"], ["first"]))
