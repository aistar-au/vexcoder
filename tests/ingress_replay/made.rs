//! Answers that no record holds: several calls side by side, reasoning, awkward characters and
//! escapes, empty arguments. The same answer is written in both protocols from a fixed seed.
use serde_json::{Value, json};

pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % most.max(1) as u64) as usize
    }
}

const PARTS: [&str; 30] = [
    "a",
    "I",
    "1",
    "8",
    " ",
    " ",
    "\n",
    "\n\n",
    "\r\n",
    "\t",
    "\"",
    "\\",
    "/",
    "`",
    "```",
    "-",
    "data: ",
    "event: x",
    "\n\n: ",
    "{",
    "}",
    "[DONE]",
    "é",
    "漢字",
    "😀",
    "e\u{301}",
    "\u{2028}",
    "\u{feff}",
    "\u{0}",
    "\u{1b}[31m",
];

fn words(dice: &mut Dice, most: usize) -> String {
    let count = 1 + dice.below(most);
    (0..count).map(|_| PARTS[dice.below(PARTS.len())]).collect()
}

fn cut(dice: &mut Dice, text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    let (mut at, mut out) = (0, Vec::new());
    while at < letters.len() {
        let end = (at + [1, 1, 2, 3, 5, 8, 30][dice.below(7)]).min(letters.len());
        out.push(letters[at..end].iter().collect());
        at = end;
    }
    out
}

fn value(dice: &mut Dice, depth: usize) -> Value {
    match dice.below(if depth < 3 { 7 } else { 5 }) {
        0 | 1 => words(dice, 10).into(),
        2 => [
            json!(0),
            json!(-7),
            json!(9_007_199_254_740_991_u64),
            json!(0.5),
        ][dice.below(4)]
        .clone(),
        3 => [Value::Null, true.into(), false.into()][dice.below(3)].clone(),
        4 => "".into(),
        5 => (0..dice.below(3)).map(|_| value(dice, depth + 1)).collect(),
        _ => fields(dice, depth + 1),
    }
}

fn fields(dice: &mut Dice, depth: usize) -> Value {
    let count = dice.below(4);
    Value::Object(
        (0..count)
            .map(|i| (format!("{}{i}", words(dice, 2)), value(dice, depth)))
            .collect(),
    )
}

