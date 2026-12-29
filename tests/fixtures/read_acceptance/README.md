# Offline checks for #500 and #502

Run from this folder with Python 3.10 or newer. The scripts read local files
only. A zero exit means the inventory checks passed. Review the source files,
the recorded responses and all permissions independently before grading.

```sh
python3 -B -m unittest
python3 -B inventory.py 500
python3 -B inventory.py 502
```

## #500

Supply a directory as the second argument to inspect a copy of a matrix
archive in the layout of `matrix.py` at `98ab5560`. Keep the original intact.
The 240 rows in `rows.json` need host, profile_digest (common build and
settings), fixture_digest, context, cpu_only and preflight_fit. Use the same
host and comparison settings for both reader counts. The profile digest
excludes reader count and cache state. Record cache state for the server.
The operating system may retain file data across both runs.

For each trial, supply submission_seconds, first_useful_seconds, bytes_scanned,
os_disk_reads (bytes), retained_bytes and recovered_bytes. Alternatively,
provide a trial-local `samples.json` array for these fields. Use increasing
monotonic ns, cumulative scan_bytes, disk_bytes and recovered_bytes, and held
as an array of simultaneous allocation sizes in bytes. Include every allocation
change. Set event to submitted at submission, useful at the first useful result,
and pulse_end on receipt of the end. Unknown counters stay null. See
`test_measure_distinct_read_costs` for an example. No sampler is installed here.

Keep task.json, result.json, actual, pulse.jsonl and each round-NN directory
with request.json, response.sse and counted.json. Also retain new.json for
compare. The frozen workloads distinguish full project and fresh fixture
repositories. The checker reconstructs expected bytes from local Git objects,
parses native streamed calls, and compares approvals, results and rereads.
Unsupported exchanges, including missing checked arguments, cannot supply
timings. The scripted examples in samples.py exercise the checker only.
Keep the original memory, swap and request data. Timing pairs are provisional.
Check the manifest, raw calls, delivered results and expected bytes independently.
Never infer a speed improvement from incomplete rows or pooled profiles.

## #502

Supply a JSON array file as the second argument. The printed plan lists the
minimum 24 cells for this comparison. Keep repetitions in separate files.
Add source, binary_digest, profile_digest, complete_trace, end, exact and
checks_passed. Use the same profile digest across both builds. Include the
host, server, template, settings and tools in it. Record correct_renames for
both long cases. Mark a harness interruption as incomplete. Historical replays
and stage 3 comparisons cannot fill these cells.

For each row include turns and a directory beside the array file named
`<case>/<protocol>/<revision>/`. Include the same pulse and round files as
#500, whole files under before/ and after/ at their original relative paths,
`state.json` with before and after head, index, modes and unrelated_digest,
and `checks.json` containing test, count and exit per required suite. Use
scan, pages and patch for long and the full test name from each repair prompt.
The offline checks compare all three files against the historical source,
bind native calls to decisions, and keep observed claims and reads separate.
Missing evidence stays ungraded. Host provenance, the complete repository
inventory and the origin of the check results require separate review. The tracked
Messages fixtures in `../runtime_contract/ingress` exercise historical behavior.
Run `cargo nextest run --locked --lib -E 'test(/server::tests::repairs::/)'`
to replay them locally.

For a distributed comparison, freeze `profiles/<host>.json` beside the row
file before collecting evidence. Each profile includes `host`, the settings
above and a `builds` object mapping both revision IDs to their binary SHA-256
values. Require `template`, `sampling` and `backend` in every explicit profile.
Only `host`, `cpu`, `gpu` and `memory_bytes` may vary. Both binary digests
and every other setting must match across the 24 cells.
Give every row that host name and the digest of the exact profile
bytes. Both revisions of each case and protocol run on that host. Compare
elapsed times only within the same profile. Older single-host archives
without host labels retain the single-digest check.
