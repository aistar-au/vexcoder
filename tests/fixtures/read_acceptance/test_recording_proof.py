"""Synthetic recordings exercise rejection only. They never qualify a build."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import stage4 as s
from samples import put, repair, record, seal
from test_stage4 import costs


class RecordingProof(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.fixtures = self.root/"fixtures"
        s.prepare(self.fixtures)
        self.profile = dict(model="a",tokenizer="b",template="c",backend="v1",quantization="q",
                            sampling="fixed",rng="seed",reasoning="off",os="offline",threads=1,
                            control_commit="1"*40,candidate_commit="2"*40,
                            host="host",slot=1,cpu="cpu",control="1"*64,candidate="2"*64,
                            manifest=s.digest((self.fixtures/"manifest.json").read_bytes()))
        put(self.root,"profile.json", self.profile)
        self.entries = [r for r in s.schedule() if r["case"]=="range" and r["arm"]=="candidate"
                        and r["protocol"]=="chat"][:2]
        self.a, self.b = [self.make(i, entry) for i, entry in enumerate(self.entries)]

    def make(self, i, entry):
        row = dict(entry, project=s.PROJECT, revision=str(i))
        folder = repair(self.root, row).rename(self.root/entry["id"])
        receipt = dict(assignment=entry,profile=s.digest((self.root/"profile.json").read_bytes()),
                       build=self.profile[entry["arm"]],complete=True,source="live",costs=costs())
        receipt["costs"]["turns"] = row["turns"]
        record(folder,receipt,i)
        return folder

    def score(self):
        with patch.object(s, "validate", return_value={"rows": self.entries}):
            return s.score(self.fixtures, self.root)["attempts"]

    def reject(self):
        with self.assertRaises(ValueError):
            self.score()

    def test_separate_recordings_can_repeat_the_same_request_and_reply(self):
        for file in ["request.json","response.sse"]:
            self.assertEqual((self.a/"round-00"/file).read_bytes(),(self.b/"round-00"/file).read_bytes())
        self.assertEqual([r["status"] for r in self.score()],["verified","verified"])

    def interrupt(self, folder):
        run = s.read(folder/"attempt.json")
        run.update(source="interrupted", complete=False, costs={}, reason="KeyboardInterrupt")
        put(folder, "attempt.json", run)
        verdict = s.read(folder/"verdict.json")
        verdict["status"] = "cancelled"
        put(folder, "verdict.json", verdict)
        seal(folder)

    def test_interrupted_attempt_stays_in_the_denominator(self):
        # No reply arrived for the final exchange.
        tail = sorted(self.b.glob("round-*"))[-1]
        (tail/"response.sse").unlink()
        self.interrupt(self.b)
        with patch.object(s, "validate", return_value={"rows": self.entries}):
            result = s.score(self.fixtures, self.root)
        self.assertEqual([r["status"] for r in result["attempts"]], ["verified","ungraded"])
        self.assertEqual(sum(g["ungraded"] for g in result["groups"]), 1)
        self.assertEqual(result["scheduled"], 320)
        self.assertEqual(result["missing"], 318)
        self.assertFalse(result["proposal_met"])
        affected, = [g for g in result["groups"] if g["ungraded"]]
        self.assertEqual(affected["pass_at_1"], affected["verified"]/20)
        self.assertFalse(affected["eligible"])

    def test_interruption_cannot_reuse_an_exchange(self):
        raw = self.b/"round-00"
        exchange = s.read(raw/"exchange.json")
        exchange["id"] = s.read(self.a/"round-00/exchange.json")["id"]
        put(raw, "exchange.json", exchange)
        self.interrupt(self.b)
        self.reject()

    def test_interruption_cannot_supply_a_successful_verdict(self):
        self.interrupt(self.b)
        verdict = s.read(self.b/"verdict.json")
        verdict["status"] = "verified"
        put(self.b,"verdict.json",verdict)
        seal(self.b)
        self.reject()

    def test_reused_exchange_id(self):
        raw = self.b/"round-00"
        exchange = s.read(raw/"exchange.json")
        exchange["id"] = s.read(self.a/"round-00/exchange.json")["id"]
        put(raw,"exchange.json",exchange)
        seal(self.b)
        self.reject()

    def test_reused_recording_id(self):
        old = s.read(self.a/"recording.json")["id"]
        for p in [self.b/"recording.json",self.b/"verdict.json",*self.b.glob("round-*/exchange.json")]:
            value = s.read(p)
            value["id" if p.name=="recording.json" else "recording"] = old
            put(p.parent,p.name,value)
        seal(self.b)
        self.reject()

    def test_renamed_copy_keeps_its_start_and_files(self):
        for name in ["recording.json", "round-00/exchange.json"]:
            item = self.b/name
            value = s.read(item)
            value["started_ns"] = s.read(self.a/name)["started_ns"]
            put(item.parent,item.name,value)
        seal(self.b)
        self.reject()

    def test_shared_raw_file(self):
        path = self.b/"round-00/request.json"
        path.unlink()
        path.hardlink_to(self.a/"round-00/request.json")
        self.reject()

    def test_raw_files_and_verdict_are_required_even_with_matching_hashes(self):
        for name in ["round-00/request.json","round-01/response.sse","verdict.json"]:
            with self.subTest(name=name):
                p = self.b/name
                saved = p.read_bytes()
                p.unlink()
                seal(self.b)
                self.reject()
                p.write_bytes(saved)
                seal(self.b)

    def test_missing_assignment(self):
        self.entries.append(next(s.schedule()))
        self.reject()

    def test_file_mismatch(self):
        with (self.b/"round-00/request.json").open("ab") as f:
            f.write(b" ")
        self.reject()

    def test_manifest_mismatch(self):
        with (self.b/"recording.json").open("ab") as f:
            f.write(b" ")
        self.reject()

    def test_wrong_slot_count(self):
        for slot in [None,2,True,"1"]:
            with self.subTest(slot=slot):
                value = self.profile.copy()
                if slot is None:
                    value.pop("slot")
                else:
                    value["slot"]=slot
                put(self.root,"profile.json",value)
                self.reject()

    def test_wrong_observed_slot(self):
        value = s.read(self.b/"recording.json")
        value["slot"]=2
        put(self.b,"recording.json",value)
        seal(self.b)
        self.reject()

    def test_failed_verdict_or_failed_check_blocks_success(self):
        for name,key,value in [("verdict.json","status","failed"),("checks.json","exit",1)]:
            with self.subTest(name=name):
                data = s.read(self.b/name)
                saved = (self.b/name).read_bytes()
                (data[0] if isinstance(data,list) else data)[key]=value
                put(self.b,name,data)
                seal(self.b)
                row = self.score()[1]
                self.assertEqual(row["status"],"failed")
                self.assertTrue(row["false_completion"])
                (self.b/name).write_bytes(saved)


    def test_summary_cannot_credit_a_missing_or_failed_verdict(self):
        for verdict in [None,"failed"]:
            rows = [dict(r, status="verified", costs=costs(), false_completion=False,
                         verdict="verified") for r in s.schedule()]
            if verdict:
                rows[0]["verdict"] = verdict
            else:
                del rows[0]["verdict"]
            with self.assertRaises(ValueError):
                s.summarize(rows)

    def test_missing_exchange_identity_or_time(self):
        for key in ("id", "started_ns"):
            raw = self.b/"round-00"
            previous = s.read(raw/"exchange.json")
            item = previous.copy()
            del item[key]
            put(raw, "exchange.json", item)
            seal(self.b)
            self.reject()
            put(raw, "exchange.json", previous)

    def test_equal_start_and_raw_exchange_with_distinct_ids(self):
        raw = self.b/"round-00"
        other = self.a/"round-00"
        value = s.read(other/"exchange.json")
        value["started_ns"] = s.read(raw/"exchange.json")["started_ns"]
        put(other,"exchange.json",value)
        seal(self.a)
        self.reject()
