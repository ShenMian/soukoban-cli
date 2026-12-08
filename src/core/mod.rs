//! Domain logic independent of the terminal and the command line.

pub mod input;
pub mod search;
pub mod solve;

use std::{
    error::Error,
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// A cloneable flag signalling that the current operation should stop.
#[derive(Clone, Debug, Default)]
pub struct Cancellation(pub(crate) Arc<AtomicBool>);

impl Cancellation {
    /// Requests that the running operations stop.
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Returns `true` if a stop was requested.
    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Attaches a `help:` hint to an error.
pub fn with_hint(error: anyhow::Error, hint: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(WithHint(error, hint.into()))
}

/// An error wrapper carrying a hint for the error renderer.
#[derive(Debug)]
pub struct WithHint(anyhow::Error, String);

impl WithHint {
    /// Returns the hint of the error.
    pub fn hint(&self) -> &str {
        &self.1
    }
}

impl fmt::Display for WithHint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Error for WithHint {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.0.source()
    }
}

/// Formats a count with a singular or plural noun.
pub fn describe_count(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("{count} {singular}")
    } else {
        format!("{count} {plural}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_counts() {
        assert_eq!(describe_count(1, "push", "pushes"), "1 push");
        assert_eq!(describe_count(0, "push", "pushes"), "0 pushes");
        assert_eq!(describe_count(12, "move", "moves"), "12 moves");
    }
}
