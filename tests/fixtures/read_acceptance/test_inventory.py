"""Synthetic negative controls. No model, external archive or benchmark required."""
import json
from hashlib import sha256
from pathlib import Path
import tempfile
import unittest
import inventory as check


def events(end="completed"):
    signals = [dict(type="pulse_start"), dict(type="tool_call_started",tool_call_id="a"),
               dict(type="tool_call_completed",tool_call_id="a"), dict(type="pulse_end",status=end)]
    return [dict(task_id="t",pulse=1,seq=n,signal=s) for n,s in enumerate(signals,1)]


def put(folder,name,data):
    (folder/name).write_text(json.dumps(data))


def trial(root,row, *, scripted=False):
    kind,api,seed = row["kind"],row["protocol"],row["seed"]
    tag = f"{seed}-{kind}"
    folder=root/f"repeat-{row['repeat']}"/tag/f"{api}-{row['readers']}"/row["heat"]/tag/api
    row.update(host="one", profile_digest="b"*64, fixture_digest="a"*64, context=4096,
               preflight_fit=True, cpu_only=True, fulfilled=True, first_useful_seconds=0.2,
               submission_seconds=1.0/row["readers"], recovered_bytes=0, bytes_scanned=7,
               os_disk_reads=0, retained_bytes=7, least_available_bytes=5*1024**3,
               swap_delta_bytes=dict(into=0, out=0), peak_tree_rss_bytes=dict(server=1, vex=1),
               requests=dict(attempts=1, fresh_input=21, cache_read=0, output=1))
    if scripted:
        from samples import sample
        from corpus import SOURCE, FULL
        row["head"] = SOURCE if kind in FULL else "1"*40
        sample(folder, row)
        return folder
    turns = folder/"round-00"
    turns.mkdir(parents=True)
    put(turns,"request.json",dict(messages=[dict(role="user",content="check")]))
    (turns/"response.sse").write_bytes(b"recorded")
    put(turns,"counted.json",dict(input_tokens=21))
    end = "cancelled" if kind=="cancel" else "completed"
    (folder/"pulse.jsonl").write_text("".join(json.dumps(e)+"\n" for e in events(end)))
    (folder/"actual").write_bytes(b"readback")
    before=dict(head="a",index="b")
    put(folder,"task.json",dict(before=before))
    answers={"middle":"KX-4711-Q","compare":"10 20 470 10"}
    row.update(turns=1, request_bytes=(turns/"request.json").stat().st_size, calls=1)
    put(folder,"result.json",dict(row,grades=dict(exact=True),answer=answers.get(kind,"DONE"),
                                  after=dict(before,sha256=sha256(b"readback").hexdigest())))
    return folder


class Checks(unittest.TestCase):
    def test_inventory(self):
        rows=list(check.plan())
        self.assertEqual(len(check.index(rows,check.KEY)),240)
        with self.assertRaises(ValueError):
            check.index(rows+[rows[-1]],check.KEY)
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            put(root,"rows.json",rows[:-1])
            report=check.matrix(root)
            self.assertEqual(report["exclusions"]["missing row"],1)
            self.assertEqual(len(report["problems"]),240)
            self.assertFalse(any(pair["pairs"] for pair in report["provisional_pairs"]))

    def test_time_only_matching_pairs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            rows=[r for r in check.plan() if r["kind"]=="middle" and r["repeat"]==0
                  and r["protocol"]=="messages" and r["heat"]=="warm"]
            rows.sort(key=lambda r:r["readers"])
            folders=[trial(root,r,scripted=True) for r in rows]
            def pairs():
                put(root,"rows.json",rows)
                return [p["median_delta_s"] for p in check.matrix(root)["provisional_pairs"] if p["pairs"]]
            self.assertEqual(pairs(),[-0.5])
            for key,value in [("bytes_scanned",None),("seed",999),("host","other"),
                        ("os_disk_reads",None),("retained_bytes",67108865),("fulfilled",False),
                        ("submission_seconds",None),("preflight_fit",False),("context",8192),
                        ("false_success",True),("request_bytes",1),("cpu_only",False)]:
                previous=rows[0][key] if key in rows[0] else False
                rows[0][key]=value
                self.assertEqual(pairs(),[],key)
                rows[0][key]=previous
            (folders[0]/"actual").write_bytes(b"unexpected")
            self.assertEqual(pairs(),[])

    def test_cancel_does_not_excuse_an_unanswered_call(self):
        stream=events("cancelled")
        self.assertEqual(check.pulse(stream),"cancelled")
        stream.pop(2)
        stream[-1]["seq"]=3
        with self.assertRaisesRegex(ValueError,"unanswered"):
            check.pulse(stream)

    def test_measure_distinct_read_costs(self):
        data = [
            dict(event="submitted", ns=20, held=[], disk_bytes=100, scan_bytes=20),
            dict(event="useful", ns=55, held=[40, 50], disk_bytes=105, scan_bytes=300),
            dict(event="pulse_end", ns=90, held=[5], disk_bytes=105, scan_bytes=400),
        ]
        self.assertEqual(check.measure(data), dict(
            submission_seconds=7e-8, first_useful_seconds=3.5e-8, os_disk_reads=5,
            bytes_scanned=380, retained_bytes=90, recovered_bytes=None))
        data[1].update(held=None, disk_bytes=0)
        self.assertIsNone(check.measure(data)["retained_bytes"])
        self.assertIsNone(check.measure(data)["os_disk_reads"])
        with self.assertRaises(ValueError):
            check.measure(data[1:])

    def test_repairs_are_separate(self):
        rows=list(check.repairs())
        self.assertEqual(len(rows),24)
        for r in rows:
            r.update(binary_digest=r['revision']*8,profile_digest='a'*64,correct_renames=6,source="live",end="completed",complete_trace=True,exact=True,checks_passed=True)
        rows[0]["source"]="replay"
        rows[1]["end"]=None
        rows[2]["exact"]=False
        from samples import repair
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for row in rows[2:-1]:
                repair(root, row)
            report = check.coverage(rows[:-1], root)
            self.assertEqual([len(report[k]) for k in ("missing", "ungraded", "unsuccessful", "verified")],
                             [1, 2, 1, 20])
            rows[3]["correct_renames"] = 5
            self.assertEqual(len(check.coverage(rows, root)["unsuccessful"]), 2)
            with self.assertRaises(ValueError):
                check.coverage(rows+[rows[0]], root)


if __name__=="__main__":
    unittest.main()
