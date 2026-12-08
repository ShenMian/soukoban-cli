//! The `solve` command.

use std::{
    process::ExitCode,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    app::Ctx,
    cli::{Algorithm, Strategy},
    core::{
        input::{self, Input, LevelSpec, SelectedLevel},
        solve::{self, SolveOptions, SolveStatus, resolve_jobs},
    },
    error::Result,
    ui::{
        progress::Progress,
        render::{self, SolveSummary, SolveView},
        report,
    },
};

/// Search for a solution to a level.
#[derive(clap::Args)]
pub struct Args {
    /// Level file to solve, or `-` to read from stdin.
    pub input: Input,

    /// Levels to solve, 1-based: `3`, `1..5`, `2,7,9`, or `all`.
    #[arg(
        short,
        long,
        value_name = "SPEC",
        default_value = "all",
        value_parser = input::parse_level_spec
    )]
    pub level: LevelSpec,

    /// Search algorithm.
    #[arg(short, long, value_name = "ALG", value_enum, default_value_t = Algorithm::Astar)]
    pub algorithm: Algorithm,

    /// Search strategy.
    #[arg(short, long, value_name = "STRAT", value_enum, default_value_t = Strategy::Quick)]
    pub strategy: Strategy,

    /// Time limit per level; a missing unit is interpreted as seconds.
    #[arg(long, value_name = "DURATION", value_parser = crate::cli::parse_duration)]
    pub timeout: Option<Duration>,

    /// Solve up to N levels in parallel; `0` uses all available cores.
    #[arg(short = 'j', long, value_name = "N", default_value_t = 1)]
    pub jobs: usize,
}

/// Runs the `solve` command.
pub fn run(args: &Args, ctx: &mut Ctx) -> Result<ExitCode> {
    let selected = input::load_levels(&args.input, &args.level)?;
    let jobs = resolve_jobs(args.jobs).min(selected.len());
    let options = SolveOptions {
        algorithm: args.algorithm.into(),
        strategy: args.strategy.into(),
        timeout: args.timeout,
    };
    let started = Instant::now();
    let (processed, interrupted) = if jobs > 1 {
        solve_in_parallel(ctx, &selected, jobs, &options)?
    } else {
        solve_in_sequence(ctx, &selected, &options)?
    };
    let elapsed = started.elapsed();

    render_results(args, ctx, &processed, selected.len(), elapsed)?;

    ctx.finish(interrupted)
}

/// Solves the selected levels one after another.
fn solve_in_sequence<'a>(
    ctx: &mut Ctx,
    selected: &'a [SelectedLevel],
    options: &SolveOptions,
) -> Result<(Vec<Processed<'a>>, bool)> {
    let total = selected.len();
    let bar = Progress::new(&ctx.ui, total as u64, 1);
    let line = bar.level_line(0);
    let mut processed = Vec::with_capacity(total);
    let mut interrupted = false;

    for entry in selected {
        if ctx.cancel.is_requested() {
            interrupted = true;
            break;
        }
        // Levels that are already solved do not start a search, so their
        // statistics are never reported.
        let mut reporter = bar.begin_level(line.as_ref(), entry.number());
        let Some(outcome) = solve::solve_level(&entry.level, options, &ctx.cancel, &mut reporter)?
        else {
            interrupted = true;
            break;
        };
        if matches!(outcome, SolveStatus::Solved { .. }) {
            bar.suspend(|| ctx.ui.debug("solution replay verified"))?;
        }
        bar.set_completed(processed.len() as u64 + 1);
        processed.push(Processed { entry, outcome });
    }
    bar.finish();
    Ok((processed, interrupted))
}

