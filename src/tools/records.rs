//! Compares two lists of records by a key: a JSON array of objects, or one object after the other.
//! Every record is read before anything is said about the lists, and a list that cannot be read as
//! a whole has no result. Only the places of the records are kept, not their values.
use super::memory::{Memory, Room};
use anyhow::{Context, Result, bail};
use serde::de::IgnoredAny;
use serde_json::{Deserializer, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const MOST_RECORDS: usize = 50_000;
const MOST_IN_RECORD: usize = 64 * 1024;
const MOST_IN_KEY: usize = 200;
/// Letters of a name or of a value that are shown.
const MOST_OF_NAME: usize = 100;
const MOST_OF_VALUE: usize = 160;
/// Memory for a record beside its key.
const FOR_A_RECORD: usize = 128;

pub(crate) struct Side<'a> {
    /// As the call named it.
    pub(crate) name: &'a str,
    pub(crate) text: &'a str,
}

/// Every difference is one line, in the order of the keys.
#[derive(Debug)]
pub(crate) struct Comparison {
    /// The totals.
    pub(crate) totals: String,
    pub(crate) lines: Vec<String>,
    _room: Room,
}

/// A number is another key than the text with the same digits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Number(i128),
    Text(String),
}

impl Key {
    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) if text.len() <= MOST_IN_KEY => Some(Self::Text(text.clone())),
            Value::Number(number) => {
                let small = number.as_i64().map(i128::from);
                let number = small.or_else(|| number.as_u64().map(i128::from));
                number.map(Self::Number)
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(number) => write!(out, "{number}"),
            Self::Text(text) => write!(out, "{}", Value::from(text.as_str())),
        }
    }
}

struct Place {
    bytes: Range<usize>,
    line: usize,
    /// Something else is before it in its line.
    inside: bool,
}

impl Place {
    fn named(&self, side: &str) -> String {
        match self.inside {
            true => format!("{side} line {} byte {}", self.line, self.bytes.start),
            false => format!("{side} line {}", self.line),
        }
    }
}

fn object(text: &str) -> Result<Map<String, Value>> {
    match serde_json::from_str(text)? {
        Value::Object(fields) => Ok(fields),
        _ => bail!("not an object"),
    }
}

/// Where every record is, by its key.
fn places(
    side: &Side<'_>,
    key: &str,
    room: &mut Room,
    go_on: &dyn Fn() -> Result<()>,
) -> Result<BTreeMap<Key, Place>> {
    let Side { name, text } = side;
    let mut found = BTreeMap::new();
    let space = |at: usize| {
        let rest = &text[at..];
        at + rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len()
    };
    let mut at = space(0);
    let list = text[at..].starts_with('[');
    if list {
        at = space(at + 1);
    }
    let (mut line, mut line_start, mut counted) = (1, 0, 0);
    let mut closed = !list;
    loop {
        if list && text[at..].starts_with(']') {
            // A comma before the end is no list.
            if text[..at].trim_end().ends_with(',') {
                bail!("records_malformed: {name}, byte {at}: a record is missing");
            }
            closed = true;
            at = space(at + 1);
            if at < text.len() {
                bail!("records_malformed: {name}, byte {at}: there is more after the list");
            }
            break;
        }
        if at == text.len() {
            break;
        }
        go_on()?;
        let number = found.len() + 1;
        let mut one = Deserializer::from_str(&text[at..]).into_iter::<IgnoredAny>();
        match one.next() {
            Some(Ok(_)) => {}
            Some(Err(error)) => {
                bail!("records_malformed: {name}, record {number} at byte {at}: {error}")
            }
            None => break,
        }
        let bytes = at..at + one.byte_offset();
        if number > MOST_RECORDS {
            bail!("too_many_records: {name} has more than {MOST_RECORDS}");
        }
        if bytes.len() > MOST_IN_RECORD {
            bail!(
                "record_too_long: {name}, record {number} has {} bytes, and {MOST_IN_RECORD} is the most",
                bytes.len()
            );
        }
        let ends = text[counted..at].bytes().filter(|byte| *byte == b'\n');
        let ends = ends.count();
        if ends > 0 {
            line += ends;
            line_start = text[..at].rfind('\n').map_or(0, |end| end + 1);
        }
        counted = at;
        let fields = object(&text[bytes.clone()]).with_context(|| {
            format!("records_malformed: {name}, record {number} at line {line} is no object")
        })?;
        let Some(value) = fields.get(key) else {
            bail!("key_missing: {name}, record {number} at line {line} has no \"{key}\"");
        };
        let Some(value) = Key::of(value) else {
            bail!(
                "key_invalid: {name}, record {number} at line {line}: \"{key}\" must be a whole number or a text of at most {MOST_IN_KEY} bytes"
            );
        };
        let before = text[line_start..at].trim();
        let place = Place {
            bytes: bytes.clone(),
            line,
            inside: !(before.is_empty() || before == "[" || before == ","),
        };
        room.grow(FOR_A_RECORD + MOST_IN_KEY)?;
        if let Some(first) = found.get(&value) {
            let Place { line: first, .. } = first;
            bail!("key_duplicate: {name} has \"{key}\" {value} at line {first} and at line {line}");
        }
        found.insert(value, place);
        at = space(bytes.end);
        if list && text[at..].starts_with(',') {
            at = space(at + 1);
        } else if list && !text[at..].starts_with(']') {
            break;
        }
    }
    if !closed {
        bail!("records_malformed: {name}, byte {at}: the list has no end");
    }
    if found.is_empty() && !list {
        bail!("records_malformed: {name} has no records");
    }
    Ok(found)
}

