# Wattle host drivers

This branch preserves the experiment. Run the CPU command below with Python 3.11 or later, Cargo, a repository containing the pinned fixture and client revisions, the full four-tool client at `4ccc8401`, the server at `b73db588` and the model whose digest is in `pilot.py`. Use an empty directory for the first run. A restart keeps earlier attempts.

```sh
python3 -IB scripts/wattle/run_cpu.py "$REPO" "$CLIENT" "$SERVER" "$MODEL" "$RESULTS"
```

The CPU command selects four threads, one slot, a 4,096-token window and a 512-token response limit. It records elapsed time. Memory qualification uses a separate queue. The historical client uses the mutating turn override. These rows measure repair accuracy only. Later guard checks use their own clients with the override absent.

The T4 notebook reads the original cached client from the connected Drive and verifies the archive and binary digests. It runs the ten affected assignments and any other unfinished full-profile cases. Each assignment has a separate archive and checksum. The earlier profile used a closing fence as a stop sequence. Keep those results labelled old profile.

For the native host, copy the contents of `lab/wattle` and `scripts/wattle` into the prepared experiment directory. The native launcher uses the saved package receipts, server configuration, model and fixture pack. The CUDA build requires the 12.9 toolkit and a compatible system driver. Copy the toolkit header into the local compatibility directory before applying the diff with whitespace matching enabled.

