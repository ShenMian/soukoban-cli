//! Miette rendering for map parse errors with diagnostic data.

use std::{fmt, io};

use miette::{
    Diagnostic, GraphicalReportHandler, GraphicalTheme, LabeledSpan, NamedSource, SourceCode,
};
use soukoban::prelude::{ParseLevelError, ParseMapError};

use crate::ui::{table, theme::Theme};

/// Diagnostic data carried by an invalid map character error.
pub(super) struct InvalidCharacter<'a> {
    ch: char,
    offset: usize,
    src: &'a str,
    detail: String,
}

/// Extracts the diagnostic data of an invalid map character error.
pub(super) fn invalid_character(error: &ParseLevelError) -> Option<InvalidCharacter<'_>> {
    let ParseLevelError::ParseMapError(ParseMapError::InvalidCharacter { ch, offset, src }) = error
    else {
        return None;
    };
    Some(InvalidCharacter {
        ch: *ch,
        offset: *offset,
        src,
        detail: error.to_string(),
    })
}

/// Renders an invalid map character error as a graphical diagnostic.
pub(super) fn render(
    writer: &mut dyn io::Write,
    theme: &Theme,
    title: &str,
    invalid: &InvalidCharacter<'_>,
) -> io::Result<()> {
    let diagnostic = InvalidCharacterDiagnostic::new(title, invalid);
    let graphical_theme = if theme.is_ascii() {
        GraphicalTheme::ascii()
    } else {
        GraphicalTheme::unicode()
    };
    let handler = GraphicalReportHandler::new_themed(graphical_theme)
        .with_width(table::terminal_width())
        .with_context_lines(1);
    let mut text = String::new();
    handler
        .render_report(&mut text, &diagnostic)
        .map_err(io::Error::other)?;
    writer.write_all(text.as_bytes())
}

#[derive(Debug)]
struct DetailError(String);

impl fmt::Display for DetailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DetailError {}

struct InvalidCharacterDiagnostic {
    title: String,
    detail: DetailError,
    source: NamedSource<String>,
    label: LabeledSpan,
    help: String,
}

impl InvalidCharacterDiagnostic {
    fn new(title: &str, invalid: &InvalidCharacter<'_>) -> Self {
        let span = (invalid.offset, invalid.ch.len_utf8());
        Self {
            title: title.to_string(),
            detail: DetailError(invalid.detail.clone()),
            source: NamedSource::new(source_name(title), invalid.src.to_string()),
            label: LabeledSpan::new_primary_with_span(
                Some(format!("invalid character `{}`", invalid.ch)),
                span,
            ),
            help: "use only XSB map symbols: `#`, space, `-`, `_`, `$`, `.`, `@`, `*`, or `+`"
                .to_string(),
        }
    }
}

impl fmt::Debug for InvalidCharacterDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InvalidCharacterDiagnostic")
            .field("title", &self.title)
            .field("detail", &self.detail)
            .field("source", &self.source)
            .field("label", &self.label)
            .field("help", &self.help)
            .finish()
    }
}

impl fmt::Display for InvalidCharacterDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.title)
    }
}

impl std::error::Error for InvalidCharacterDiagnostic {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.detail)
    }
}

impl Diagnostic for InvalidCharacterDiagnostic {
    fn source_code(&self) -> Option<&dyn SourceCode> {
        Some(&self.source)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        Some(Box::new(std::iter::once(self.label.clone())))
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.help.as_str()))
    }
}

fn source_name(title: &str) -> &str {
    title
        .rsplit_once('`')
        .and_then(|(prefix, _)| prefix.rsplit_once('`'))
        .map_or("level", |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr as _;

    use soukoban::prelude::Level;

    use super::*;

    fn render_text(source: &str) -> String {
        let error = Level::from_str(source).expect_err("the level is invalid");
        let invalid = invalid_character(&error).expect("an invalid character error");
        let diagnostic =
            InvalidCharacterDiagnostic::new("failed to parse level 1 of `test.xsb`", &invalid);
        let handler = GraphicalReportHandler::new_themed(GraphicalTheme::unicode())
            .with_width(80)
            .with_context_lines(1);
        let mut text = String::new();
        handler
            .render_report(&mut text, &diagnostic)
            .expect("rendering succeeds");
        console::strip_ansi_codes(&text).into_owned()
    }

    #[test]
    fn renders_invalid_character_with_its_builtin_span() {
        let text = render_text("#####\n#@X.#\n#####\n");
        assert!(text.contains("failed to parse level 1 of `test.xsb`"));
        assert!(text.contains("invalid character: `X`"));
        assert!(text.contains("[test.xsb:1:3]"));
        assert!(text.contains("#@X.#"));
        assert!(text.contains("invalid character `X`"));
    }

    #[test]
    fn ignores_other_parse_errors() {
        let error =
            Level::from_str("#####\n#@$.#\n#...#\n#####\n").expect_err("the level is invalid");
        assert!(invalid_character(&error).is_none());
    }
}
