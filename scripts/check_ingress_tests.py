"""Check the Linux test report for the ingress and its three consumers."""
from collections import Counter
from pathlib import Path
import sys
from xml.etree import ElementTree

REQUIRED = {
    "plan_00_no_downstream_parser",
    "plan_00_scan_finds_a_planted_parser",
    "plan_00_one_call_three_consumers",
    "plan_03_wire",
    "plan_03_call_schemas",
    "plan_04_protocol_parity",
    "plan_05_evidence",
    "plan_05_visibility",
    "plan_05_single_egress",
    "plan_05_injected_bypasses_fail_at_each_boundary",
    "plan_05_round_facts_own_recovery",
    "a_broken_call_is_corrected_once_and_then_fails_the_pulse",
    "a_call_inside_a_tool_result_never_runs",
}


def check(root):
    cases = Counter()
    for case in root.iter("testcase"):
        name = case.attrib["name"].split("::")[-1]
        if name in REQUIRED:
            if any(case.find(tag) is not None for tag in ("failure", "error", "skipped")):
                raise ValueError(f"{name} needs a passing result")
            cases[name] += 1
    for name in sorted(REQUIRED):
        if cases[name] != 1:
            raise ValueError(f"{name} needs one result, found {cases[name]}")


if __name__ == "__main__":
    check(ElementTree.parse(Path(sys.argv[1])).getroot())
    print(f"Verified {len(REQUIRED)} distinct ingress tests.")
