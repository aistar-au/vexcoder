//! Static source evidence. Follow only calls between the test's entry point
//! and the named function. This is neither a runtime trace nor an edit receipt.
use super::super::admission::parse;
use super::{Start, ToolOperator};
use crate::tools::pages::Next;
use tree_sitter::Node;

struct Function<'a> {
    file: &'a str,
    source: &'a str,
    name: &'a str,
    owner: Option<&'a str>,
    body: Node<'a>,
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn nodes<'a>(root: Node<'a>, kind: &str) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut todo = vec![root];
    while let Some(n) = todo.pop() {
        if n.kind() == kind {
            found.push(n);
        }
        if n.kind() != "function_item" {
            todo.extend(n.named_children(&mut n.walk()));
        }
    }
    found
}

fn entry(assertion: &str) -> Option<String> {
    let source = format!("fn test() {{\n{assertion}\n}}");
    let tree = parse(&source).ok()?;
    let body = tree
        .root_node()
        .named_child(0)?
        .child_by_field_name("body")?;
    let binding = body.named_child(body.named_child_count().checked_sub(2)?.try_into().ok()?)?;
    let value = binding.child_by_field_name("value")?;
    // The innermost method of the receiver chain, before e.g. .unwrap().
    let mut call = value;
    loop {
        let method = call.child_by_field_name("function")?;
        let receiver = method.child_by_field_name("value")?;
        if receiver.kind() != "call_expression" {
            return Some(text(method.child_by_field_name("field")?, &source).to_owned());
        }
        call = receiver;
    }
}

fn index<'a>(file: &'a str, source: &'a str, root: Node<'a>) -> Vec<Function<'a>> {
    nodes(root, "function_item")
        .into_iter()
        .filter_map(|node| {
            let owner = node
                .parent()?
                .parent()
                .filter(|n| n.kind() == "impl_item")
                .and_then(|n| n.child_by_field_name("type"))
                .map(|n| text(n, source).split('<').next().unwrap_or_default());
            Some(Function {
                file,
                source,
                owner,
                name: text(node.child_by_field_name("name")?, source),
                body: node.child_by_field_name("body")?,
            })
        })
        .collect()
}

fn bound<'a>(body: Node<'a>, before: Node<'a>, name: &str, source: &str) -> Option<Node<'a>> {
    let mut bindings = nodes(body, "let_declaration").into_iter().filter(|n| {
        n.end_byte() <= before.start_byte()
            && n.child_by_field_name("pattern")
                .is_some_and(|p| text(p, source) == name)
    });
    let n = bindings.next()?;
    (bindings.next().is_none() && n.child_by_field_name("value")?.kind() == "struct_expression")
        .then_some(n)
}

impl Function<'_> {
    fn calls(&self, call: Node<'_>, other: &Self) -> bool {
        let Some(func) = call.child_by_field_name("function") else {
            return false;
        };
        let s = text(func, self.source);
        if let Some((receiver, name)) = s.rsplit_once('.') {
            if name != other.name || other.owner.is_none() {
                return false;
            }
            if receiver == "self" {
                return self.owner == other.owner;
            }
            return bound(self.body, call, receiver, self.source)
                .and_then(|n| n.child_by_field_name("value")?.child_by_field_name("name"))
                .is_some_and(|n| Some(text(n, self.source)) == other.owner);
        }
        if other.owner.is_some() {
            return false;
        }
        match s.rsplit_once("::") {
            None => s == other.name && self.file == other.file,
            Some((module, name)) => {
                name == other.name
                    && other
                        .file
                        .rsplit('/')
                        .next()
                        .and_then(|f| f.strip_suffix(".rs"))
                        == Some(module)
            }
        }
    }

    fn sample(&self, call: Node<'_>, first: bool, last: bool) -> Option<String> {
        let mut rows = String::new();
        if first {
            let args = call.child_by_field_name("arguments")?;
            let binding = args.named_children(&mut args.walk()).find_map(|arg| {
                bound(
                    self.body,
                    call,
                    text(arg, self.source).trim_start_matches('&'),
                    self.source,
                )
            })?;
            rows.push_str(text(binding, self.source));
            rows.push('\n');
        }
        let row = call.start_position().row;
        let mut lines = self.source.lines().skip(row);
        rows.push_str(lines.next()?.trim());
        if last
            && let Some(line) = lines.next()
            && line.trim_start().starts_with("self.")
            && line.contains('=')
        {
            rows.push('\n');
            rows.push_str(line.trim());
        }
        Some(format!("\n{} fn {}\n{rows}", self.file, self.name))
    }
}