fn short(text: String, most: usize) -> String {
    match text.char_indices().nth(most) {
        None => text,
        Some((end, _)) => format!("{}... ({} chars)", &text[..end], text.chars().count()),
    }
}

/// A field that is not there is another thing than a field with null.
fn value(field: Option<&Value>) -> String {
    field.map_or_else(
        || "absent".into(),
        |value| short(value.to_string(), MOST_OF_VALUE),
    )
}

/// `left` is the old one.
pub(crate) fn compare(
    left: &Side<'_>,
    right: &Side<'_>,
    key: &str,
    memory: &Memory,
    go_on: &dyn Fn() -> Result<()>,
) -> Result<Comparison> {
    let mut work = memory.none();
    let old = places(left, key, &mut work, go_on)?;
    let new = places(right, key, &mut work, go_on)?;
    let mut room = memory.none();
    let mut lines = Vec::new();
    let mut add = |line: String| {
        room.grow(line.capacity() + 2 * size_of::<String>())?;
        lines.push(line);
        anyhow::Ok(())
    };
    let (mut removed, mut added, mut changed, mut same) = (0, 0, 0, 0);
    let keys: BTreeSet<&Key> = old.keys().chain(new.keys()).collect();
    for id in keys {
        go_on()?;
        match (old.get(id), new.get(id)) {
            (Some(old), None) => {
                removed += 1;
                add(format!("removed {id}, {}", old.named("left")))?;
            }
            (None, Some(new)) => {
                added += 1;
                add(format!("added {id}, {}", new.named("right")))?;
            }
            (Some(old), Some(new)) => {
                let one = object(&left.text[old.bytes.clone()])?;
                let other = object(&right.text[new.bytes.clone()])?;
                if one == other {
                    same += 1;
                    continue;
                }
                changed += 1;
                let places = format!("{}, {}", old.named("left"), new.named("right"));
                let names: BTreeSet<&String> = one.keys().chain(other.keys()).collect();
                for name in names {
                    let (one, other) = (one.get(name), other.get(name));
                    if one != other {
                        let name = short(Value::from(name.as_str()).to_string(), MOST_OF_NAME);
                        let (one, other) = (value(one), value(other));
                        add(format!("changed {id}, {places}: {name} {one} -> {other}"))?;
                    }
                }
            }
            (None, None) => {}
        }
    }
    let totals = format!(
        "{} and {} records: {removed} removed, {changed} changed, {same} unchanged, {added} added",
        old.len(),
        new.len()
    );
    Ok(Comparison {
        totals,
        lines,
        _room: room,
    })
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
