"""Release driver controls use only scripted replies on loopback."""
import contextlib
import difflib
import json
import os
from pathlib import Path
import tempfile
import time
import unittest

import harness as h
import pilot
import scripted
import stage4
import release_sample as sample


def calls(case, initial, goal):
    path, = [p for p in initial if initial[p] != goal[p]]
    source, fixed = initial[path].decode().splitlines(True), goal[path].decode().splitlines(True)
    changes = [x for x in difflib.SequenceMatcher(None, source, fixed, autojunk=False).get_opcodes()
               if x[0] != "equal"]
    _, start, stop, new, end = changes[0]
    read = ("read_file", dict(path=path, offset=start-3, limit=12))
    if case in ("boundary", "carriage"):
        change = ("apply_patch", dict(path=path, patch="".join(
            difflib.unified_diff(source, fixed, "a/"+path, "b/"+path))))
    else:
        change = ("edit_file", dict(path=path, old_str="".join(source[start:stop]),
                                    new_str="".join(fixed[new:end])))
    return [read, change, read, None]


class ReleaseSample(unittest.TestCase):
    def test_memory_boundaries_and_one_second_coverage(self):
        with tempfile.TemporaryDirectory() as tmp:
            series = sample.Memory(Path(tmp), lambda: (100, 110, 0, 9000))
            series.start()
            time.sleep(1.15)
            cost = series.finish()
            self.assertGreaterEqual(len(cost["memory"]), 3)
            self.assertGreater(stage4.memory(cost), 0)
            self.assertEqual(cost["peak"], 110)
            self.assertEqual(cost["swap_growth"], 0)
            self.assertEqual(cost["least_available"], 9000)

    def test_four_repairs_both_conditions_and_complete_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            fixtures = out/"fixtures"
            stage4.prepare(fixtures)
            base = h.base_repository(out, Path(__file__).resolve().parents[2], pilot.PIN)
            client = Path(os.environ["VEX_TEST_CLIENT"])
            profile = out/"profile.json"
            h.put(profile, dict(host="local", slot=1, control=h.sha(client.read_bytes()),
                                candidate="1"*64, manifest=h.sha((fixtures/"manifest.json").read_bytes())))
            self.assertEqual(len(sample.load(fixtures)["rows"]), 320)
            for number, case in enumerate(("carriage", "boundary", "range", "last_line")):
                api = ("chat","messages")[number%2]
                heat = ("cold","warm")[number//2]
                window = (4096,8192)[number%2]
                entry = next(r for r in stage4.schedule() if r["case"] == case and r["protocol"] == api
                             and r["arm"] == "control" and r["heat"] == heat and r["context"] == window)
                _, initial, goal = stage4.workload(case, stage4.PROJECT)
                replies = calls(case, initial, goal)
                servers = []

                @contextlib.contextmanager
                def start():
                    server = scripted.serve(api, replies*(1+entry["warmups"]), window)
                    servers.append(server)
                    try:
                        yield f"http://127.0.0.1:{server.server_port}"
                    finally:
                        server.shutdown()
                        server.server_close()

                def check(project, tests, folder):
                    exact = all((project.root/p).read_bytes() == b for p,b in goal.items())
                    return [dict(test=t, count=1, exit=int(not exact)) for t in tests]

                sample.run(out, fixtures, base, profile, entry["id"], client, start,
                           lambda: (100,110,0,9000), scripted_check=check)
                self.assertEqual(len(servers), 1)
                self.assertEqual(len(servers[0].bodies), 4*(1+entry["warmups"]))
                folder = out/entry["id"]
                run = stage4.read(folder/"attempt.json")
                self.assertEqual(run["source"], "scripted")
                self.assertEqual(run["costs"]["turns"], 4)
                self.assertEqual(run["manifest_sha256"], h.sha((folder/"recording.json").read_bytes()))
                manifest = stage4.read(folder/"recording.json")
                self.assertEqual(stage4.read(folder/"verdict.json")["status"], "verified")
                self.assertEqual(manifest["slot"], 1)
                for path, value in manifest["files"].items():
                    self.assertEqual(value, h.sha((folder/path).read_bytes()))
                for i in range(4):
                    for name in ("request.json","exchange.json","response.sse"):
                        self.assertIn(f"round-{i:02}/{name}", manifest["files"])
                self.assertTrue(stage4.verify_case(folder,api,case,stage4.workload(case, stage4.PROJECT),
                                                  4, project=stage4.PROJECT)["verified"])
                self.assertEqual((out/"warmups"/entry["id"]).is_dir(), bool(entry["warmups"]))
                self.assertEqual([r["exit"] for r in stage4.read(folder/"baseline.json")], [1])
                self.assertTrue((folder/"memory.jsonl").exists())
                self.assertTrue(all(b["max_tokens"] == window//8 for b in servers[0].bodies))

    def test_multiple_slots_fail_before_the_client_starts(self):
        with self.assertRaisesRegex(RuntimeError, "slot"):
            sample.slot({"total_slots": 2}, 8192)

    def test_missing_counter_on_one_exchange_stays_unknown(self):
        from release_capture import costs
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for n in range(2):
                path = root/str(n)
                path.mkdir()
                stats = {"cache_n":10, "predicted_n":4, "prompt_n":20, "prompt_ms":10}
                if n:
                    del stats["cache_n"]
                (path/"response.sse").write_text(scripted.data({"timings":stats}))
            result = costs([root/"0",root/"1"],[],[],{})
            self.assertEqual(result["output"], 8)
            self.assertIsNone(result["cache_read"])
            self.assertIsNone(result["whole_input"])

    def test_oversized_memory_sampling_gap_blocks_recording(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp:
            series = sample.Memory(Path(tmp), lambda: (50,60,0,100))
            with patch("release_capture.time.monotonic", side_effect=[1,2.1]):
                series.start()
                with self.assertRaisesRegex(RuntimeError, "sampling gap"):
                    series.finish()

    def test_all_candidate_policies_use_the_scheduled_tests(self):
        import tomllib
        for case in stage4.CASES:
            entry = next(r for r in stage4.schedule() if r["case"] == case and r["arm"] == "candidate")
            text = stage4.workload(case, stage4.PROJECT)[0]
            names = ["scan","pages","patch"] if case == "long" else [text.split()[3]]
            words, files, env = sample.settings(entry,text,names)
            policy = tomllib.loads(words)["task"]
            self.assertEqual(policy["instruction"], text)
            self.assertEqual(len(policy.get("bindings", [])), 6 if case == "long" else 0)
            command, = tomllib.loads(files[".vex/validate.toml"])["commands"]
            self.assertEqual(command["program"], "cargo")
            self.assertTrue(all(any(t in a for a in command["args"]) for t in names))
            self.assertEqual(env["VEX_CONTEXT_TOKENS"], "4096")

    def test_cgroup_bytes_are_independent_of_resident_memory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, value in [("memory.current", 500), ("memory.peak", 700), ("memory.swap.peak", 16)]:
                (root/name).write_text(str(value))
            from unittest.mock import patch
            original = Path.read_text
            with patch.object(Path, "read_text", lambda p: "MemAvailable: 42 kB" if
                              p == Path("/proc/meminfo") else original(p)):
                self.assertEqual(sample.group_sample(root), (500,700,16,42*1024))

    def test_interrupt_after_baseline_keeps_the_first_assignment(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            fixtures = out/"fixtures"
            stage4.prepare(fixtures)
            base = h.base_repository(out, Path(__file__).resolve().parents[2], pilot.PIN)
            client = Path(os.environ["VEX_TEST_CLIENT"])
            profile = out/"profile.json"
            h.put(profile, dict(host="local", slot=1, control=h.sha(client.read_bytes()),
                                candidate="1"*64, manifest=h.sha((fixtures/"manifest.json").read_bytes()),
                                candidate_commit="1"*40, control_commit="2"*40, threads=1, cpu="fixture",
                                template="v1", sampling="fixed", rng="seed", backend="local", tokenizer="t",
                                model="m", reasoning="off", os="local", quantization="q"))
            entry = next(r for r in stage4.schedule() if r["case"] == "range" and
                         r["heat"] == "cold" and r["arm"] == "control")
            order = []

            @contextlib.contextmanager
            def start():
                server = scripted.serve(entry["protocol"], [], entry["context"])
                try:
                    yield f"http://127.0.0.1:{server.server_port}"
                finally:
                    server.shutdown()
                    server.server_close()

            def baseline(project, tests, folder):
                order.append("baseline")
                return [dict(test=t, count=1, exit=1) for t in tests]

            def interrupted(*args):
                order.append("pulse")
                raise KeyboardInterrupt

            class Observer:
                def reset(self):
                    order.append("reset")

            with patch.object(sample, "capture", interrupted), self.assertRaises(KeyboardInterrupt):
                sample.run(out, fixtures, base, profile, entry["id"], client, start,
                           Observer(), scripted_check=baseline)
            folder = out/entry["id"]
            self.assertTrue((folder/"attempt.json").is_file())
            self.assertEqual(order, ["baseline", "reset", "pulse"])
            with patch.object(stage4, "validate", return_value={"rows":[entry]}):
                grade = stage4.score(fixtures, out)
            self.assertEqual(grade["attempts"][0]["status"], "ungraded")
            self.assertEqual(grade["attempts"][0]["reason"], "KeyboardInterrupt")
            self.assertEqual(sum(g["ungraded"] for g in grade["groups"]), 1)
            self.assertEqual(grade["missing"], 319)
            self.assertFalse(grade["proposal_met"])

    def test_sampling_leaves_half_a_second_for_scheduling(self):
        from unittest.mock import Mock
        series = sample.Memory(Path("."), None)
        series.stop = Mock()
        series.stop.wait.return_value = True
        series.collect()
        self.assertLessEqual(series.stop.wait.call_args.args[0], 0.5)

    def test_memory_peaks_use_the_reset_descriptors(self):
        from unittest.mock import patch
        import release_capture
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root/"memory.current").write_text("300")
            for name in ("memory.peak", "memory.swap.peak"):
                (root/name).write_text("90000")
            with release_capture.GroupSample(root) as sample_peak:
                sample_peak.reset()
                for name, value in (("memory.peak", "420"), ("memory.swap.peak", "0")):
                    path = root/name
                    self.assertTrue(path.read_text().startswith("0"))
                    path.write_text(value)
                    path.rename(root/(name+".old"))
                    path.write_text("90000")
                original = Path.read_text
                with patch.object(Path, "read_text", lambda p: "MemAvailable: 42 kB" if
                                  p == Path("/proc/meminfo") else original(p)):
                    self.assertEqual(sample_peak(), (300,420,0,42*1024))

    def test_interruption_during_receipt_publication_keeps_valid_json(self):
        from unittest.mock import patch
        import release_capture
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            entry = {"id": "case"}
            interrupted = False

            def write(path, value):
                nonlocal interrupted
                if "complete" in value and not interrupted:
                    interrupted = True
                    path.write_text("{")
                    raise KeyboardInterrupt
                h.put(path, value)

            with patch.object(release_capture, "put", write), self.assertRaises(KeyboardInterrupt):
                with sample.assignment_receipt(folder, entry, "profile", "build") as (identity, started):
                    release_capture.seal(folder, entry, identity, started, "profile", "build",
                                         "verified", {}, "scripted")
            self.assertTrue(interrupted)
            receipt = stage4.read(folder/"attempt.json")
            self.assertFalse(receipt["complete"])
            self.assertEqual(receipt["source"], "interrupted")
            self.assertEqual(receipt["manifest_sha256"], h.sha((folder/"recording.json").read_bytes()))
            self.assertEqual(set(stage4.read(folder/"recording.json")["files"]), {"verdict.json"})
