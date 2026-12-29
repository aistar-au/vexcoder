"""The Messages API can carry a tool result as a list of text blocks."""
from pathlib import Path
import tempfile
import unittest

import inventory
from samples import put
from test_inventory import trial


class Blocks(unittest.TestCase):
    def test_messages_result_blocks_keep_the_delivered_bytes(self):
        row = next(r for r in inventory.plan()
                   if r["kind"] == "rust" and r["protocol"] == "messages")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            folder = trial(root, row, scripted=True)
            for i in range(1, row["turns"]):
                path = folder/f"round-{i:02}"/"request.json"
                body = inventory.read(path)
                result = body["messages"][2]["content"][0]
                value = result["content"]
                result["content"] = [dict(type="text", text=v) for v in (value[:10], value[10:])]
                size = path.stat().st_size
                put(path.parent, path.name, body)
                row["request_bytes"] += path.stat().st_size-size
            saved = inventory.read(folder/"result.json")
            saved.update(request_bytes=row["request_bytes"])
            put(folder, "result.json", saved)
            self.assertIsNone(inventory.inspect(root, row))
            result["content"][1]["text"] = "changed"
            put(path.parent, path.name, body)
            with self.assertRaisesRegex(ValueError, "earlier result changed"):
                inventory.inspect(root, row)
