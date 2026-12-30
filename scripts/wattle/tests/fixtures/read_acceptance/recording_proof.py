"""Check the identity and integrity of each recording before grading any attempt."""
from corpus import digest, require
from recordings import decode, read, response

VERDICTS = ("verified", "failed", "unverified", "cancelled", "limit")


def one_slot(record):
    count = record.get("slot")
    require(type(count) is int and count == 1, "expected one recorded server slot")


def identifier(record):
    key = record["id"]
    require(isinstance(key, str) and key.strip() and key == key.strip(), "missing capture ID")
    return key


def start(record):
    value = record["started_ns"]
    require(type(value) is int and value > 0, "missing recording start")
    return value


def remember(seen, key):
    require(key not in seen, "reused recording or exchange")
    seen.add(key)


def files(folder):
    result = {}
    require(folder.is_dir() and not folder.is_symlink(), "missing or linked recording")
    for path in folder.rglob("*"):
        require(not path.is_symlink(), "linked recording file")
        if path.is_dir():
            continue
        require(path.is_file(), "invalid recording file")
        name = path.relative_to(folder).as_posix()
        if name not in ("attempt.json", "recording.json"):
            result[name] = digest(path.read_bytes())
    return result


def exchange(folder, index, recording, api, hashes, seen, partial=False):
    path = folder/f"round-{index:02}"
    item = read(path/"exchange.json")
    require(item["recording"] == recording and type(item["ordinal"]) is int
            and item["ordinal"] == index, "exchange belongs to another recording or round")
    remember(seen, ("exchange", identifier(item)))
    raw = []
    for name in ("request.json", "response.sse"):
        file = path/name
        if partial and not file.exists():
            continue
        info = file.stat()
        require(partial or info.st_size > 0, "empty exchange")
        remember(seen, ("file", info.st_dev, info.st_ino))
        raw.append(hashes[file.relative_to(folder).as_posix()])
    # Independent captures can have identical payloads, even on the request side.
    when = start(item)
    remember(seen, ("exchange bytes", when, *raw))
    if partial:
        return when, tuple(raw)
    messages = read(path/"request.json")["messages"]
    require(isinstance(messages, list) and messages, "missing request messages")
    response((path/"response.sse").read_bytes(), api)
    return when, tuple(raw)


def recording(folder, entry, frozen, profile, seen):
    hashes = files(folder)
    run = read(folder/"attempt.json")
    require(run["assignment"] == entry and run["profile"] == profile
            and run["build"] == frozen[entry["arm"]], "run differs from profile")
    require(run["source"] in ("live", "interrupted"), "expected a live recording or an interruption")
    manifest = folder/"recording.json"
    require(run["manifest_sha256"] == digest(manifest.read_bytes()), "recording digest mismatch")
    record = read(manifest)
    require(record["files"] == hashes, "recorded file digest or inventory mismatch")
    require(record["profile"] == profile and record["build"] == run["build"]
            and record["assignment"] == entry["id"], "recording assignment mismatch")
    one_slot(record)
    key = identifier(record)
    remember(seen, ("recording", key))
    verdict = read(folder/"verdict.json")
    require(verdict["recording"] == key and verdict["assignment"] == entry["id"]
            and verdict["status"] in VERDICTS,
            "missing or unrelated verdict")
    stopped = run["source"] == "interrupted"
    count = len(list(folder.glob("round-*")))
    if stopped:
        require(run["complete"] is False and verdict["status"] == "cancelled"
                and run["costs"] == {} and isinstance(run.get("reason"), str)
                and run["reason"].strip(), "invalid interruption")
        turns = count
    else:
        turns = run["costs"]["turns"]
        require(type(turns) is int and turns > 0 and count == turns, "wrong number of exchanges")
    when = start(record)
    previous = when
    raw = []
    for index in range(turns):
        partial = stopped and index == turns - 1
        if partial and not any((folder/f"round-{index:02}").iterdir()):
            break
        instant, pair = exchange(folder, index, key, entry["protocol"], hashes, seen, partial)
        require(instant >= previous, "exchange out of order")
        previous = instant
        raw.append(pair)
    remember(seen, ("recording bytes", when, tuple(raw)))
    return run, verdict["status"]


def profiles(root):
    """Index exact profile bytes once, independently of the result rows."""
    single, directory = root/"profile.json", root/"profiles"
    require(not (single.exists() and directory.exists()), "ambiguous profile layout")
    paths = [single] if single.exists() else sorted(directory.glob("*.json"))
    require(paths and not directory.is_symlink(), "missing frozen profiles")
    hosts, settings = set(), {}
    for path in paths:
        require(path.is_file() and not path.is_symlink(), "invalid profile file")
        raw = path.read_bytes()
        value = decode(raw)
        host = value.get("host")
        require(isinstance(host, str) and host and host.strip() == host and host not in hosts,
                "missing or duplicate host")
        hosts.add(host)
        settings[digest(raw)] = value
    return settings


def inspect_recordings(archive, entries, settings):
    seen, checked, pairs = set(), {}, {}
    for entry in entries:
        key = entry["id"]
        try:
            profile = read(archive/key/"attempt.json")["profile"]
            require(profile in settings, "unknown profile")
            require(pairs.setdefault(entry["pair"], profile) == profile, "split pair")
            checked[key] = recording(archive/key, entry, settings[profile], profile, seen)
        except (KeyError, OSError, ValueError, TypeError, IndexError, AttributeError) as error:
            raise ValueError(f"Invalid evidence for {key} ({error})") from error
    return checked
