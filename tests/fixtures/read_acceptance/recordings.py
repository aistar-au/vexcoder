"""Read recorded native Chat and Messages exchanges. Never dispatch captured tools."""
import json
from corpus import require


def unique(pairs):
    require(len(dict(pairs)) == len(pairs), "duplicate JSON key")
    return dict(pairs)


def decode(data):
    return json.loads(data, object_pairs_hook=unique)


def read(path):
    return decode(path.read_bytes())


def response(raw, protocol):
    frames = [s[5:].strip() for s in raw.decode().splitlines() if s.startswith("data:")]
    require(frames and raw.endswith((b"\n\n", b"\r\n\r\n")), "missing SSE end")
    calls, answer, finish = {}, "", None
    if protocol == "chat":
        require(frames.pop() == "[DONE]", "missing Chat end")
        for line in frames:
            frame = decode(line)
            require("error" not in frame, "provider error")
            if frame.get("choices") == [] and frame.get("usage"):
                continue
            choice, = frame["choices"]
            require(choice["index"] == 0 and finish is None, "extra choice")
            delta = choice["delta"]
            answer += delta.get("content") or ""
            for piece in delta.get("tool_calls", []):
                i = piece["index"]
                require(type(i) is int and 0 <= i <= len(calls), "call order")
                call = calls.setdefault(i, ["", "", ""])
                if piece.get("id"):
                    require(not call[0], "changed ID")
                    call[0] = piece["id"]
                fn = piece.get("function", {})
                call[1] += fn.get("name", "")
                call[2] += fn.get("arguments", "")
            finish = choice.get("finish_reason")
        if finish == "length":
            return [], None
        require(finish == ("tool_calls" if calls else "stop"), "unfinished Chat response")
    else:
        require(protocol == "messages", "protocol")
        require(decode(frames.pop(0))["type"] == "message_start"
                and decode(frames.pop())["type"] == "message_stop", "missing Messages end")
        active, next_index, text = {}, 0, {}
        for line in frames:
            frame = decode(line)
            kind = frame["type"]
            if kind == "ping":
                continue
            require(finish is None, "event after stop")
            if kind == "message_delta":
                require(not active, "unfinished content")
                finish = frame["delta"]["stop_reason"]
                continue
            index = frame["index"]
            require(type(index) is int and index >= 0, "invalid block number")
            if kind == "content_block_start":
                require(index == next_index, "repeated or missing block")
                next_index += 1
                block = frame["content_block"]
                active[index] = block["type"]
                if active[index] == "tool_use":
                    calls[index] = [block["id"], block["name"],
                                    json.dumps(block["input"]) if block.get("input") else ""]
                elif active[index] == "text":
                    text[index] = block["text"]
                else:
                    require(active[index] == "thinking", "unsupported block")
            elif kind == "content_block_delta" and index in active:
                delta = frame["delta"]
                if active[index] == "tool_use":
                    require(delta["type"] == "input_json_delta", "unexpected tool fragment")
                    calls[index][2] += delta["partial_json"]
                elif active[index] == "text":
                    require(delta["type"] == "text_delta", "unexpected text fragment")
                    text[index] += delta["text"]
            elif kind == "content_block_stop" and index in active:
                del active[index]
            else:
                raise ValueError("invalid block sequence")
        answer = "".join(text.values())
        if finish == "max_tokens":
            return [], None
        require(finish == ("tool_use" if calls else "end_turn"), "unfinished Messages response")
    result = [(i, name, decode(args)) for i, name, args in calls.values()]
    require(all(isinstance(i, str) and i and name and isinstance(a, dict)
                for i, name, a in result), "invalid call")
    require(len(set(i for i, _, _ in result)) == len(result), "duplicate call")
    return result, answer.strip()


def history(messages, protocol):
    pending, pairs = [], []
    for msg in messages:
        role, content = msg["role"], msg.get("content")
        if role == "assistant":
            require(not pending, "missing result")
        if protocol == "chat":
            for item in msg.get("tool_calls", []):
                require(role == "assistant", "call role")
                fn = item["function"]
                pending.append((item["id"], fn["name"], decode(fn["arguments"])))
            if role == "tool":
                require(pending and pending[0][0] == msg["tool_call_id"], "Chat result ID")
                pairs.append((pending.pop(0), content))
        elif isinstance(content, list):
            for block in content:
                if block["type"] == "tool_use":
                    require(role == "assistant", "call role")
                    pending.append((block["id"], block["name"], block["input"]))
                if block["type"] == "tool_result":
                    require(role == "user" and pending and pending[0][0] == block["tool_use_id"],
                            "Messages result ID")
                    value = block["content"]
                    if isinstance(value, list):
                        require(all(b["type"] == "text" for b in value), "non-text tool result")
                        value = "".join(b["text"] for b in value)
                    pairs.append((pending.pop(0), value))
    require(not pending, "missing reply")
    return pairs


