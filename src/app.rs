//! Application setup, dispatch, and top level error handling.

use std::{
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::Context as _;
use ctrlc::Error as CtrlcError;

use crate::{
    cli::{Cli, Command, Format, GlobalArgs, ProgressChoice},
    commands::{search, solve},
    core::Cancellation,
    error::{self, EXIT_INTERRUPT},
    ui::{ProgressMode, Ui, UiSettings, theme::Glyphs},
};

/// Runs the application and returns the process exit code.
pub fn run(cli: &Cli) -> ExitCode {
    let mut ctx = match Ctx::new(&cli.global) {
        Ok(ctx) => ctx,
        Err(error) => {
            let mut ui = build_ui(&cli.global);
            return fail(&error, &mut ui);
        }
    };
    match dispatch(&cli.command, &mut ctx) {
        Ok(code) => code,
        Err(error) => fail(&error, &mut ctx.ui),
    }
}

/// The application context shared by all commands.
pub struct Ctx {
    /// The output facade.
    pub ui: Ui,
    /// The cancellation flag shared by all long running operations.
    pub cancel: Cancellation,
}

impl Ctx {
    /// Builds the context from the global options and installs the interrupt
    /// handler.
    pub fn new(global: &GlobalArgs) -> anyhow::Result<Self> {
        let ui = build_ui(global);
        let cancel = Cancellation::default();
        install_handler(&cancel).context("failed to install the ctrl+c handler")?;
        Ok(Self { ui, cancel })
    }

    /// Reports interruption if needed and returns the process exit code.
    pub fn finish(&mut self, interrupted: bool) -> error::Result<ExitCode> {
        if interrupted {
            if !self.ui.is_json() {
                self.ui.warning("interrupted")?;
            }
            return Ok(ExitCode::from(EXIT_INTERRUPT));
        }
        Ok(ExitCode::from(error::EXIT_SUCCESS))
    }
}

fn build_ui(global: &GlobalArgs) -> Ui {
    Ui::stdout(UiSettings {
        json: global.format == Format::Json,
        verbose: global.verbose,
        progress: match global.progress {
            ProgressChoice::Auto => ProgressMode::Auto,
            ProgressChoice::Always => ProgressMode::Always,
            ProgressChoice::Never => ProgressMode::Never,
        },
        color: global.color.into(),
        glyphs: if global.ascii {
            Glyphs::Ascii
        } else {
            Glyphs::Unicode
        },
    })
}

fn install_handler(cancel: &Cancellation) -> Result<(), CtrlcError> {
    static INTERRUPTED: AtomicBool = AtomicBool::new(false);

    let flag = Arc::clone(&cancel.0);
    ctrlc::set_handler(move || {
        // The first interrupt requests a graceful stop, the second one exits
        // immediately so the process cannot get stuck.
        if INTERRUPTED.swap(true, Ordering::SeqCst) {
            std::process::exit(i32::from(EXIT_INTERRUPT));
        }
        flag.store(true, Ordering::SeqCst);
    })
}

fn dispatch(command: &Command, ctx: &mut Ctx) -> anyhow::Result<ExitCode> {
    match command {
        Command::Solve(args) => solve::run(args, ctx),
        Command::Search(args) => search::run(args, ctx),
    }
}

fn fail(error: &anyhow::Error, ui: &mut Ui) -> ExitCode {
    if error::is_broken_pipe(error) {
        return ExitCode::from(error::EXIT_SUCCESS);
    }
    let theme = *ui.theme();
    let _ = error::render(ui.err(), &theme, error);
    ExitCode::from(error::EXIT_ERROR)
}