pub struct Made {
    pub reasoning: Vec<String>,
    pub text: Vec<String>,
    /// Tool, arguments, pieces of their text.
    pub calls: Vec<(&'static str, Value, Vec<String>)>,
    /// Which call sends its next piece.
    order: Vec<usize>,
    cut_off: bool,
}

pub fn make(dice: &mut Dice) -> Made {
    let calls: Vec<_> = (0..[0, 0, 1, 1, 2, 3, 5][dice.below(7)])
        .map(|_| {
            let input = fields(dice, 0);
            let pieces = cut(dice, &input.to_string());
            (
                ["read_file", "edit_file", "run_command"][dice.below(3)],
                input,
                pieces,
            )
        })
        .collect();
    let mut left: Vec<usize> = calls.iter().map(|call| call.2.len()).collect();
    let (mut order, side_by_side) = (Vec::new(), dice.below(2) == 0);
    while left.iter().any(|count| *count > 0) {
        let open: Vec<usize> = (0..left.len()).filter(|i| left[*i] > 0).collect();
        let next = if side_by_side {
            open[dice.below(open.len())]
        } else {
            open[0]
        };
        left[next] -= 1;
        order.push(next);
    }
    let reasoning = words(dice, 30);
    let text = words(dice, 50);
    Made {
        reasoning: if dice.below(3) == 0 {
            cut(dice, &reasoning)
        } else {
            Vec::new()
        },
        text: if dice.below(5) > 0 || calls.is_empty() {
            cut(dice, &text)
        } else {
            Vec::new()
        },
        cut_off: calls.is_empty() && dice.below(2) == 0,
        calls,
        order,
    }
}

impl Made {
    fn ended(&self, call: &'static str, end: &'static str, limit: &'static str) -> &'static str {
        match (self.calls.is_empty(), self.cut_off) {
            (false, _) => call,
            (true, false) => end,
            (true, true) => limit,
        }
    }

    pub fn chat(&self) -> String {
        let mut out = String::new();
        let mut send = |delta: Value, reason: Value| {
            let choice = json!({ "index": 0, "delta": delta, "finish_reason": reason });
            out.push_str(&format!(
                "data: {}\n\n",
                json!({ "id": "m", "model": "x", "choices": [choice] })
            ));
        };
        send(json!({ "role": "assistant", "content": null }), Value::Null);
        for piece in &self.reasoning {
            send(json!({ "reasoning_content": piece }), Value::Null);
        }
        for piece in &self.text {
            send(json!({ "content": piece }), Value::Null);
        }
        for (i, call) in self.calls.iter().enumerate() {
            let function = json!({ "name": call.0, "arguments": "" });
            send(
                json!({ "tool_calls": [{ "index": i, "id": format!("c{i}"), "type": "function", "function": function }] }),
                Value::Null,
            );
        }
        let mut sent = vec![0; self.calls.len()];
        for i in &self.order {
            let piece = &self.calls[*i].2[sent[*i]];
            sent[*i] += 1;
            send(
                json!({ "tool_calls": [{ "index": i, "function": { "arguments": piece } }] }),
                Value::Null,
            );
        }
        send(json!({}), self.ended("tool_calls", "stop", "length").into());
        let usage = json!({ "prompt_tokens": 100, "completion_tokens": 7, "prompt_tokens_details": { "cached_tokens": 40 } });
        format!(
            "{out}data: {}\n\ndata: [DONE]\n\n",
            json!({ "id": "m", "choices": [], "usage": usage })
        )
    }

    pub fn messages(&self) -> String {
        let mut out = String::new();
        let mut send = |item: Value| {
            out.push_str(&format!(
                "event: {}\ndata: {item}\n\n",
                item["type"].as_str().unwrap()
            ));
        };
        let usage =
            json!({ "input_tokens": 60, "cache_read_input_tokens": 40, "output_tokens": 0 });
        send(
            json!({ "type": "message_start", "message": { "id": "m", "role": "assistant", "model": "x", "content": [], "usage": usage } }),
        );
        let mut at = 0;
        for (pieces, field, kind) in [
            (&self.reasoning, "thinking", "thinking_delta"),
            (&self.text, "text", "text_delta"),
        ] {
            if !pieces.is_empty() {
                send(
                    json!({ "type": "content_block_start", "index": at, "content_block": { "type": field, field: "" } }),
                );
                for piece in pieces {
                    send(
                        json!({ "type": "content_block_delta", "index": at, "delta": { "type": kind, field: piece } }),
                    );
                }
                send(json!({ "type": "content_block_stop", "index": at }));
                at += 1;
            }
        }
        for (i, call) in self.calls.iter().enumerate() {
            send(
                json!({ "type": "content_block_start", "index": at + i, "content_block": { "type": "tool_use", "id": format!("c{i}"), "name": call.0, "input": {} } }),
            );
        }
        let mut sent = vec![0; self.calls.len()];
        for i in &self.order {
            let piece = &self.calls[*i].2[sent[*i]];
            sent[*i] += 1;
            send(
                json!({ "type": "content_block_delta", "index": at + i, "delta": { "type": "input_json_delta", "partial_json": piece } }),
            );
        }
        for i in 0..self.calls.len() {
            send(json!({ "type": "content_block_stop", "index": at + i }));
        }
        let reason = self.ended("tool_use", "end_turn", "max_tokens");
        send(
            json!({ "type": "message_delta", "delta": { "stop_reason": reason }, "usage": { "output_tokens": 7 } }),
        );
        send(json!({ "type": "message_stop" }));
        out
    }
}
