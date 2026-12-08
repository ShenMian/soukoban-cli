//! Searching directories for levels.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use serde::Serialize;
use soukoban::prelude::*;

use crate::core::{Cancellation, input::SelectedLevel, with_hint};

/// A matching level found in the directory.
#[derive(Serialize)]
pub struct Match {
    /// The path of the file, relative to the search root when possible.
    pub file: String,
    /// The 1-based index of the level in the file.
    pub index: usize,
    /// The title of the level.
    pub title: Option<String>,
    /// The metadata of the level.
    pub metadata: BTreeMap<String, String>,
}

/// The outcome of searching a directory.
pub struct SearchOutcome {
    /// The matches of every query, in query order.
    pub matches: Vec<Vec<Match>>,
    /// The summary of the search.
    pub summary: Summary,
    /// Non-fatal problems encountered while searching.
    pub warnings: Vec<String>,
    /// Whether the search was interrupted.
    pub interrupted: bool,
}

/// Counts and elapsed time of a search.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    /// The number of queries.
    pub patterns: usize,
    /// The number of files read successfully.
    pub files: usize,
    /// The number of levels parsed successfully.
    pub levels: usize,
    /// The number of matches.
    pub matches: usize,
    /// The number of files that could not be read.
    pub skipped_files: usize,
    /// The number of levels that could not be parsed.
    pub skipped_levels: usize,
}

/// Indexes the canonicalized query maps by position in `queries`.
pub fn build_index(queries: &[SelectedLevel]) -> FxHashMap<Map, Vec<usize>> {
    let mut index: FxHashMap<Map, Vec<usize>> = FxHashMap::default();
    for (query_index, query) in queries.iter().enumerate() {
        let map = canonical_map(query.level.map());
        index.entry(map).or_default().push(query_index);
    }
    index
}

/// Searches the directory for the indexed maps.
pub fn search_directory(
    dir: &Path,
    query_count: usize,
    index: &FxHashMap<Map, Vec<usize>>,
    cancel: &Cancellation,
) -> anyhow::Result<SearchOutcome> {
    let (paths, mut warnings) = xsb_files(dir, cancel)?;
    let mut matches = (0..query_count).map(|_| Vec::new()).collect::<Vec<_>>();
    let mut summary = Summary {
        patterns: query_count,
        ..Summary::default()
    };
    let mut interrupted = cancel.is_requested();

    'files: for path in paths {
        if interrupted || cancel.is_requested() {
            interrupted = true;
            break;
        }

        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                summary.skipped_files += 1;
                warnings.push(format!("skipped `{}`: {error}", path.display()));
                continue;
            }
        };
        summary.files += 1;
        let file = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .display()
            .to_string();

        for (level_index, level) in Level::load_from_str(&text).enumerate() {
            if cancel.is_requested() {
                interrupted = true;
                break 'files;
            }
            let level = match level {
                Ok(level) => level,
                Err(error) => {
                    summary.skipped_levels += 1;
                    warnings.push(format!(
                        "skipped level {} of `{file}`: {error}",
                        level_index + 1
                    ));
                    continue;
                }
            };
            summary.levels += 1;

            let map = canonical_map(level.map());
            let Some(query_indexes) = index.get(&map) else {
                continue;
            };

            for &query in query_indexes {
                matches[query].push(Match {
                    file: file.clone(),
                    index: level_index + 1,
                    title: level.metadata().get("title").cloned(),
                    metadata: level.metadata().clone(),
                });
                summary.matches += 1;
            }
        }
    }

    Ok(SearchOutcome {
        matches,
        summary,
        warnings,
        interrupted,
    })
}

/// Returns every `.xsb` file below `root`, sorted by path.
fn xsb_files(root: &Path, cancel: &Cancellation) -> anyhow::Result<(Vec<PathBuf>, Vec<String>)> {
    let metadata = fs::metadata(root)
        .with_context(|| format!("failed to read directory `{}`", root.display()))
        .map_err(|error| with_hint(error, "check the directory path"))?;
    if !metadata.is_dir() {
        return Err(with_hint(
            anyhow::anyhow!("`{}` is not a directory", root.display()),
            "pass a directory containing `.xsb` files",
        ));
    }

    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let mut pending = vec![root.to_path_buf()];

    while let Some(dir) = pending.pop() {
        if cancel.is_requested() {
            return Ok((files, warnings));
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if dir == root => {
                return Err(anyhow::Error::new(error)
                    .context(format!("failed to read directory `{}`", dir.display())));
            }
            Err(error) => {
                warnings.push(format!("skipped directory `{}`: {error}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            if cancel.is_requested() {
                return Ok((files, warnings));
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    warnings.push(format!("skipped entry in `{}`: {error}", dir.display()));
                    continue;
                }
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    warnings.push(format!("skipped `{}`: {error}", path.display()));
                    continue;
                }
            };
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("xsb"))
            {
                files.push(path);
            }
        }
    }

    files.sort();
    Ok((files, warnings))
}

/// Returns the canonical form of a map.
fn canonical_map(map: &Map) -> Map {
    let mut map = map.clone();
    map.canonicalize();
    map
}
