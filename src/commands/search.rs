//! The `search` command.

use std::{
    process::ExitCode,
    time::{Duration, Instant},
};

use crate::{
    app::Ctx,
    core::{
        describe_count,
        input::{self, Input, LevelSpec, SelectedLevel},
        search::{self, SearchOutcome},
    },
    error::Result,
    ui::{
        render::format_elapsed,
        report,
        table::{self, Align, Cell, Column, Table},
    },
};

/// Find levels in the `.xsb` files of a directory.
#[derive(clap::Args)]
pub struct Args {
    /// Level file to search for, or `-` to read from stdin.
    pub input: Input,

    /// Directory to search recursively for `.xsb` files.
    #[arg(short, long, value_name = "DIR", default_value = ".")]
    pub dir: std::path::PathBuf,

    /// Levels of the input to search for, 1-based: `3`, `1..5`, `2,7,9`, or
    /// `all`.
    #[arg(
        short,
        long,
        value_name = "SPEC",
        default_value = "all",
        value_parser = input::parse_level_spec
    )]
    pub level: LevelSpec,
}

/// Runs the `search` command.
pub fn run(args: &Args, ctx: &mut Ctx) -> Result<ExitCode> {
    let queries = input::load_levels(&args.input, &args.level)?;
    let index = search::build_index(&queries);
    let started = Instant::now();
    let outcome = search::search_directory(&args.dir, queries.len(), &index, &ctx.cancel)?;
    let elapsed = started.elapsed();
    render_results(ctx, &queries, &outcome, elapsed)?;

    ctx.finish(outcome.interrupted)
}

/// Writes the results of the run.
fn render_results(
    ctx: &mut Ctx,
    queries: &[SelectedLevel],
    outcome: &SearchOutcome,
    elapsed: Duration,
) -> Result<()> {
    if ctx.ui.is_json() {
        let body = report::SearchBody::new(
            queries,
            &outcome.matches,
            &outcome.summary,
            &outcome.warnings,
            elapsed,
        );
        report::write(&mut ctx.ui, "search", &body)?;
        return Ok(());
    }

    let theme = *ctx.ui.theme();
    for warning in &outcome.warnings {
        ctx.ui.warning(warning)?;
    }

    let mut table = Table::new([
        Column::new("#", Align::Right),
        Column::new("Query", Align::Left).shrinkable(),
        Column::new("File", Align::Left).shrinkable(),
        Column::new("Level", Align::Right),
        Column::new("Title", Align::Left).shrinkable(),
    ]);
    for (query, entries) in queries.iter().zip(&outcome.matches) {
        if entries.is_empty() {
            table.push_row([
                Cell::new(query.number().to_string()),
                Cell::new(query.title.as_str()),
                Cell::new("no match"),
                Cell::new("-"),
                Cell::new("-"),
            ]);
            continue;
        }
        for (position, entry) in entries.iter().enumerate() {
            let first = position == 0;
            table.push_row([
                Cell::new(if first {
                    query.number().to_string()
                } else {
                    String::new()
                }),
                Cell::new(if first { query.title.as_str() } else { "" }),
                Cell::new(entry.file.as_str()),
                Cell::new(entry.index.to_string()),
                Cell::new(entry.title.as_deref().unwrap_or("-")),
            ]);
        }
    }
    table.render(ctx.ui.out(), &theme, table::terminal_width())?;

    let mut parts = vec![
        describe_count(outcome.summary.patterns, "pattern", "patterns"),
        describe_count(outcome.summary.files, "file", "files"),
        describe_count(outcome.summary.levels, "level", "levels"),
        describe_count(outcome.summary.matches, "match", "matches"),
    ];
    if outcome.summary.skipped_files > 0 {
        parts.push(describe_count(
            outcome.summary.skipped_files,
            "skipped file",
            "skipped files",
        ));
    }
    if outcome.summary.skipped_levels > 0 {
        parts.push(describe_count(
            outcome.summary.skipped_levels,
            "skipped level",
            "skipped levels",
        ));
    }
    parts.push(format_elapsed(elapsed));

    let style = theme.muted;
    let sep = theme.glyphs.separator;
    writeln!(ctx.ui.err(), "{style}{}{style:#}", parts.join(sep))?;
    Ok(())
}