/// Solves the selected levels with `jobs` worker threads.
///
/// The workers take levels from a shared queue and send their outcomes to this
/// thread, which keeps the results in selection order, so that neither the
/// table nor the JSON document depend on which level finishes first.
fn solve_in_parallel<'a>(
    ctx: &mut Ctx,
    selected: &'a [SelectedLevel],
    jobs: usize,
    options: &SolveOptions,
) -> Result<(Vec<Processed<'a>>, bool)> {
    let total = selected.len();
    let bar = Progress::new(&ctx.ui, total as u64, jobs);
    let cancel = ctx.cancel.clone();
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    let mut slots = (0..total)
        .map(|_| None)
        .collect::<Vec<Option<Processed<'a>>>>();
    let mut completed = 0u64;
    let mut failure: Option<anyhow::Error> = None;

    thread::scope(|scope| {
        for worker in 0..jobs {
            let sender = sender.clone();
            let cancel = cancel.clone();
            let bar = &bar;
            let next = &next;
            scope.spawn(move || {
                // The line of this worker; it is removed when the worker runs
                // out of levels or is cancelled.
                let line = bar.level_line(worker);
                while !cancel.is_requested() {
                    let position = next.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = selected.get(position) else {
                        break;
                    };
                    let mut reporter = bar.begin_level(line.as_ref(), entry.number());
                    let outcome =
                        match solve::solve_level(&entry.level, options, &cancel, &mut reporter) {
                            Ok(Some(outcome)) => outcome,
                            // Stopped by the user; the level is not reported.
                            Ok(None) => break,
                            Err(error) => {
                                // The collector reports the error and stops the
                                // remaining workers.
                                let _ = sender.send(Err(error));
                                break;
                            }
                        };
                    if sender.send(Ok((position, outcome))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);

        for message in receiver {
            match message {
                Ok((position, outcome)) => {
                    if failure.is_some() {
                        continue;
                    }
                    if matches!(outcome, SolveStatus::Solved { .. })
                        && let Err(error) = bar.suspend(|| ctx.ui.debug("solution replay verified"))
                    {
                        failure = Some(error.into());
                        cancel.request();
                        continue;
                    }
                    slots[position] = Some(Processed {
                        entry: &selected[position],
                        outcome,
                    });
                    completed += 1;
                    bar.set_completed(completed);
                }
                Err(error) => {
                    // Stop the remaining workers; their levels are not
                    // reported.
                    failure.get_or_insert(error);
                    cancel.request();
                }
            }
        }
    });
    bar.finish();

    if let Some(error) = failure {
        return Err(error);
    }
    let interrupted = completed < total as u64;
    Ok((slots.into_iter().flatten().collect(), interrupted))
}

/// A processed level of the current run.
struct Processed<'a> {
    entry: &'a SelectedLevel,
    outcome: SolveStatus,
}

/// Writes the results of the run.
fn render_results(
    args: &Args,
    ctx: &mut Ctx,
    processed: &[Processed<'_>],
    total: usize,
    elapsed: Duration,
) -> Result<()> {
    let views = processed
        .iter()
        .map(|item| SolveView {
            number: item.entry.number(),
            title: &item.entry.title,
            map: item.entry.level.map(),
            metadata: item.entry.level.metadata(),
            outcome: &item.outcome,
        })
        .collect::<Vec<_>>();

    if ctx.ui.is_json() {
        let body = report::SolveBody::new(&views, elapsed, args.algorithm.id(), args.strategy.id());
        report::write(&mut ctx.ui, "solve", &body)?;
        return Ok(());
    }

    let theme = *ctx.ui.theme();
    if total == 1 && !views.is_empty() {
        render::solve_detail(
            ctx.ui.out(),
            &theme,
            &views[0],
            args.algorithm.display_name(),
            args.strategy.id(),
            args.timeout,
        )?;
        return Ok(());
    }

    if !views.is_empty() {
        render::solve_table(ctx.ui.out(), &theme, &views)?;
        render::solve_summary(
            ctx.ui.err(),
            &theme,
            &SolveSummary {
                processed: views.len(),
                total,
                solved: views.iter().filter(|view| view.outcome.is_solved()).count(),
                expansions: views
                    .iter()
                    .filter_map(|view| view.outcome.stats().map(|stats| stats.expansions))
                    .sum(),
                elapsed,
            },
        )?;
    }
    Ok(())
}
