use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use super::{SearchMatch, ToolOperator, non_empty_trimmed, path_to_repo_relative_string};
use crate::tools::scan::{Hit, Literal};
use crate::tools::workspace_explore::compile_workspace_glob;
use crate::tools::workspace_ignore::WorkspaceIgnore;

/// Bytes of the matches that `search_content` collects.
const MOST_FOUND: usize = 1024 * 1024;
/// Lines of one file that it looks at. A file can have as many matches as it has letters.
const MOST_LINES: usize = 16 * 1024;

impl ToolOperator {
    pub fn search_files(
        &self,
        query: &str,
        path: Option<&str>,
        max_results: usize,
    ) -> Result<String> {
        let query =
            non_empty_trimmed(query).context("search_files requires a non-empty 'query' field")?;
        let root = self.resolve_optional_path(path)?;
        let max_results = max_results.clamp(1, 200);
        self.search_literal(query, &root, max_results)
    }

    pub(super) fn search_literal(
        &self,
        query: &str,
        root: &Path,
        max_results: usize,
    ) -> Result<String> {
        let literal = Literal::new(query)?;
        let mut results = Vec::new();
        self.visit(root, None, &mut |path| {
            let left = max_results.saturating_add(1) - results.len();
            let (hits, _) = self.hits(&literal, &path, (left, usize::MAX))?;
            if !hits.is_empty() {
                let name = self.to_workspace_relative_display(&path);
                let shown = |hit: Hit| format!("{name}:{}:{}", hit.line, hit.text);
                results.extend(hits.into_iter().map(shown));
            }
            Ok(results.len() <= max_results)
        })?;
        if results.len() > max_results {
            results[max_results] = format!(
                "(only the first {max_results} matches, there are more: narrow query or path, or raise max_results)"
            );
        }

        if results.is_empty() {
            self.nothing_found(query, root, None)
        } else {
            Ok(results.join("\n"))
        }
    }

    /// None of a file that cannot be read or is no text. A call that was stopped is an error.
    fn hits(
        &self,
        literal: &Literal,
        path: &Path,
        most: (usize, usize),
    ) -> Result<(Vec<Hit>, bool)> {
        let hits = literal.hits_within(path, most, &|| self.go_on());
        self.go_on()?;
        Ok(hits.unwrap_or_default())
    }

    fn nothing_found(&self, query: &str, root: &Path, glob: Option<&str>) -> Result<String> {
        let words = self.words_instead(query, root, glob)?;
        Ok(words.unwrap_or_else(|| "No matches found.".to_string()))
    }

    /// Visits the files below `root` whose path has the pattern.
    pub(super) fn visit(
        &self,
        root: &Path,
        path_glob: Option<&str>,
        see: &mut dyn FnMut(PathBuf) -> Result<bool>,
    ) -> Result<()> {
        let glob_matcher = match path_glob.and_then(non_empty_trimmed) {
            Some(pattern) => match compile_workspace_glob(pattern) {
                Some(matcher) => Some(matcher),
                None => return Err(anyhow::anyhow!("invalid path_glob pattern: {pattern:?}")),
            },
            None => None,
        };
        let ignore = WorkspaceIgnore::load(&self.working_dir);
        self.visit_workspace_files(root, &ignore, &mut |path| {
            if let Some(matcher) = glob_matcher.as_ref() {
                let relative = path
                    .strip_prefix(&self.working_dir)
                    .unwrap_or_else(|_| Path::new(""));
                if !matcher.matches(&path_to_repo_relative_string(relative)) {
                    return Ok(true);
                }
            }
            see(path)
        })
    }

    pub fn search_content(&self, query: &str, path_glob: Option<&str>) -> Result<Vec<SearchMatch>> {
        Ok(self.content_matches(query, path_glob)?.0)
    }

    /// The matches in the order of the files, and whether there are more than these.
    fn content_matches(
        &self,
        query: &str,
        path_glob: Option<&str>,
    ) -> Result<(Vec<SearchMatch>, bool)> {
        let query = non_empty_trimmed(query)
            .context("search_content requires a non-empty 'query' field")?;
        let literal = Literal::new(query)?;
        let (mut matches, mut bytes, mut more) = (Vec::new(), 0, false);
        self.visit(&self.working_dir, path_glob, &mut |path| {
            let left = (MOST_LINES, MOST_FOUND - bytes);
            let (hits, cut) = self.hits(&literal, &path, left)?;
            more |= cut;
            for Hit { line, text } in hits {
                bytes += path.as_os_str().len() + text.len();
                matches.push(SearchMatch {
                    file: path.clone(),
                    line_number: line,
                    line_text: text,
                });
            }
            more |= bytes >= MOST_FOUND;
            Ok(bytes < MOST_FOUND)
        })?;

        matches.sort_by(|left, right| {
            left.file
                .cmp(&right.file)
                .then_with(|| left.line_number.cmp(&right.line_number))
        });
        Ok((matches, more))
    }

    /// What `search_content` answers.
    pub(crate) fn search_content_text(
        &self,
        query: &str,
        path_glob: Option<&str>,
    ) -> Result<String> {
        let (matches, more) = self.content_matches(query, path_glob)?;
        if matches.is_empty() {
            return self.nothing_found(query.trim(), &self.working_dir, path_glob);
        }
        let mut told = String::new();
        for SearchMatch {
            file,
            line_number,
            line_text,
        } in &matches
        {
            if !told.is_empty() {
                told.push('\n');
            }
            let name = self.to_workspace_relative_display(file);
            told += &format!("{name}:{line_number}: {line_text}");
        }
        if more {
            let shown = matches.len();
            told += &format!("\n(only {shown} matches, there are more: narrow query or path_glob)");
        }
        Ok(told)
    }

    pub fn find_files(&self, name_glob: &str) -> Result<Vec<std::path::PathBuf>> {
        let pattern = non_empty_trimmed(name_glob)
            .context("find_files requires a non-empty 'name_glob' field")?;
        let Some(matcher) = compile_workspace_glob(pattern) else {
            return Err(anyhow::anyhow!("invalid name_glob pattern: {pattern:?}"));
        };

        let mut results = Vec::new();
        let ignore = WorkspaceIgnore::load(&self.working_dir);
        self.visit_workspace_files(&self.working_dir, &ignore, &mut |path| {
            let relative = path
                .strip_prefix(&self.working_dir)
                .unwrap_or_else(|_| Path::new(""));
            if matcher.matches(&path_to_repo_relative_string(relative)) {
                results.push(path);
            }
            Ok(true)
        })?;

        results.sort();
        Ok(results)
    }
}
