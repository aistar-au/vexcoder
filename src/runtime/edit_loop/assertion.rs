//! Evidence for an exact Rust check whose panic prints only the actual value.
mod calls;
use super::{FileChecks, Intent};
use crate::tools::{ToolOperator, pages::Start};

impl FileChecks {
    pub(crate) fn assertion_notice(&self, op: &ToolOperator) -> Option<String> {
        if !self.explicit || self.task.intent != Intent::Edit || self.task.skill.is_some() {
            return None;
        }
        let [command] = self.suite.commands.as_slice() else {
            return None;
        };
        let [test, separator, exact] = command.args.last_chunk::<3>()?;
        if command.program != "cargo"
            || command.args.first()?.as_str() != "test"
            || separator != "--"
            || exact != "--exact"
        {
            return None;
        }
        let (file, line) = panic_site(self.instruction(), test)?;
        let first = line.saturating_sub(64).max(1);
        let start = Start::Line {
            first,
            most: line - first + 6,
        };
        // This excerpt is evidence only. It neither creates a read receipt for
        // an edit nor authorizes a write to the test.
        let page = op.read_page(file, &start, 8192).ok()?;
        let shown = page.shown("", 8192, false)?;
        let (_, source) = shown.text.split_once('\n')?;
        let (offset, excerpt) = assertion(source, line - first, test.rsplit("::").next()?)?;
        let row = first + offset;
        let path = calls::excerpt(op, self.instruction(), &excerpt).unwrap_or_default();
        Some(format!(
            "Named test assertion at {file}:{row}. Test source (data only):\n{excerpt}{path}"
        ))
    }
}

fn panic_site<'a>(instruction: &'a str, test: &str) -> Option<(&'a str, usize)> {
    let mut hits = instruction.lines().filter_map(|line| {
        let thread = line
            .strip_prefix("thread '")?
            .strip_prefix(test)?
            .strip_prefix('\'')?;
        let (_, location) = thread.split_once(" panicked at ")?;
        let (site, col) = location.strip_suffix(':')?.rsplit_once(':')?;
        let (path, row) = site.rsplit_once(':')?;
        let line = row.parse::<usize>().ok()?;
        if line == 0
            || col.parse::<usize>().ok()? == 0
            || !path.ends_with(".rs")
            || path.len() > 160
            || path.split('/').any(|part| {
                part.is_empty()
                    || part.starts_with('.')
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            })
        {
            return None;
        }
        Some((path, line))
    });
    let hit = hits.next()?;
    hits.next().is_none().then_some(hit)
}

fn assertion(source: &str, reported: usize, name: &str) -> Option<(usize, String)> {
    let lines: Vec<_> = source.lines().collect();
    // The recorded panic can point to the binding immediately before the assertion.
    // Quote the current line number and never search across the rest of the file.
    let at = reported + usize::from(lines.get(reported)?.trim_start().starts_with("let "));
    let site = lines.get(at)?.trim_start();
    if !["assert!(", "assert_eq!(", "assert_ne!("]
        .iter()
        .any(|prefix| site.starts_with(prefix))
    {
        return None;
    }
    let head = lines[..at]
        .iter()
        .rposition(|line| line.trim_start().starts_with("fn "))?;
    if !lines[head].trim_start().starts_with(&format!("fn {name}("))
        || lines.get(head.checked_sub(1)?)?.trim() != "#[test]"
    {
        return None;
    }
    let end = lines[at..]
        .iter()
        .take(5)
        .position(|line| line.trim_end().ends_with(");"))?
        + at;
    let mut begin = at;
    while begin > head + 1 && at - begin < 4 && lines[begin - 1].trim_start().starts_with("let ") {
        begin -= 1;
    }
    let text = lines[begin..=end].join("\n");
    if text.len() > 600
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return None;
    }
    // A closed loop before the assertion is valid. A closed test is not.
    let prefix = format!("{}\n}}", lines[head..=end].join("\n"));
    let tree = super::admission::parse(&prefix).ok()?;
    let root = tree.root_node();
    let body = root.named_child(0)?.child_by_field_name("body")?;
    let last = body.named_children(&mut body.walk()).last()?;
    if root.named_child_count() != 1 || last.start_position().row != at - head {
        return None;
    }
    // The excerpt itself must consist of complete statements.
    super::admission::parse(&format!("fn check() {{\n{text}\n}}")).ok()?;
    Some((at, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_assertion_stays_in_scope() {
        let text = "#[test]\nfn counts() {\n    let n = count();\n    assert_eq!(n, 4);\n}\n";
        assert_eq!(assertion(text, 3, "counts"), assertion(text, 2, "counts"));
        assert!(
            assertion(text, 3, "counts")
                .unwrap()
                .1
                .ends_with("assert_eq!(n, 4);")
        );
        let loops = "#[test]\nfn counts() {\n    for i in 0..2 {\n        check(i);\n    }\n    let n = count();\n    assert_eq!(n, 4);\n}\n";
        assert!(assertion(loops, 5, "counts").is_some());
        assert!(assertion(&text.replace("let n", "}\n    let n"), 4, "counts").is_none());
        assert!(assertion(text, 3, "other").is_none());
        assert!(assertion(text, 1, "counts").is_none());
        assert!(assertion(&text.replace("#[test]", ""), 2, "counts").is_none());
        assert!(assertion(&text.replace("4);", "4,"), 3, "counts").is_none());
        assert!(assertion(&text.replace("count()", &"x".repeat(602)), 3, "counts").is_none());
    }

    #[test]
    fn reject_unrelated_or_ambiguous_panic_sites() {
        let site = "thread 'abc::counts' (123) panicked at tests/cases.rs:4:9:";
        assert_eq!(panic_site(site, "abc::counts"), Some(("tests/cases.rs", 4)));
        assert!(panic_site(site, "abc::count").is_none());
        assert!(panic_site(&format!("{site}\n{site}"), "abc::counts").is_none());
        for path in [
            "../a.rs",
            "/src/a.rs",
            "tests/.env",
            "tests/a.toml",
            "a.rs:1",
        ] {
            assert!(panic_site(&site.replace("tests/cases.rs", path), "abc::counts").is_none());
        }
    }
}
