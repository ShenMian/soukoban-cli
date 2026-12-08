//! JSON documents shared by the commands.

use std::{collections::BTreeMap, io, time::Duration};

use serde::Serialize;
use soukoban::prelude::*;

use crate::{
    core::{
        input::SelectedLevel,
        search::{Match, Summary as SearchCounts},
        solve::{SearchStats, SolveStatus},
    },
    ui::{Ui, render::SolveView},
};

/// The version of the JSON output schema.
pub const SCHEMA_VERSION: u32 = 1;

/// The document shell shared by all commands.
#[derive(Serialize)]
struct Document<'a, T> {
    schema: u32,
    command: &'a str,
    #[serde(flatten)]
    body: T,
}

/// Writes a JSON document to stdout when the JSON format is selected.
pub fn write<T: Serialize>(ui: &mut Ui, command: &str, body: &T) -> io::Result<()> {
    ui.json(&Document {
        schema: SCHEMA_VERSION,
        command,
        body,
    })
}

/// Converts a duration to milliseconds, rounded to microsecond precision.
pub fn elapsed_ms(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

/// The JSON body of the `solve` command.
#[derive(Serialize)]
pub struct SolveBody<'a> {
    results: Vec<SolveEntry<'a>>,
    summary: SolveSummary,
}

impl<'a> SolveBody<'a> {
    /// Builds the body from the solved levels and the run time.
    pub fn new(
        views: &'a [SolveView<'a>],
        elapsed: Duration,
        algorithm: &'static str,
        strategy: &'static str,
    ) -> Self {
        let results = views
            .iter()
            .map(|view| SolveEntry {
                index: view.number,
                title: view.title,
                status: match view.outcome {
                    SolveStatus::AlreadySolved | SolveStatus::Solved { .. } => "solved",
                    SolveStatus::NoSolution { .. } => "unsolved",
                    SolveStatus::Timeout { .. } => "timeout",
                },
                metadata: view.metadata,
                solution: match view.outcome {
                    SolveStatus::AlreadySolved => Some(Solution::default()),
                    SolveStatus::Solved { actions, .. } => Some(Solution::from_actions(actions)),
                    SolveStatus::NoSolution { .. } | SolveStatus::Timeout { .. } => None,
                },
                search: view
                    .outcome
                    .stats()
                    .map(|stats| Search::new(stats, algorithm, strategy)),
            })
            .collect();
        Self {
            results,
            summary: SolveSummary {
                levels: views.len(),
                solved: views.iter().filter(|view| view.outcome.is_solved()).count(),
                elapsed_ms: elapsed_ms(elapsed),
            },
        }
    }
}

/// A level result in the JSON output.
#[derive(Serialize)]
struct SolveEntry<'a> {
    index: usize,
    title: &'a str,
    status: &'static str,
    metadata: &'a BTreeMap<String, String>,
    solution: Option<Solution>,
    search: Option<Search>,
}

/// A solution in the JSON output.
#[derive(Default, Serialize)]
struct Solution {
    lurd: String,
    moves: usize,
    pushes: usize,
    box_lines: i32,
    box_changes: i32,
    pushing_sessions: i32,
    player_lines: i32,
}

impl Solution {
    fn from_actions(actions: &Actions) -> Self {
        let secondary = actions.secondary_values();
        Self {
            lurd: actions.to_string(),
            moves: actions.moves(),
            pushes: actions.shifts(),
            box_lines: secondary.box_lines,
            box_changes: secondary.box_changes,
            pushing_sessions: secondary.pushing_sessions,
            player_lines: secondary.player_lines,
        }
    }
}

/// Search statistics in the JSON output.
#[derive(Serialize)]
struct Search {
    algorithm: &'static str,
    strategy: &'static str,
    expansions: u64,
    elapsed_ms: f64,
}

impl Search {
    fn new(stats: SearchStats, algorithm: &'static str, strategy: &'static str) -> Self {
        Self {
            algorithm,
            strategy,
            expansions: stats.expansions,
            elapsed_ms: elapsed_ms(stats.elapsed),
        }
    }
}

/// The summary of a solve run in the JSON output.
#[derive(Serialize)]
struct SolveSummary {
    levels: usize,
    solved: usize,
    elapsed_ms: f64,
}

/// The JSON body of the `search` command.
#[derive(Serialize)]
pub struct SearchBody<'a> {
    results: Vec<SearchEntry<'a>>,
    summary: SearchSummary<'a>,
    warnings: &'a [String],
}

impl<'a> SearchBody<'a> {
    /// Builds the body from the queries, matches, counts, and run time.
    pub fn new(
        queries: &'a [SelectedLevel],
        matches: &'a [Vec<Match>],
        summary: &'a SearchCounts,
        warnings: &'a [String],
        elapsed: Duration,
    ) -> Self {
        Self {
            results: queries
                .iter()
                .zip(matches)
                .map(|(query, matches)| SearchEntry {
                    index: query.number(),
                    title: &query.title,
                    matches,
                })
                .collect(),
            summary: SearchSummary {
                counts: summary,
                elapsed_ms: elapsed_ms(elapsed),
            },
            warnings,
        }
    }
}

/// A query result in the JSON output.
#[derive(Serialize)]
struct SearchEntry<'a> {
    index: usize,
    title: &'a str,
    matches: &'a [Match],
}

/// The summary of a search run in the JSON output.
#[derive(Serialize)]
struct SearchSummary<'a> {
    #[serde(flatten)]
    counts: &'a SearchCounts,
    elapsed_ms: f64,
}
