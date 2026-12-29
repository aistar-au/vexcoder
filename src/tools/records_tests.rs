use super::*;
use serde_json::json;

fn both(left: &str, right: &str) -> Result<Comparison> {
    let side = |name, text| Side { name, text };
    let memory = Memory::default();
    let result = compare(
        &side("old.json", left),
        &side("new.json", right),
        "id",
        &memory,
        &|| Ok(()),
    );
    if result.is_err() {
        assert_eq!(memory.used(), 0);
    }
    result
}

fn refused(left: &str, right: &str) -> String {
    both(left, right).unwrap_err().to_string()
}

fn list(records: &[Value]) -> String {
    let lines: Vec<String> = records.iter().map(Value::to_string).collect();
    format!("[\n{}\n]\n", lines.join(",\n"))
}

/// Keys 1 to 500. On the other side 1 to 10 are gone, 11 to 30 have another value and 501 to 510
/// are new.
fn fixture() -> (Vec<Value>, Vec<Value>) {
    let record = |id: i64, value: i64| json!({"id": id, "name": format!("n{id}"), "value": value});
    let left = (1..=500).map(|id| record(id, id * 3)).collect();
    let right = (11..=510)
        .map(|id| record(id, id * 3 + i64::from(id <= 30)))
        .collect();
    (left, right)
}

#[test]
fn the_fixture_has_exactly_these_differences() {
    let (left, right) = fixture();
    let (left_text, right_text) = (list(&left), list(&right));
    let found = both(&left_text, &right_text).unwrap();
    let totals = "500 and 500 records: 10 removed, 20 changed, 470 unchanged, 10 added";
    assert_eq!(found.totals, totals);
    // The expected lines come from the numbers alone.
    let mut wanted = Vec::new();
    for id in 1..=510 {
        let (l, r) = (id + 1, id - 9);
        match id {
            1..=10 => wanted.push(format!("removed {id}, left line {l}")),
            11..=30 => wanted.push(format!(
                "changed {id}, left line {l}, right line {r}: \"value\" {} -> {}",
                id * 3,
                id * 3 + 1
            )),
            501.. => wanted.push(format!("added {id}, right line {r}")),
            _ => {}
        }
    }
    assert_eq!(found.lines, wanted);
    // Every place that is named has the record.
    let has = |text: &str, line: i64, id: i64| {
        let line = text.lines().nth(line as usize - 1).unwrap();
        line.contains(&format!("\"id\":{id},"))
    };
    assert!((1..=30).all(|id| has(&left_text, id + 1, id)));
    assert!(
        (11..=30)
            .chain(501..=510)
            .all(|id| has(&right_text, id - 9, id))
    );
}

#[test]
fn the_order_of_the_records_and_the_form_of_the_list_change_no_total() {
    let (mut left, right) = fixture();
    let first = both(&list(&left), &list(&right)).unwrap();
    left.reverse();
    let turned = both(&list(&left), &list(&right)).unwrap();
    assert_eq!(turned.totals, first.totals);
    let keys = |found: &Comparison| -> Vec<String> {
        let words = found
            .lines
            .iter()
            .map(|line| line.split(',').next().unwrap());
        words.map(String::from).collect()
    };
    assert_eq!(keys(&turned), keys(&first));
    let lines: Vec<String> = left.iter().map(Value::to_string).collect();
    let one_after_the_other = both(&lines.join("\n"), &list(&right)).unwrap();
    assert_eq!(one_after_the_other.totals, first.totals);

    let same = both(&list(&right), &list(&right)).unwrap();
    let totals = "500 and 500 records: 0 removed, 0 changed, 500 unchanged, 0 added";
    assert_eq!((same.totals.as_str(), same.lines.len()), (totals, 0));
    assert_eq!(both("[]", "[ ]").unwrap().lines.len(), 0);
}

#[test]
fn values_have_types_and_absent_is_not_null() {
    let left = r#"[{"id":1,"a":null,"b":1,"c":"1","d":[1,2],"e":true}, {"id":"1"}]"#;
    let right = r#"[{"id":1,"b":1.0,"c":1,"d":[2,1],"e":true}, {"id":"1"}]"#;
    let found = both(left, right).unwrap();
    let start = "changed 1, left line 1, right line 1: ";
    let wanted = [
        "\"a\" null -> absent",
        "\"b\" 1 -> 1.0",
        "\"c\" \"1\" -> 1",
        "\"d\" [1,2] -> [2,1]",
    ];
    assert_eq!(found.lines, wanted.map(|text| format!("{start}{text}")));
    assert!(found.totals.contains("1 changed, 1 unchanged"));
    // The second record of a line is named by its byte too.
    let gone = both(left, r#"[{"id":1}]"#).unwrap();
    let at = left.rfind('{').unwrap();
    assert_eq!(
        gone.lines.last().unwrap(),
        &format!("removed \"1\", left line 1 byte {at}")
    );
    // A long value is cut where the model sees it.
    let long = format!(r#"{{"id":1,"a":"{}"}}"#, "é".repeat(500));
    let found = both(&long, r#"{"id":1}"#).unwrap();
    assert!(
        found.lines[0].ends_with("... (502 chars) -> absent"),
        "{}",
        found.lines[0]
    );
}

#[test]
fn a_list_that_is_not_whole_or_not_clear_has_no_result() {
    let good = r#"[{"id":1}]"#;
    for (bad, reason) in [
        (
            r#"[{"id":1},{"id":1}]"#,
            "key_duplicate: old.json has \"id\" 1",
        ),
        (r#"[{"id":1},{"no":2}]"#, "key_missing: old.json, record 2"),
        (r#"[{"id":null}]"#, "key_invalid:"),
        (r#"[{"id":1.5}]"#, "key_invalid:"),
        (r#"[{"id":1}"#, "records_malformed:"),
        (r#"[{"id":1},"#, "records_malformed:"),
        (r#"[{"id":1},]"#, "records_malformed:"),
        (r#"[{"id":1} {"id":2}]"#, "records_malformed:"),
        (r#"[{"id":1}] x"#, "records_malformed:"),
        (r#"[{"id":1},{"id":2,"a":"cut"#, "records_malformed:"),
        ("[1]", "records_malformed:"),
        ("", "records_malformed:"),
        ("plain text", "records_malformed:"),
    ] {
        let told = refused(bad, good);
        assert!(told.starts_with(reason), "{bad}: {told}");
        assert!(refused(good, bad).contains("new.json"), "{bad}");
    }
    let long = format!(r#"[{{"id":1,"a":"{}"}}]"#, "a".repeat(MOST_IN_RECORD));
    assert!(refused(&long, good).starts_with("record_too_long:"));
}

#[test]
fn a_comparison_that_has_no_room_or_is_stopped_gives_nothing() {
    let (left, right) = fixture();
    let (left, right) = (list(&left), list(&right));
    let side = |text| Side { name: "a", text };
    let small = Memory::new(100_000, 1);
    let error = compare(&side(&left), &side(&right), "id", &small, &|| Ok(())).unwrap_err();
    assert!(error.to_string().starts_with("memory_full:"));
    assert_eq!(small.used(), 0);
    let memory = Memory::default();
    let stop = || bail!("stopped");
    assert!(compare(&side(&left), &side(&right), "id", &memory, &stop).is_err());
}
