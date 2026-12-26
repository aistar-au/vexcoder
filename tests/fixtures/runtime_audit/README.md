# PR #496 review receipts

[Design checklist](../../../TASKS/REF-02-runtime-implementation-checklist.md) · [Research, RFCs and pinned source](../../../TASKS/REF-02-runtime-direction-audit.md) · [ADR-055](../../../adr/ADR-055-runtime-result-ownership.md)

## 1. Review without a checkout

- [ ] Compare [the observed assertions](results.txt) with the [main](main.patch) and [combined](combined.patch) test patches. Both patches use the same six checks. The request counter wraps the existing fixture at different locations.
- [ ] Open [the schema comparison](compare_schemas.py) and [its output](schemas.txt). Check the optional approval field against both strict schemas.
- [ ] Inspect [the snapshot](inventory.json) for the 25 issues, five candidate diffs, 62 job URLs and ten required checks. The #496 jobs cover [the checklist revision](https://github.com/aistar-au/vexcoder/commit/e2db124bbc6275c200ea23ad6210c6927107904d). Use [the Checks tab](https://github.com/aistar-au/vexcoder/pull/496/checks) for the current PR head.
- [ ] Download [the full local logs](logs.zip) and compare [SHA-256 checksums](SHA256SUMS). The archive contains only text. Workstation paths and the hosted account name are replaced. Color codes and trailing whitespace are stripped.

| Plan step | Probe in both patches | Main | Combined #490–#494 | Acceptance still needed |
| --- | --- | --- | --- | --- |
| 2 | [result](combined.patch#L96-L140) | 2 entries | 2 entries | One document entry per completion. Count tool effects separately. |
| 2 | [ledger](combined.patch#L143-L167) | File changed | File changed | B must supply its own read. The probe interleaves two operators in one process. |
| 3 | [order](combined.patch#L55-L73) | Pulse 2 rejected | Pulse 2 rejected | Accept the second pulse from the same normalizer. |
| 4 | [requests](combined.patch#L8-L26) | 1 POST, API only | 2 POSTs, API and batch | Use one capture for three views. Neither fixture covers the TUI. |
| 5 | [resume](combined.patch#L38-L52) | Completed | Completed | Restore the cancelled pulse. Task status already stays cancelled. |
| 6 | [format](combined.patch#L76-L88) | Rust rejects | Rust rejects | The Python configuration accepted the same malformed date. |

## 2. Verify the revisions

| PR | Pinned comparison | Files | Hosted result at that head |
| --- | --- | ---: | --- |
| [#490](https://github.com/aistar-au/vexcoder/pull/490) | [0b43a89f…b306b044](https://github.com/aistar-au/vexcoder/compare/0b43a89fb604ffddbc7fa9fc10e69b5102245383...b306b044f4f43d5282f685cd3f582a1523497ee8) | 7 | 10 passed |
| [#491](https://github.com/aistar-au/vexcoder/pull/491) | [0b43a89f…a009b876](https://github.com/aistar-au/vexcoder/compare/0b43a89fb604ffddbc7fa9fc10e69b5102245383...a009b8764a8a01f1e511b83cacaf7a6235714fdd) | 2 | 10 passed |
| [#492](https://github.com/aistar-au/vexcoder/pull/492) | [0b43a89f…6d861898](https://github.com/aistar-au/vexcoder/compare/0b43a89fb604ffddbc7fa9fc10e69b5102245383...6d8618981ec37544873bf753089c49143fcfd9fc) | 8 | 10 passed |
| [#493](https://github.com/aistar-au/vexcoder/pull/493) | [0b43a89f…57bb514e](https://github.com/aistar-au/vexcoder/compare/0b43a89fb604ffddbc7fa9fc10e69b5102245383...57bb514eaa8082db57e4f6e7d466f9d84d2aa36a) | 29 | [windows-test](https://github.com/aistar-au/vexcoder/actions/runs/48962035860/job/150593234845) failed |
| [#494](https://github.com/aistar-au/vexcoder/pull/494) | [1882d12c…b7e064fb](https://github.com/aistar-au/vexcoder/compare/1882d12cf531dece2f10419f690a72bae4ca9567...b7e064fbbc2f69955452a7251d1be09372cd609a) | 8 | [arch-check](https://github.com/aistar-au/vexcoder/actions/runs/48961319290/job/150590953847) failed |

- [ ] Verify the [common ancestor](https://github.com/aistar-au/vexcoder/commit/1882d12cf531dece2f10419f690a72bae4ca9567) of #493 and #494. Inspect `review/merge-preview.log` for the map conflict.
- [ ] Inspect [the reconstruction script](reproduce.sh). It applies five diffs to [main at 0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383) in table order, excluding only the generated path map. Require tree `772d6481e821ce7b608024520f2a964f71d930e0` before adding probes.
- [ ] Check `review/fresh.log` for the 943 existing tests in each runner, both schema runs and the [headless control](headless.py). These are local runs on a synthetic tree. No hosted job ran the combined tree.
- [ ] Compare `review/main.log` and `review/combined.log` with `original/main.log` and `original/audit.log`. Each Cargo probe run exits 101. The wrapper succeeds only after checking the six named outcomes and assertion details in both runs.
- [ ] Check `plan/gate-checklist.log` for one handle warning, then `plan/recheck-leak.log` and `plan/push-checklist.log` for the clean reruns. The remaining `plan/` logs cover the two documentation revisions. `original/` holds the first audit runs.

## 3. Reproduce from the remote

- [ ] Use a fresh directory, Git, Bash, Rust, Nextest and Python with venv. The verification host used macOS arm64, Rust 1.93.1, Nextest 0.9.132 and Python 3.15.3. Use a disposable account or sandbox with loopback access and no live credentials.
- [ ] Fetch the PR and its historical inputs. Substitute the exact receipts commit from the PR body for `FETCH_HEAD` in the switch command to review a previous revision.

```bash
git init runtime-review
cd runtime-review
git remote add origin https://github.com/aistar-au/vexcoder.git
git fetch --no-tags origin refs/pull/496/head
git switch -c work/vexcoder-review-496 FETCH_HEAD
git fetch --no-tags origin \
  b306b044f4f43d5282f685cd3f582a1523497ee8 \
  a009b8764a8a01f1e511b83cacaf7a6235714fdd \
  6d8618981ec37544873bf753089c49143fcfd9fc \
  57bb514eaa8082db57e4f6e7d466f9d84d2aa36a \
  b7e064fbbc2f69955452a7251d1be09372cd609a
receipts=tests/fixtures/runtime_audit
(cd "$receipts" && shasum -a 256 -c SHA256SUMS)
```

- [ ] Inspect the scripts before running them. Use `sha256sum -c SHA256SUMS` on systems without `shasum`. The full run builds the pinned sources, tests them, starts local fixtures and applies patches only to copies under `target/`. Omit `--full` for the schema comparison and six probes alone.

```bash
python3 -m venv target/validator
. target/validator/bin/activate
python3 -m pip install 'jsonschema==4.25.1'
bash "$receipts/reproduce.sh" --full
```

## 4. Keep open decisions separate

- [ ] Require evidence for replay side effects, real process isolation, crash recovery, credential separation and physical scrollback before accepting steps 3–9.
- [ ] Repeat the final checks for the actual integration head. Mark a checklist item complete only against a matching receipt.