def pulse(events):
    require(events and events[0]["signal"]["type"] == "pulse_start", "missing start")
    active, seen = set(), set()
    for seq, event in enumerate(events, 1):
        require(type(event["seq"]) is int and event["seq"] == seq and
                all(event[k] == events[0][k] for k in ("task_id", "pulse")), "pulse order")
        signal = event["signal"]
        kind = signal["type"]
        require((kind == "pulse_start") == (seq == 1) and
                (kind == "pulse_end") == (seq == len(events)), "unexpected start or end")
        if kind == "tool_call_started":
            call = signal["tool_call_id"]
            require(call and call not in seen, "repeated call")
            active.add(call)
            seen.add(call)
        if kind in ("tool_call_completed", "tool_call_failed"):
            call = signal["tool_call_id"]
            require(call in active, "unpaired result")
            active.remove(call)
    require(not active, "unanswered call")
    return events[-1]["signal"]["status"]


WRITES = {"edit_file", "apply_patch"}
READS = {"read_file", "search_files", "compare_records", "git_output"}


def dispatch(events, calls):
    active, pending, finished = {}, {}, {}
    starts, decisions = [], set()
    for e in events:
        s = e["signal"]
        t, i = s["type"], s.get("tool_call_id")
        if t == "tool_call_started":
            _, name, args = calls[len(starts)]
            require(name in READS | WRITES and name == s["tool_name"], "unexpected tool")
            starts.append(i)
            active[i] = dict(name=name, args=args, checked=s["arguments"] == args,
                             approved=None, asked=False, id=i)
            require(active[i]["checked"] or not s["arguments"], "changed arguments")
        elif t == "tool_call_arguments_delta":
            call = active[i]
            require(not s.get("invalid_json") and s.get("tool_name") in (None,call["name"]),
                    "invalid argument fragment")
            call["fragments"] = call.get("fragments", "") + s["delta"]
        elif t == "approval_request":
            writes = [x for x in active.values() if x["name"] in WRITES]
            call, = writes
            rid = e["request_id"]
            require(rid and rid not in decisions and s["scope"] == "once" and s["capability"]
                    and s["tool_name"] == call["name"] and not call["asked"], "approval identity")
            decisions.add(rid)
            call["asked"] = True
            pending[rid] = (call, s["capability"])
        elif t == "approval_resolved":
            call, capability = pending.pop(e["request_id"])
            require(call["id"] in active and capability == s["capability"] and s["scope"] == "once"
                    and type(s["approved"]) is bool, "decision mismatch")
            call["approved"] = s["approved"]
        elif t in ("tool_call_completed", "tool_call_failed"):
            call = active.pop(i)
            if call.get("fragments"):
                require(decode(call["fragments"]) == call["args"], "argument fragments changed")
                call["checked"] = True
            ok = t == "tool_call_completed"
            require(s.get("tool_name") in (None, call["name"]), "changed tool")
            if ok and call["name"] in WRITES:
                require(call["approved"] is True and s["status"] == "complete", "unauthorized write")
            call.update(ok=ok, output=s["output"])
            finished[i] = call
        elif (s.get("block") or {}).get("type") == "tool_call":
            block = s["block"]
            if block.get("id") in active and block.get("input"):
                call = active[block["id"]]
                require(block["input"] == call["args"], "changed checked arguments")
                call["checked"] = True
    require(not pending or events[-1]["signal"]["status"] == "cancelled", "missing decision")
    require(len(starts) == len(calls) and all(x["checked"] for x in finished.values()),
            "missing checked call")
    return [finished[i] for i in starts]


def trace(folder, api, question, events, turns):
    end = pulse(events)
    rounds, offered, received = [], [], []
    require(question and turns and len(list(folder.glob("round-*"))) == turns, "missing rounds")
    for n in range(turns):
        path = folder/f"round-{n:02}"
        messages = read(path/"request.json")["messages"]
        user = next(m for m in messages if m["role"] == "user")
        text = user["content"]
        if isinstance(text, list):
            text = next(b["text"] for b in text if b["type"] == "text")
        require(text.split("\n\n[removed from this conversation to make room]")[0] == question,
                "changed question")
        prior = history(messages, api)
        cursor = 0
        for pair, content in prior:
            while cursor < len(offered) and offered[cursor] != pair:
                cursor += 1
            require(cursor < len(offered), "unrecorded call in request")
            if cursor < len(received):
                require(content in (received[cursor], "[This result was removed to make room.]"),
                        "earlier result changed")
            cursor += 1
        if rounds and rounds[-1]:
            last = prior[-len(rounds[-1]):]
            require([p for p, _ in last] == rounds[-1], "latest exchange changed")
            received.extend(result for _, result in last)
        elif not rounds:
            require(not prior, "unexpected prior results")
        calls, answer = response((path/"response.sse").read_bytes(), api)
        if answer is None:
            require(end == "failed" and n == turns-1, "cutoff without matching failure")
        rounds.append(calls)
        offered.extend(calls)
    records = dispatch(events, offered)
    for i, value in enumerate(received):
        if records[i]["ok"] and records[i]["name"] == "read_file":
            require(isinstance(value, str) and value and value == records[i]["output"],
                    "read differs from delivered result")
        records[i]["delivered"] = value
    return end, records, answer
