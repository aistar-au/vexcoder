use super::ordered::{Readback, Step};
use crate::skills::{CheckKind, SkillEntry, SkillsRegistry};
use crate::tools::ToolOperator;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, ops::Range, path::Path};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    task: Task,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    instruction: String,
    intent: Intent,
    skill: Option<String>,
    readback: Option<Readback>,
    #[serde(default)]
    bindings: Vec<Binding>,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Intent {
    Edit,
    ReadOnly,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    pub file: String,
    pub identifier: String,
    pub replacement: String,
    pub scope: Scope,
}

#[derive(Debug, Deserialize, Hash, Eq, PartialEq, Clone)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Scope {
    Function {
        function: String,
    },
    Range {
        first: usize,
        last: usize,
        before: String,
        after: String,
    },
}

pub(super) struct Admission {
    pub instruction: String,
    pub(super) intent: Intent,
    pub skill: Option<SkillEntry>,
    pub(super) bindings: Vec<Binding>,
    pub original: BTreeMap<String, String>,
    pub(super) readback: Option<Readback>,
    pub(super) steps: Vec<Step>,
}

impl Admission {
    pub fn load(root: &Path, input: &str) -> Result<Self> {
        // Plain instructions use the edit command's policy. Only the operator's
        // initial task can select a skill or a different intent.
        let mut task = if super::EditLoop::has_policy(input) {
            toml::from_str::<Policy>(input)
                .context("Invalid task policy")?
                .task
        } else {
            Task {
                intent: Intent::Edit,
                instruction: input.into(),
                skill: None,
                readback: None,
                bindings: Vec::new(),
            }
        };
        ensure!(
            !task.instruction.trim().is_empty(),
            "Missing task instruction"
        );
        let skill = if let Some(name) = task.skill {
            let registry = SkillsRegistry::load(root)?;
            let mut matches = registry.skills.into_iter().filter(|s| s.name == name);
            let entry = matches.next().context("Unknown task skill")?;
            ensure!(
                matches.next().is_none() && !entry.version.trim().is_empty(),
                "Ambiguous skill or missing version"
            );
            ensure!(
                entry.checks.is_empty() || !task.bindings.is_empty(),
                "Missing task bindings"
            );
            if !task.bindings.is_empty() {
                let declares = |kind| entry.checks.iter().any(|check| check.kind == kind);
                ensure!(
                    declares(CheckKind::AbsentIdentifier) && declares(CheckKind::RenameOnly),
                    "Rename requires both absent_identifier and rename_only checks"
                );
            }
            Some(entry)
        } else {
            ensure!(task.bindings.is_empty(), "Bindings require a skill");
            None
        };
        let readback = task.readback.or_else(|| {
            numbered_reads(&task.instruction, &task.bindings).then_some(Readback::BetweenSteps)
        });
        ensure!(
            readback.is_none() || !task.bindings.is_empty(),
            "Ordered reads require task bindings"
        );
        let mut steps: Vec<Step> = Vec::new();
        let op = ToolOperator::new(root.into());
        let mut original = BTreeMap::new();
        let mut words = std::borrow::Cow::Borrowed(task.instruction.as_str());
        for binding in &task.bindings {
            ensure!(
                !binding.file.is_empty() && names_file(&task.instruction, &binding.file),
                "Instruction must name file {}",
                binding.file
            );
            // Check both rename operands independently of the file name.
            words = std::borrow::Cow::Owned(words.replace(&binding.file, " "));
        }
        for binding in &mut task.bindings {
            for value in [&binding.identifier, &binding.replacement] {
                ensure!(
                    names_identifier(&words, value),
                    "Instruction must name identifier {value}"
                );
            }
            ensure!(
                task.intent == Intent::Edit,
                "Rename bindings require edit intent"
            );
            ensure!(
                binding.file.ends_with(".rs") && binding.file == binding.file.trim(),
                "Expected a relative Rust path"
            );
            ensure!(
                valid_name(&binding.identifier)
                    && valid_name(&binding.replacement)
                    && binding.identifier != binding.replacement,
                "Invalid rename identifiers"
            );
            binding.file = op.workspace_key(&binding.file)?;
            let source = match original.entry(binding.file.clone()) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(op.read_file(&binding.file)?)
                }
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            };
            let tree = parse(source)?;
            let scope = binding.scope.resolve(source, true, &tree)?;
            let mut hits = super::native::identifiers(source, binding, scope, &tree).peekable();
            if hits.peek().is_none() {
                let location = match &binding.scope {
                    Scope::Function { function } => format!("function {function}"),
                    Scope::Range { first, last, .. } => format!("lines {first}-{last}"),
                };
                anyhow::bail!(
                    "Missing identifier {} in {} ({location})",
                    binding.identifier,
                    binding.file
                );
            }
            if readback.is_some() {
                steps.push(Step::new(hits)?);
            }
        }
        for (index, step) in steps.iter().enumerate() {
            ensure!(
                steps[..index]
                    .iter()
                    .enumerate()
                    .all(
                        |(j, earlier)| task.bindings[j].file != task.bindings[index].file
                            || step.offsets.is_disjoint(&earlier.offsets)
                    ),
                "Ordered steps share a rename target"
            );
        }
        Ok(Self {
            readback,
            steps,
            instruction: task.instruction,
            intent: task.intent,
            skill,
            bindings: task.bindings,
            original,
        })
    }

    pub fn description(&self) -> String {
        match &self.skill {
            Some(skill) if !skill.checks.is_empty() => {
                let names = skill
                    .checks
                    .iter()
                    .map(|check| match check.kind {
                        CheckKind::AbsentIdentifier => "absent_identifier",
                        CheckKind::RenameOnly => "rename_only",
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} {} requires {names}.", skill.name, skill.version)
            }
            _ => "This task uses the default verification policy.".into(),
        }
    }
}