| File | Reason and change | Check | SHA-256 |
| --- | --- | --- | --- |
| `lab/wattle/build-debian.sh` | The mobile GPU needs architecture 61. Select the matching toolkit. | Shell syntax and device readback. | `53dca01e6dcdb33c2495a0341d0f616ac062a49f4e323dc575343bb312e90e1e` |
| `lab/wattle/cuda129-compat.diff` | System math declarations differ. Match exception specifications in a local header. | CUDA build and 14-layer readback. | `c87949f41ff97a0d6ef98ff4bba992b3ccbe5149b4550d134df01d421a5701fa` |
| `lab/wattle/native-force.ps1` | Detached runs missed Cargo. Set tool paths before launch. | Native launch and readback. | `a0e549bc6d1208655555bf3e7c7f1b165a68f621e3a257271a65c4ffac30bc30` |
| `lab/wattle/native_force_jobs.py` | Hardware attribution was missing. Capture GPU layers per attempt. | Native GPU log and JSON receipt. | `c771b87f8939c8b5be3c8933094353dcfab07d95a67ff85ae57b289544acbc39` |
| `lab/wattle/priority.py` | An override hid guard behavior. Remove it from focused checks. | Native and Linux guard readbacks. | `fe491521a610f7be8cf803703e3d67b639af62266ba8b078c30d002d3aed0f8c` |
| `lab/wattle/wattle-native-prep.py` | A second fixture build exceeded the limit. Reuse the target directory. | Python syntax and fixture checks. | `a4506df8c96a4234998305b623017841dc9d1da0b41a6cc93a3d439e397933b4` |
| `lab/wattle/windows_force.py` | The native driver needs a distinct build and profile. Verify their receipts. | Python syntax and native run. | `25319f82186fc998bfe02d86d5dbb6a6e89a991023b28736577e8ba8a9b4ed3c` |
| `notebooks/Wattle-T4.ipynb` | Manual uploads delayed recovery. Restore the pinned client and write each result to Drive. | Cell syntax and input digests. GPU execution pending. | `e19be6ea726efa64bf9b2293e6f3dd5db5bf2af9382c17ce85b2a930dd155c20` |
| `scripts/wattle/edit-file-arm/scripted_arm.py` | Independent reproduction needs this module. Preserve the scripted arm dependency of the capture or offline checks. | Python syntax and import inventory. | `fc0afc1f3f8d6e9c3cf7c96b109e0a92f6d27e50a9ff3093b1e9f67d2b9ea23e` |
| `scripts/wattle/run_cpu.py` | A CPU-only host needs one command. Use four threads and all tools. | Argument parsing and imports. | `abc2bfa95bf90c9b28903b6e38e1f4374d1fd8191cfabbc747f5a108e3f24073` |
| `scripts/wattle/sample80.py` | The CPU trial needs timing alone. Make memory sampling optional. | Python syntax and import. | `779467bd674f91a1676af62456d7ada3f6561998436ac1480c3ff61b8473fc47` |
| `scripts/wattle/schema_check.py` | Names alone miss schema changes. Compare each request with source. | Python syntax and import. | `e77d74d3c698d577bcaed737fa5addf7138068171ba288fd084ad1355024be2f` |
| `scripts/wattle/scripts/live-driver/fit.py` | Independent reproduction needs this module. Preserve the fit dependency of the capture or offline checks. | Python syntax and import inventory. | `23559ec13ea2f1a56d7ccf7dd3fe6b1dc96876712c9ea513a60b7c4b43d67f9d` |
| `scripts/wattle/scripts/live-driver/harness.py` | Independent reproduction needs this module. Preserve the harness dependency of the capture or offline checks. | Python syntax and import inventory. | `c5621ad304b0fe76e9cd71321294d3e2243147b0abf716efd2aa0c769de6a73c` |
| `scripts/wattle/scripts/live-driver/pilot.py` | Independent reproduction needs this module. Preserve the pilot dependency of the capture or offline checks. | Python syntax and import inventory. | `3c46eeb917b71ddfd27a7d2a68d133f04f2d475798c18ec103e828effebd3c62` |
| `scripts/wattle/scripts/live-driver/release_capture.py` | Independent reproduction needs this module. Preserve the release capture dependency of the capture or offline checks. | Python syntax and import inventory. | `969578d58b175078318d850ccb010f0785b80c66b1d5a50ff1695efa94a65cf1` |
| `scripts/wattle/scripts/live-driver/run.py` | Independent reproduction needs this module. Preserve the run dependency of the capture or offline checks. | Python syntax and import inventory. | `cebfe57fe515455981ffe37eba77d4c8319f9c140650f3e32803164c54f417a7` |
| `scripts/wattle/scripts/live-driver/scripted.py` | Independent reproduction needs this module. Preserve the scripted dependency of the capture or offline checks. | Python syntax and import inventory. | `86f94e69b2eb4b6b43cf9005533c97cfa66fad95dc12b84dceacec72d23450f5` |
| `scripts/wattle/scripts/live-driver/stage0.py` | Independent reproduction needs this module. Preserve the stage0 dependency of the capture or offline checks. | Python syntax and import inventory. | `eca7a0fbfdb607830b0e319d306953810353371a6ecac66999ed3278996e676c` |
| `scripts/wattle/tests/fixtures/read_acceptance/corpus.py` | Independent reproduction needs this module. Preserve the corpus dependency of the capture or offline checks. | Python syntax and import inventory. | `8e19b5b99cebb198ceb9bf391571371b8ef64f975b46ececae120a6477c27f21` |
| `scripts/wattle/tests/fixtures/read_acceptance/effects.py` | Independent reproduction needs this module. Preserve the effects dependency of the capture or offline checks. | Python syntax and import inventory. | `b6f0db00c829dbaa589436e24be05c589ba072ebee9dc5d464948598dab8ec25` |
| `scripts/wattle/tests/fixtures/read_acceptance/recording_proof.py` | Independent reproduction needs this module. Preserve the recording proof dependency of the capture or offline checks. | Python syntax and import inventory. | `e1d21cfc8770474eed59a8ddb44baa75bf7817d426e35e685a12448dca8e93ed` |
| `scripts/wattle/tests/fixtures/read_acceptance/recordings.py` | Independent reproduction needs this module. Preserve the recordings dependency of the capture or offline checks. | Python syntax and import inventory. | `fffbece78877f34c112ba3e13faac6f4c0a9cb5c18b816851b835d3bed735e57` |
| `scripts/wattle/tests/fixtures/read_acceptance/stage4.py` | Independent reproduction needs this module. Preserve the stage4 dependency of the capture or offline checks. | Python syntax and import inventory. | `5e08abdd144dd21c2bc5894fca2b202f3134fa2447944bdfb3d66d8f94f2055a` |
| `scripts/wattle/wattle-local-balanced.toml` | A quotation ended a reply. Clear the stop list. | Profile digest and forwarded request. | `3ba95244fa54c57dd3503036a9bb88572e5c7896472e5c4294c737609e3759ca` |
| `scripts/wattle/wattle.py` | A passing alternative triggered a completion alarm. Report it separately and keep all tasks fixed. | 32 exact controls, 14 planted faults, four grading checks. | `7ebc0ad8d0385e3b8d7add9f990cd61a8c7df9f55faabe34185eab5bcde58916` |
