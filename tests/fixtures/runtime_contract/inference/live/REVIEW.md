# How to check the recorded runs

A coding task was given to the 3-bit coder on 4 processor cores, with 16 GB of memory, a window of 8,192 tokens and no internet. Each record holds every request to the model, every streamed answer, every event of the local API and the files before and after. No model is needed to judge them again.

## Without a model, about one minute

Python 3 with the package `jsonschema`.

```bash
git clone https://github.com/aistar-au/vexcoder && cd vexcoder
git checkout REVISION_OF_THIS_FILE
git worktree add ../machine-3 40d5d90e8308588e354f64975ff6dfa45dc6d8ea
git worktree add ../integrated-3 6ff29f9
R=tests/fixtures/runtime_contract/inference/live
$R/review.sh /tmp/review $R/results/cf25281 $R/results/3d71415 $R/results/3d71415/pairs-12 \
  $R/results/3d71415/pairs-24 $R/results/3d71415/rounds-24 $R/results/3d71415/again \
  $R/results/137ddd1 $R/results/4d784a3 $R/results/99e0caf $R/results/88105d6 $R/results/ee695a9-l4 ../integrated-3/$R/results/99e0caf-machine-3 \
  ../machine-3/$R/results/3d71415-machine-3 ../machine-3/$R/results/3d71415-rounds-24-machine-3
```

It compares the SHA-256 sums and judges each run again. **Failed runs are part of the result:** the column `causes` names why.

The second judge is written in Rust and shares no code with the first one. It says whether its verdicts are the published ones.

```bash
for name in cf25281 3d71415 3d71415-pairs-12 3d71415-pairs-24 3d71415-rounds-24 3d71415-again \
  137ddd1 4d784a3 99e0caf 88105d6 ee695a9-l4 99e0caf-machine-3 \
  3d71415-machine-3 3d71415-rounds-24-machine-3; do
  VEX_LIVE_RESULTS=/tmp/review/$name/flat cargo test --quiet --test runtime_integration every_record_has
done
```

## What should come out

| Program | Limit | Passed | Failed |
| --- | --- | --- | --- |
| `cf25281`, before the corrections | 12 rounds | 7 of 15 | `fix` and `correct`, all 8 |
| `3d71415`, corrected | 12 rounds | 68 of 73 | `fix` 3 messages-v1, `survey` 3 and 5 on both protocols |
| `3d71415`, the five failed runs again | 24 rounds | 5 of 5 | none |
| `137ddd1`, with the canonical runtime API | 12 rounds | 16 of 16 | none |
| `4d784a3`, with the correction of the cut call | 12 rounds | 21 of 21 | none |
| `99e0caf`, with the default of 24 | 24 rounds | 23 of 24 | `cut` 1 messages-v1 |
| `88105d6`, the same source, machine 1 | 24 rounds | 7 of 8 | `cut` 2 chat-compat |
| `ee695a9`, the same source, whole model on a graphics card | 24 rounds | 31 of 32 | `correct` 1 messages-v1 |

- The 73 runs are `3d71415` (13), `3d71415-machine-3` (56) and `pairs-12` (4).
- Two of them, `same` 5 on both protocols, failed at first. The model read the file with `cat`, and the judge knew only the form of `read_file`. The judge was corrected for this form, and no other verdict changed. `check.txt` of machine 3 has the first verdicts, `check-corrected.txt` the new ones.
- The five runs with 24 rounds are `fix` 3 messages-v1 and `survey` 3 messages-v1 of machine 3, `survey` 3 chat-compat in `rounds-24`, and `survey` 5 on both protocols in `pairs-24`. The other runs with 24 rounds are extra and also pass.
- `again` is a repeat of a failed run. It fails again and is not counted.
- The 24 runs of `99e0caf` are 12 in `99e0caf` and 12 of machine 3, in commit `6ff29f9`, folder `results/99e0caf-machine-3`. Both machines had the same program file. In the failed run the file is right, but the last answer repeats it and ends at the limit of 800 tokens. The program reports the pulse as failed. `88105d6` differs from it only in tests and documents. In both failed runs the cause is the same, and `cut` is the only scene that fails: 30 of the 32 runs pass, and 2 of the 4 of `cut`. One of the 32 used more than 12 rounds: `correct` 1 messages-v1 of machine 3, with 17, and it passes. That the limit of 12 made runs fail is shown by the pairs of `3d71415`, not by these runs.
- `cf25281` and `3d71415` did not run the same set of scenes and seeds. Only equal rows may be compared.

## What a reviewer should look at

1. **Is the judge strict enough?** `scenes.py`, function `judge`, and `tests/runtime_integration/live_judge.rs`. A run passes only if the files are right, the answer is right, the needed lines were in the last request, and the hard part of the scene happened.
2. **Do the tasks have one right answer?** `tasks.py`. The texts of the tasks were not changed to get a better result.
3. **Is only the limit different in the pairs?** Messages of requests 1 to 12 have to be equal.
4. **Do the code changes fit the findings?** [Specification](../../../../../TASKS/REF-05-16gb-local-inference.md), sections 3.1 and 3.8.

## With the model

`setup.json` in each folder has the commit, the compiler, the options and the SHA-256 of program, model and server. [`runs.sh`](runs.sh) makes new records. One run takes 3 to 20 minutes. Another processor may give other tokens, so compare the verdicts and not the texts.

## Not shown by these records

- Three to five seeds for each scene. This is no rate of success for coding tasks in general.
- One model, one processor type, Linux. No GPU, no Mac, no larger memory.
- The server program was built on each machine, so its SHA-256 differs between them. Source commit and options are the same.
