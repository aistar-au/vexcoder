"""Fold an offline series of monotonic samples into supplementary #500 fields."""


def total(sample, name):
    values = sample.get(name)
    if not isinstance(values, list) or not all(type(x) is int and x >= 0 for x in values):
        return None
    return sum(values)


def difference(series):
    if any(type(x) is not int or x < 0 for x in series):
        return None
    if any(b < a for a, b in zip(series, series[1:])):
        return None
    return series[-1] - series[0]


def measure(samples):
    """Include both boundaries and every change in retained allocation."""
    times = [s["ns"] for s in samples]
    if (len(times) < 2 or any(type(t) is not int for t in times)
            or any(b < a for a, b in zip(times, times[1:]))
            or times[0] >= times[-1]):
        raise ValueError("invalid interval")
    interval = [s.get("event") for s in samples]
    if (interval[0] != "submitted" or interval[-1] != "pulse_end"
            or interval.count("submitted") != 1 or interval.count("pulse_end") != 1):
        raise ValueError("missing or repeated boundary")
    useful = next(((t - times[0]) / 1e9 for t, event in zip(times, interval)
                   if event == "useful"), None)
    held = [total(s, "held") for s in samples]
    return dict(
        submission_seconds=(times[-1] - times[0]) / 1e9,
        first_useful_seconds=useful,
        os_disk_reads=difference([s.get("disk_bytes") for s in samples]),
        bytes_scanned=difference([s.get("scan_bytes") for s in samples]),
        retained_bytes=None if None in held else max(held),
        recovered_bytes=difference([s.get("recovered_bytes") for s in samples]),
    )