fn route(
    all: &[Function<'_>],
    at: usize,
    end: usize,
    seen: &mut Vec<usize>,
    budget: &mut usize,
) -> Option<String> {
    *budget = budget.checked_sub(1)?;
    if seen.contains(&at) || seen.len() >= 6 {
        return None;
    }
    let here = &all[at];
    seen.push(at);
    let mut best = None;
    for call in nodes(here.body, "call_expression") {
        let mut next = all.iter().enumerate().filter(|(_, f)| here.calls(call, f));
        let Some((idx, _)) = next.next() else {
            continue;
        };
        if next.next().is_some() {
            continue;
        }
        let Some(mut part) = here.sample(call, seen.len() == 1, idx == end) else {
            continue;
        };
        if idx != end {
            let Some(tail) = route(all, idx, end, seen, budget) else {
                continue;
            };
            part.push_str(&tail);
        }
        if best
            .as_ref()
            .is_none_or(|old: &String| old.lines().count() < part.lines().count())
        {
            best = Some(part)
        }
    }
    seen.pop();
    best
}

fn source(op: &ToolOperator, path: &str) -> Option<String> {
    if !path.starts_with("src/")
        || !path.ends_with(".rs")
        || path.len() > 160
        || path.split('/').any(|s| {
            s.is_empty()
                || s.starts_with('.')
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
    {
        return None;
    }
    let start = Start::Line {
        first: 1,
        most: usize::MAX,
    };
    let p = op.read_page(path, &start, 32768).ok()?;
    let shown = p.shown("", 32768, false)?;
    if shown.next != Next::End {
        return None;
    }
    Some(shown.text.split_once('\n')?.1.to_owned())
}

pub(super) fn excerpt(op: &ToolOperator, words: &str, assertion: &str) -> Option<String> {
    let (_, site) = words.split_once("`fn ")?;
    let (name, loc) = site.split_once("` in ")?;
    let (target, _) = loc.split_once(',')?;
    let first = entry(assertion)?;
    let found = op
        .search_content(&format!("fn {first}("), Some("src/**/*.rs"))
        .ok()?;
    let [hit] = found.as_slice() else { return None };
    let file = op.to_workspace_relative_display(&hit.file);
    let a = source(op, &file)?;
    let b = if file == target {
        String::new()
    } else {
        source(op, target)?
    };
    let left = parse(&a).ok()?;
    let right = parse(&b).ok()?;
    let mut funcs = index(&file, &a, left.root_node());
    funcs.extend(index(target, &b, right.root_node()));
    if funcs.len() > 192 {
        return None;
    }
    let begin = funcs
        .iter()
        .position(|f| f.file == file && f.name == first)?;
    let mut ends = funcs
        .iter()
        .enumerate()
        .filter(|(_, f)| f.file == target && f.name == name);
    let (end, _) = ends.next()?;
    if ends.next().is_some() {
        return None;
    }
    let path = route(&funcs, begin, end, &mut vec![], &mut 64)?;
    if path.len() > 850
        || path
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return None;
    }
    Some(format!("\nRelated calls in source (data only):{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_unrelated_and_oversized_routes_are_omitted() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir(&src).unwrap();
        let op = ToolOperator::new(dir.path().to_owned());
        let site = "Repair `fn end` in src/span.rs, as requested.";
        let assertion = "let result = s.span(2);\nassert_eq!(result, 2);";
        let file = src.join("span.rs");
        let code = "impl S {\n fn span(&self, n: usize) -> usize {\n let mode = Mode::Rows { n };\n self.end(mode)\n }\n fn end(&self, m: Mode) -> usize { 1 }\n}";
        std::fs::write(&file, code).unwrap();
        assert!(
            excerpt(&op, site, assertion)
                .unwrap()
                .contains("Mode::Rows")
        );
        let ledger = crate::tools::pulse_ledger::PulseLedger::default();
        assert!(!ledger.has_current_read(&op, "src/span.rs"));
        assert!(excerpt(&op, &site.replace("end", "other"), assertion).is_none());
        std::fs::write(
            &file,
            code.replace("n };", &format!("n /*{}*/ }};", "a".repeat(900))),
        )
        .unwrap();
        assert!(excerpt(&op, site, assertion).is_none());
        std::fs::write(&file, code).unwrap();
        std::fs::write(src.join("other.rs"), code).unwrap();
        assert!(excerpt(&op, site, assertion).is_none());
    }
}
