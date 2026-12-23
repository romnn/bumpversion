//! Console logger for bumpversion CLI, implementing the `Log` trait.
//!
//! Prints messages to stdout, with optional dry-run prefix.
use bumpversion::logging::Verbosity;
use colored::Colorize;
use std::io::{self, Write as _};
use std::sync::OnceLock;

/// Logger for CLI output, respects verbosity and dry-run mode.
pub(crate) struct Logger {
    /// If true, prefix messages indicating no file changes.
    dry_run: bool,
    /// Current verbosity level threshold.
    verbosity: Verbosity,
    /// The first failure to print a message.
    write_error: OnceLock<io::Error>,
}

impl Logger {
    /// Create a new `Logger` with the given verbosity.
    pub fn new(verbosity: Verbosity) -> Self {
        Self {
            verbosity,
            dry_run: false,
            write_error: OnceLock::new(),
        }
    }

    /// Finish the report.
    ///
    /// # Errors
    ///
    /// Returns the first error that kept a message from being printed.
    pub fn finish(self) -> io::Result<()> {
        self.write_error.into_inner().map_or(Ok(()), Err)
    }

    /// Enable or disable dry-run mode, which prefixes output.
    pub fn dry_run(mut self, enabled: bool) -> Self {
        self.dry_run = enabled;
        self
    }
}

impl bumpversion::logging::Log for Logger {
    fn log(&self, verbosity: Verbosity, message: &str) {
        if verbosity > self.verbosity {
            return;
        }
        let mut stdout = io::stdout().lock();
        let result = if self.dry_run {
            writeln!(stdout, "{}{message}", " [DRY-RUN] ".blue())
        } else {
            writeln!(stdout, "{message}")
        };
        if let Err(err) = result {
            // Stopping here could leave a bump halfway, so `finish` reports the error at the end.
            self.write_error.get_or_init(|| err);
        }
    }
}
