# Architecture

`soukoban-cli` is a single package with three layers:

```text
cli (main, app, cli, commands, error)
  -> ui (theme, table, render, report, progress)
    -> core (input, solve, search)
```

## Layers

- `core` owns level input and selection, solver orchestration, and directory
  search. It does not depend on the terminal, clap, or process exit codes.
- `ui` owns terminal output, tables, themes, progress, error rendering, and JSON
  documents. It depends only on `core`.
- `cli` owns clap definitions, application assembly, signal handling, exit
  codes, and command orchestration.

## Rules

- `core` must not import `crate::{app, cli, commands, ui}` or `clap`,
  `anstream`, `indicatif`, `console`, or call `process::exit`.
- `ui` must not import `crate::{app, cli, commands}` or `clap`.
- Only the CLI layer decides exit codes.
- Human output and JSON documents are built from the same domain results; keep
  them in sync.

## Flow

1. `main` parses `Cli` and calls `app::run`.
2. `app` builds `Ctx` (a `Ui` and a `Cancellation`) and installs the Ctrl+C
   handler.
3. A command loads levels through `core::input::load_levels`.
4. `core::solve` or `core::search` produces domain results; no terminal code
   runs here.
5. The command renders human output with `ui::render` / `ui::table` or writes
   JSON with `ui::report`.
6. `Ctx::finish` maps interruption to the exit code.

## Adding a command

1. Add an `Args` struct and a `run` function under `src/commands/`.
2. Add the subcommand variant to `cli::Command`.
3. Keep domain logic in `core` and rendering in `ui`.
4. Add JSON DTOs and a constructor in `ui::report`.
5. Add integration tests under `tests/` and update snapshots only for
   intentional output changes.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
scc src
```
