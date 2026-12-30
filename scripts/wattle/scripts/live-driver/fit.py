"""Prompt fit: the server counts the tokens of every recorded stage 0 request. It generates nothing."""
import json, urllib.request
import pilot as p
from harness import need

ROUTES = {"messages": "/v1/messages/count_tokens", "chat": "/v1/chat/completions/input_tokens"}


def check(out, url):
    files = sorted((out / "stage0").rglob("request.json"))
    need(files, "run stage0 first")
    top = {}
    for file in files:
        api = file.parents[2].name.split("-")[0]
        body = file.read_bytes()
        need(json.loads(body)["max_tokens"] == p.OUTPUT, "another output limit")
        with urllib.request.urlopen(urllib.request.Request(url + ROUTES[api], body, {"Content-Type": "application/json"}), timeout=60) as reply:
            top[api] = max(top.get(api, 0), json.loads(reply.read())["input_tokens"])
    for api, count in top.items():
        print(f"{api}: largest prompt {count} + {p.OUTPUT} = {count + p.OUTPUT} of {p.WINDOW}")
    fits = max(top.values()) + p.OUTPUT <= p.WINDOW
    print(len(files), "requests:", "all fit" if fits else "TOO LONG")
    return 0 if fits else 1
