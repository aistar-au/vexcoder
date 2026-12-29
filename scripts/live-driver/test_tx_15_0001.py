"""Script the two separate edits for task-edit/1/tx_15_0001, client 04180531.

Manifest 7a410b29ca21279145bb831cccc9016275bbc3d837cb2d21cf79f5912de559dc
"""
import os
from pathlib import Path
import tempfile
import unittest

import harness
import pilot
import scripted


class RemainingLine(unittest.TestCase):
    def test_tx_15_0001_exact_line_39_after_line_48(self):
        with tempfile.TemporaryDirectory() as room:
            out = Path(room)
            base = harness.base_repository(out, Path(__file__).resolve().parents[2], pilot.PIN)
            fixture = pilot.Fixture(base)
            lines = fixture.texts[pilot.FILE].splitlines()
            calls = [("read_file", dict(path=pilot.FILE, offset=39, limit=10))]
            for n in (48, 39):
                old = lines[n - 1]
                self.assertIn("had_end", old)
                calls.append(("edit_file", dict(path=pilot.FILE, old_str=old,
                                                 new_str=old.replace("had_end", "ended"))))
            for api in ("chat", "messages"):
                with self.subTest(api=api):
                    checked = out / (api + ".checked")
                    server = scripted.serve(api, calls, pilot.WINDOW)
                    try:
                        result = pilot.attempt(out, fixture, f"http://127.0.0.1:{server.server_port}",
                                               {"gated": os.environ["VEX_TEST_CLIENT"]}, api, 901,
                                               "gated", check=("touch", [str(checked)], 300),
                                               client_ends=True)
                    finally:
                        server.shutdown()
                        server.server_close()
                    self.assertNotIn("error", result, result.get("error"))
                    self.assertEqual(result["calls"], [call[0] for call in calls])
                    self.assertEqual(len(server.bodies), 3)
                    visible = pilot.tool_text(server.bodies[2])
                    self.assertIn("Updated snippet", visible)
                    notice = visible.rsplit("Updated snippet", 1)[1]
                    self.assertIn("39: " + lines[38], notice.splitlines())
                    self.assertNotIn("48:", notice)
                    self.assertTrue(checked.exists())
                    self.assertTrue(result["file_exact"] and result["finished_properly"])
                    self.assertEqual(result["requests_after_exact"], 0)