fn names_identifier(text: &str, value: &str) -> bool {
    text.split(|c: char| c != '_' && !c.is_alphanumeric())
        .any(|word| word == value)
}

// Older task records have no readback field. Recognize only a complete,
// numbered list of the declared bindings that names the workspace read tool.
fn numbered_reads(text: &str, bindings: &[Binding]) -> bool {
    if bindings.len() < 2 || !names_identifier(text, "read_file") {
        return false;
    }
    let mut rows = text.lines().filter_map(|line| {
        let (number, body) = line.trim_start().split_once(['.', ')'])?;
        Some((number.parse::<usize>().ok()?, body))
    });
    bindings.iter().enumerate().all(|(i, b)| {
        rows.next().is_some_and(|(number, line)| {
            let names = line.replace(&b.file, " ");
            number == i + 1
                && names_file(line, &b.file)
                && names_identifier(&names, &b.identifier)
                && names_identifier(&names, &b.replacement)
        })
    }) && rows.next().is_none()
}

fn names_file(text: &str, path: &str) -> bool {
    let path_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '\\' | '.');
    text.match_indices(path).any(|(start, _)| {
        let before = &text[..start];
        let after = &text[start + path.len()..];
        // A sentence may end with the path followed by a full stop.
        let after = after.strip_prefix('.').unwrap_or(after);
        !before.ends_with(path_char) && !after.starts_with(path_char)
    })
}

fn valid_name(value: &str) -> bool {
    value != "_"
        && value.starts_with(|c: char| c == '_' || c.is_alphabetic())
        && value.chars().all(|c| c == '_' || c.is_alphanumeric())
}

pub(super) fn parse(source: &str) -> Result<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_rust::LANGUAGE.into())?;
    let tree = parser
        .parse(source, None)
        .context("Incomplete Rust parse")?;
    ensure!(!tree.root_node().has_error(), "Unresolved Rust syntax");
    Ok(tree)
}

impl Scope {
    pub fn resolve(
        &self,
        source: &str,
        admission: bool,
        tree: &tree_sitter::Tree,
    ) -> Result<Range<usize>> {
        match self {
            Self::Function { function } => {
                let mut found = None;
                let mut stack = vec![tree.root_node()];
                while let Some(node) = stack.pop() {
                    if node.kind() == "function_item" && matches_name(node, source, function) {
                        ensure!(found.is_none(), "Ambiguous function {function}");
                        found = Some(node.byte_range());
                    }
                    stack.extend(node.named_children(&mut node.walk()));
                }
                found.with_context(|| format!("Missing function {function}"))
            }
            Self::Range {
                first,
                last,
                before,
                after,
            } => {
                let lines: Vec<_> = source.split_inclusive('\n').collect();
                let locate = |anchor: &str| -> Result<usize> {
                    let mut hits = lines
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.trim_end_matches(['\r', '\n']) == anchor);
                    let (index, _) = hits.next().context("Missing range anchor")?;
                    ensure!(hits.next().is_none(), "Ambiguous range anchor");
                    Ok(index)
                };
                let start = locate(before)? + 1;
                let end = locate(after)?;
                ensure!(
                    start < end && (!admission || (start + 1 == *first && end == *last)),
                    "Invalid anchored range"
                );
                let offset = |i: usize| lines[..i].iter().map(|s| s.len()).sum();
                Ok(offset(start)..offset(end))
            }
        }
    }
}

fn matches_name(mut node: tree_sitter::Node, source: &str, requested: &str) -> bool {
    let mut parts = Vec::new();
    loop {
        let field = match node.kind() {
            "impl_item" => Some("type"),
            "function_item" | "mod_item" | "trait_item" => Some("name"),
            _ => None,
        };
        if let Some(name) = field.and_then(|key| node.child_by_field_name(key)) {
            parts.push(&source[name.byte_range()]);
        }
        let Some(outer) = node.parent() else { break };
        node = outer;
    }
    if !requested.contains("::") {
        return parts.first() == Some(&requested);
    }
    parts.reverse();
    parts.join("::") == requested
}
