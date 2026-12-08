//! The terminal output facade.

pub mod progress;
pub mod render;
pub mod report;
pub mod table;
pub mod theme;

use std::{
    fmt::Display,
    io::{self, Write as _},
};

use anstream::{AutoStream, ColorChoice};
use serde::Serialize;

use theme::{Glyphs, Theme};

/// When to show search progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressMode {
    /// Show progress when stderr is a terminal.
    Auto,
    /// Always show progress.
    Always,
    /// Never show progress.
    Never,
}

/// The presentation settings of a [`Ui`].
#[derive(Clone, Copy, Debug)]
pub struct UiSettings {
    /// Whether to write JSON instead of human readable output.
    pub json: bool,
    /// The diagnostic verbosity.
    pub verbose: u8,
    /// When to show search progress.
    pub progress: ProgressMode,
    /// When to use colored output.
    pub color: ColorChoice,
    /// The glyph set used for borders and decorations.
    pub glyphs: Glyphs,
}

/// The UI facade: owns the output streams and the presentation settings.
///
/// The concrete standard streams are kept instead of a single boxed writer:
/// `anstream` detects terminals only for its own stream types, so a boxed
/// writer is always reported as a non-terminal, which would silently turn
/// `--color auto` into `--color never`. Keeping the concrete types also
/// enables the Windows console fallback of `anstream`.
pub struct Ui {
    out: AutoStream<io::Stdout>,
    err: AutoStream<io::Stderr>,
    settings: UiSettings,
    theme: Theme,
}

impl Ui {
    /// Creates a `Ui` writing to the standard output and error streams.
    pub fn stdout(settings: UiSettings) -> Self {
        Self {
            out: AutoStream::new(io::stdout(), settings.color),
            err: AutoStream::new(io::stderr(), settings.color),
            settings,
            theme: Theme::new(settings.glyphs),
        }
    }

    /// Returns `true` if the JSON format is selected.
    pub const fn is_json(&self) -> bool {
        self.settings.json
    }

    /// Returns the global progress choice.
    pub const fn progress(&self) -> ProgressMode {
        self.settings.progress
    }

    /// Returns the theme.
    pub const fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Writes a warning line to stderr.
    pub fn warning(&mut self, message: impl Display) -> io::Result<()> {
        let style = self.theme.warning;
        writeln!(self.err, "{style}warning{style:#}: {message}")
    }

    /// Writes a diagnostic line to stderr when verbose output is enabled.
    pub fn debug(&mut self, message: impl Display) -> io::Result<()> {
        if self.settings.verbose == 0 {
            return Ok(());
        }
        let style = self.theme.muted;
        writeln!(self.err, "{style}debug{style:#}: {message}")
    }

    /// Writes `value` to stdout as pretty JSON if the JSON format is selected.
    pub fn json(&mut self, value: &impl Serialize) -> io::Result<()> {
        if !self.is_json() {
            return Ok(());
        }
        serde_json::to_writer_pretty(&mut self.out, value).map_err(io::Error::other)?;
        writeln!(self.out)
    }

    pub(crate) fn out(&mut self) -> &mut dyn io::Write {
        &mut self.out
    }

    pub(crate) fn err(&mut self) -> &mut dyn io::Write {
        &mut self.err
    }
}
