"""Collect the exact first request for every cell using a scripted reply."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import sys
import real_edits as edits
import scripted_model


def need_for_results(window, output):
    margin = window // 16
    budget = window - output - margin
    result = min(2048, max(256, budget // 8))
    return margin + output + 2 * result


def capture(out):
    out.mkdir()
    base = edits.prepare(out)
    tasks = edits.tasks(base)

    def cell(key):
        window, registry, kind, api = key
        task = tasks[kind]
        folder = out / str(window) / registry
        config = dict(VEX_TOOLS=registry, VEX_READ_WORKERS="1", VEX_CONTEXT_TOKENS=str(window),
                      VEX_MAX_TOKENS=str(window // 8))
        with scripted_model.served(edits, kind, task, task[2], "lazy") as url:
            row = edits.trial(folder, base, url, kind, task, api, config)
        case = folder / f"{task[0]}-{kind}" / api
        paths = sorted(case.glob("round-*/request.json"))
        if not paths:
            return dict(key=key, refused=True, reason=row.get("error") or row.get("end"))
        body = json.loads(paths[0].read_bytes())
        return dict(key=key, path=str(paths[0].relative_to(out)), output=body["max_tokens"],
                    tools=len(body["tools"]))

    keys = [(w, r, k, a) for w in (4096,8192) for r in ("targeted","full")
            for k in tasks for a in edits.ENDPOINTS]
    with ThreadPoolExecutor(3) as pool:
        captures = list(pool.map(cell, keys))
    edits.put(out / "captures.json", captures)
    print("captures", len(captures), "refused before transmission", sum("path" not in c for c in captures))


if __name__ == "__main__":
    capture(Path(sys.argv[1]).resolve())
