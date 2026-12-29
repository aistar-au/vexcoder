use crate::skills::{SkillEntry, SkillsRegistry};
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
    intent: Intent,
    skill: Option<String>,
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
    pub(super) intent: Intent,
    pub skill: Option<SkillEntry>,
    pub(super) bindings: Vec<Binding>,
    pub original: BTreeMap<String, String>,
}

impl Admission {
    pub fn load(root: &Path, input: &str) -> Result<Self> {
        // Plain instructions use the edit command's policy. Only the operator's
        // initial task can select a skill or a different intent.
        let task = if input.trim_start().starts_with("[task]") {
            toml::from_str::<Policy>(input)
                .context("Invalid task policy")?
                .task
        } else {
            Task {
                intent: Intent::Edit,
                skill: None,
                bindings: Vec::new(),
            }
        };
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
            Some(entry)
        } else {
            ensure!(task.bindings.is_empty(), "Bindings require a skill");
            None
        };
        let op = ToolOperator::new(root.into());
        let mut original = BTreeMap::new();
        for binding in &task.bindings {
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
            let source = match original.entry(binding.file.clone()) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(op.read_file(&binding.file)?)
                }
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            };
            binding.scope.resolve(source, true, &parse(source)?)?;
        }
        Ok(Self {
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
                        crate::skills::CheckKind::AbsentIdentifier => "absent_identifier",
                        crate::skills::CheckKind::RenameOnly => "rename_only",
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} {} requires {names}.", skill.name, skill.version)
            }
            _ => "File checks not declared.".into(),
        }
    }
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
        let Some(parent) = node.parent() else { break };
        node = parent;
    }
    if !requested.contains("::") {
        return parts.first() == Some(&requested);
    }
    parts.reverse();
    parts.join("::") == requested
}
