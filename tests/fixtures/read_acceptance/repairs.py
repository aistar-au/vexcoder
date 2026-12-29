"""Minimum independent #502 coverage for the chosen comparison. No inference."""
from itertools import product
from corpus import workload
from effects import verify_case

APIS = ("messages", "chat")
CASES = ("long-901", "long-902", "carriage", "boundary", "range", "last_line")
REVISIONS = ("7477698c", "461f4742")
LOCKED = dict(
    context=8192, readers=1, rounds=40, cpu_only=True, cache_reuse=0, cache_ram=0,
    project="598c993d7ee284a7f7657373e6cd47e6f923f2ff",
    fixture_digest="84cf9238ec45f274893bb3ebeb5965fbc660ceb001653145ba447c2edc3ce5cd",
    model_digest="7add73b0607b498f79157a5f4e4ccddc14ad7afd61d76655e064e1e92476267e",
    archive_digest="5a2884a924aa52d8d1bb23619adf88f8b180c8d55a1cf9de5e808c70b3dce10a",
)


def repairs():
    for case, protocol, revision in product(CASES, APIS, REVISIONS):
        yield dict(case=case, protocol=protocol, revision=revision, **LOCKED)


def digest(value):
    return (isinstance(value, str) and len(value) == 64
            and all(c in "0123456789abcdef" for c in value))


def coverage(rows, root):
    observations = []
    def key(row):
        return tuple(row[k] for k in ("case", "protocol", "revision"))

    want = {key(r) for r in repairs()}
    got = {key(r): r for r in rows}
    if len(got) != len(rows) or got.keys() - want:
        raise ValueError("repeated or unexpected repair rows")
    missing, ungraded, wrong, correct = [], [], [], []
    builds, profiles = {}, set()
    for k in sorted(want):
        r = got.get(k)
        if not r:
            missing.append(k)
            continue
        build = r.get("binary_digest")
        profile = r.get("profile_digest")
        if (any(r.get(n) != v or type(r[n]) is not type(v) for n, v in LOCKED.items())
                or r.get("source") != "live" or r.get("complete_trace") is not True
                or r.get("end") not in ("completed", "failed", "cancelled")
                or not digest(build) or not digest(profile)
                or type(r.get("exact")) is not bool or type(r.get("checks_passed")) is not bool):
            ungraded.append(k)
            continue
        profiles.add(profile)
        if builds.setdefault(r["revision"], build) != build or len(profiles) > 1:
            raise ValueError("mixed builds or comparison profiles")
        case, api, revision = k
        name = case.split("-")[0]
        try:
            facts = verify_case(root/case/api/revision, api, name, workload(name), r["turns"])
        except (ValueError, TypeError, KeyError, OSError, IndexError, AttributeError, StopIteration) as exc:
            ungraded.append(k)
            observations.append(dict(key=k, reason=str(exc)))
            continue
        observations.append(dict(key=k, **facts))
        if (facts["verified"] and r["exact"] and r["end"] == "completed" and r["checks_passed"]
                and (not r["case"].startswith("long-") or r.get("correct_renames") == 6)):
            correct.append(k)
        else:
            wrong.append(k)
    if len(set(builds.values())) != len(builds):
        raise ValueError("comparison builds are identical")
    return dict(missing=missing, ungraded=ungraded, unsuccessful=wrong, verified=correct,
                observations=observations)
