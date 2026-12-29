"""Offline checks for the eleven requests in the ten-file case."""
import json
import os
from pathlib import Path
import tempfile
import unittest

import ten_files


class TenFiles(unittest.TestCase):
    def test_ordered_reads_and_final_request(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "scripted"
            result = ten_files.exercise(Path(os.environ["VEX_TEST_CLIENT"]), out)
            self.assertEqual(result["source"], "scripted")
            self.assertEqual(result["context"], 8192)
            self.assertEqual(result["paths"], [f"f{i}.rs" for i in range(10)])
            self.assertEqual(len(result["requests"]), 11)
            for i, row in enumerate(result["requests"]):
                self.assertEqual(row["request"], i + 1)
                if i:
                    self.assertEqual(row["visible_lines"], 400)
                self.assertEqual(row["reused"], 11 * i)
                self.assertEqual(row["processed"], row["prompt"] - 11 * i)
                folder = out / f"round-{i:02}"
                self.assertTrue((folder / "request.json").is_file())
                self.assertTrue((folder / "response.sse").is_file())
            self.assertEqual(ten_files.readback(out), result)

    def test_counters_come_from_the_same_request(self):
        def frame(**fields):
            return "data: " + json.dumps(fields) + "\n\n"

        usage = frame(usage=dict(prompt_tokens=900, prompt_tokens_details=dict(cached_tokens=300)))
        timing = frame(timings=dict(cache_n=300, prompt_n=600))
        self.assertEqual(ten_files.counts(usage + timing), dict(prompt=900, reused=300, processed=600))
        for bad in [usage, timing, usage + frame(timings=dict(prompt_n=600)),
                    usage + frame(timings=dict(cache_n=300, prompt_n=650)),
                    usage + frame(timings=dict(cache_n=-1, prompt_n=901)),
                    usage + timing + frame(timings=dict(cache_n=0, prompt_n=900))]:
            with self.subTest(reply=bad), self.assertRaises(RuntimeError):
                ten_files.counts(bad)


    def test_running_timings_use_the_last_prompt_count(self):
        def timing(count):
            return "data: " + json.dumps(dict(timings=dict(cache_n=1112, prompt_n=count))) + "\n\n"

        usage = 'data: {"usage":{"prompt_tokens":3203,"prompt_tokens_details":{"cached_tokens":1112}}}\n\n'
        stream = timing(0) + timing(2048) + timing(2091) + usage
        self.assertEqual(ten_files.counts(stream), dict(prompt=3203, reused=1112, processed=2091))
        for bad in [timing(-1) + stream, stream + timing(2048), stream + usage.replace("3203", "3204")]:
            with self.subTest(reply=bad), self.assertRaises(RuntimeError):
                ten_files.counts(bad)


if __name__ == "__main__":
    unittest.main()
