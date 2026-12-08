//! Solving levels with the soukoban solver.

use std::{
    num::NonZero,
    thread,
    time::{Duration, Instant},
};

use soukoban::{
    prelude::*,
    solver::{Node, Observer, Solver},
};

use crate::core::{Cancellation, with_hint};

/// The outcome of solving a single level.
pub enum SolveStatus {
    /// The level was already solved before the search started.
    AlreadySolved,
    /// A solution was found.
    Solved {
        /// The solution actions.
        actions: Actions,
        /// The search statistics.
        stats: SearchStats,
    },
    /// The search proved that there is no solution.
    NoSolution {
        /// The search statistics.
        stats: SearchStats,
    },
    /// The search was stopped because the time limit was reached.
    Timeout {
        /// The search statistics.
        stats: SearchStats,
    },
}

impl SolveStatus {
    /// Returns `true` if the level is solved, whether before or during search.
    pub const fn is_solved(&self) -> bool {
        matches!(self, Self::AlreadySolved | Self::Solved { .. })
    }

    /// Returns the search statistics if a search was performed.
    pub const fn stats(&self) -> Option<SearchStats> {
        match self {
            Self::AlreadySolved => None,
            Self::Solved { stats, .. } | Self::NoSolution { stats } | Self::Timeout { stats } => {
                Some(*stats)
            }
        }
    }
}

/// Statistics of a level search.
#[derive(Clone, Copy, Debug)]
pub struct SearchStats {
    /// The number of nodes expanded by the search.
    pub expansions: u64,
    /// The wall clock time the search took.
    pub elapsed: Duration,
}

/// The options of a level search.
pub struct SolveOptions {
    /// The search algorithm.
    pub algorithm: soukoban::solver::Algorithm,
    /// The search strategy.
    pub strategy: soukoban::solver::Strategy,
    /// The time limit of the search.
    pub timeout: Option<Duration>,
}

/// The observer of a search and the number of nodes it has counted.
pub trait SearchObserver: Observer {
    /// Returns the number of nodes expanded so far.
    fn expansions(&self) -> u64;
}

/// Resolves the `--jobs` option into a number of worker threads.
pub fn resolve_jobs(jobs: usize) -> usize {
    if jobs == 0 {
        thread::available_parallelism().map_or(1, NonZero::get)
    } else {
        jobs
    }
}

/// Solves one level, reporting its progress to `observer`.
///
/// Returns `None` if the search was interrupted.
pub fn solve_level(
    level: &Level,
    options: &SolveOptions,
    cancel: &Cancellation,
    observer: &mut dyn SearchObserver,
) -> anyhow::Result<Option<SolveStatus>> {
    if cancel.is_requested() {
        return Ok(None);
    }
    if level.is_solved() {
        return Ok(Some(SolveStatus::AlreadySolved));
    }

    let solver = Solver::new(level.map().clone(), options.strategy);
    if cancel.is_requested() {
        return Ok(None);
    }

    let deadline = options
        .timeout
        .and_then(|timeout| Instant::now().checked_add(timeout));
    let started = Instant::now();
    let result = {
        let mut observer = (&mut *observer, StopGuard::new(&solver, cancel, deadline));
        solver.search_with_observer(options.algorithm, &mut observer)
    };
    let stats = SearchStats {
        expansions: observer.expansions(),
        elapsed: started.elapsed(),
    };

    match result {
        Ok(actions) => {
            verify_solution(level, &actions)?;
            Ok(Some(SolveStatus::Solved { actions, stats }))
        }
        Err(SearchError::NoSolution) => Ok(Some(SolveStatus::NoSolution { stats })),
        Err(SearchError::Interrupted) => {
            if cancel.is_requested() {
                Ok(None)
            } else {
                Ok(Some(SolveStatus::Timeout { stats }))
            }
        }
    }
}

/// Replays the solution on the level as a defensive check.
fn verify_solution(level: &Level, actions: &Actions) -> anyhow::Result<()> {
    let mut replay = level.clone();
    let valid = replay
        .execute_batch(actions.iter().map(Action::direction))
        .is_ok()
        && replay.is_solved();
    if !valid {
        return Err(with_hint(
            anyhow::anyhow!("the solution returned by the solver is invalid"),
            "this is a bug, please report it",
        ));
    }
    Ok(())
}

/// Stops the solver when the cancellation flag is set or the deadline passes.
struct StopGuard<'a> {
    solver: &'a Solver,
    cancel: &'a Cancellation,
    deadline: Option<Instant>,
    stopped: bool,
}

impl<'a> StopGuard<'a> {
    const fn new(solver: &'a Solver, cancel: &'a Cancellation, deadline: Option<Instant>) -> Self {
        Self {
            solver,
            cancel,
            deadline,
            stopped: false,
        }
    }

    fn check(&mut self) {
        if !self.stopped
            && (self.cancel.is_requested()
                || self
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline))
        {
            self.stopped = true;
            self.solver.request_stop();
        }
    }
}

impl Observer for StopGuard<'_> {
    fn on_node_expanded(&mut self, _node: &Node) {
        self.check();
    }

    fn on_successor(&mut self, _parent: &Node, _child: &Node) {
        self.check();
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr as _;

    use super::*;

    impl SearchObserver for () {
        fn expansions(&self) -> u64 {
            0
        }
    }

    #[test]
    fn resolves_the_jobs_option() {
        assert_eq!(resolve_jobs(1), 1);
        assert_eq!(resolve_jobs(4), 4);
        assert!(
            resolve_jobs(0) >= 1,
            "0 must resolve to a usable core count"
        );
    }

    #[test]
    fn cancelled_searches_are_not_reported() {
        let level = Level::from_str("#####\n#@$.#\n#####").expect("the level is valid");
        let options = SolveOptions {
            algorithm: soukoban::solver::Algorithm::AStar,
            strategy: soukoban::solver::Strategy::Quick,
            timeout: None,
        };
        let cancel = Cancellation::default();
        cancel.request();
        let outcome =
            solve_level(&level, &options, &cancel, &mut ()).expect("cancellation is not an error");
        assert!(outcome.is_none());
    }
}
