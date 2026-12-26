//! Error wrapping, rendering, and process exit codes.

mod diagnostic;

use std::io;

use soukoban::prelude::ParseLevelError;

use crate::{core::WithHint, ui::theme::Theme};

/// The exit code of a normal run, including unsolved and timed out levels.
pub const EXIT_SUCCESS: u8 = 0;
/// The exit code of a run that stopped with an error.
pub const EXIT_ERROR: u8 = 1;
/// The exit code of a run interrupted by the user, following POSIX convention.
pub const EXIT_INTERRUPT: u8 = 130;

/// A specialized `Result` type for command results.
pub type Result<T> = anyhow::Result<T>;

/// Renders an error chain to `writer`.
pub fn render(writer: &mut dyn io::Write, theme: &Theme, error: &anyhow::Error) -> io::Result<()> {
    let head = error
        .chain()
        .next()
        .map_or_else(|| "unknown error".to_string(), ToString::to_string);

    if let Some(parse) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<ParseLevelError>())
        && let Some(invalid) = diagnostic::invalid_character(parse)
    {
        return diagnostic::render(writer, theme, &head, &invalid);
    }

    let style = theme.error;
    let label = theme.label;
    let accent = theme.accent;

    let hint = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<WithHint>())
        .map(WithHint::hint);

    writeln!(writer, "{style}error{style:#}: {head}")?;
    for cause in error.chain().skip(1) {
        writeln!(writer, "  {label}caused by{label:#}: {cause}")?;
    }
    if let Some(hint) = hint {
        writeln!(writer, "  {accent}help{accent:#}: {hint}")?;
    }
    Ok(())
}

/// Returns `true` if the error was caused by a broken pipe.
pub fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<io::Error>()
            .is_some_and(|io_error| io_error.kind() == io::ErrorKind::BrokenPipe)
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        core::with_hint,
        ui::theme::{Glyphs, Theme},
    };

    use super::*;

    #[test]
    fn renders_causes_and_hints_across_context_layers() {
        let inner = io::Error::new(io::ErrorKind::NotFound, "file missing");
        let error = with_hint(
            anyhow::Error::new(inner).context("failed to read `levels.xsb`"),
            "check the path",
        )
        .context("could not load input");

        let mut buffer = Vec::new();
        render(&mut buffer, &Theme::new(Glyphs::Ascii), &error).expect("rendering succeeds");
        let text = String::from_utf8(buffer).expect("valid UTF-8");
        let rendered = console::strip_ansi_codes(&text);
        assert_eq!(
            rendered,
            "error: could not load input\n  \
             caused by: failed to read `levels.xsb`\n  \
             caused by: file missing\n  \
             help: check the path\n"
        );
    }

    #[test]
    fn detects_broken_pipes_through_hints_and_contexts() {
        let pipe = io::Error::from(io::ErrorKind::BrokenPipe);
        let error = with_hint(
            anyhow::Error::new(pipe).context("write failed"),
            "try again",
        );
        assert!(is_broken_pipe(&error));

        let other = with_hint(anyhow::anyhow!("invalid map"), "check the file");
        assert!(!is_broken_pipe(&other));
    }
}
