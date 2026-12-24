use crate::diagnostics::{FileId, Span, ToDiagnostics};
use codespan_reporting::diagnostic::{Diagnostic, Label};

/// A key of the config is a known one with a typing mistake.
#[derive(thiserror::Error, Debug)]
#[error("unknown config key `{key}`")]
pub struct MisspelledKey {
    /// The key as it is written.
    pub key: String,
    /// The key that it is most likely meant to be.
    pub expected: &'static str,
    /// Source span of the key.
    pub span: Span,
}

impl ToDiagnostics for MisspelledKey {
    fn to_diagnostics<F: Copy + PartialEq>(&self, file_id: F) -> Vec<Diagnostic<F>> {
        let label = Label::primary(file_id, self.span.clone())
            .with_message(format!("did you mean `{}`?", self.expected));
        vec![
            Diagnostic::error()
                .with_message(self.to_string())
                .with_labels(vec![label]),
        ]
    }
}

/// The keys that one table or section of the config can have.
///
/// They are collected while it is parsed, so every key that is read is known.
#[derive(Debug, Default)]
pub(crate) struct KnownKeys(Vec<&'static str>);

impl KnownKeys {
    pub(crate) fn add(&mut self, key: &'static str) {
        self.0.push(key);
    }

    /// Fail at a misspelled one of the `keys`, and warn about any other that is not known.
    ///
    /// The case and dashes for underscores do not count as typing mistakes.
    pub(crate) fn check<'a>(
        &self,
        keys: impl Iterator<Item = (&'a str, Span)>,
        file_id: FileId,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<(), MisspelledKey> {
        for (key, span) in keys {
            if self.0.contains(&key) {
                continue;
            }
            let normalized = key.to_lowercase().replace('-', "_");
            let distance = |known: &&&str| strsim::osa_distance(&normalized, known);
            let closest = self.0.iter().min_by_key(distance);
            if let Some(expected) = closest.filter(|known| is_typo_of(&normalized, known)) {
                return Err(MisspelledKey {
                    key: key.to_string(),
                    expected,
                    span,
                });
            }
            diagnostics.push(
                Diagnostic::warning()
                    .with_message(format!("unknown config key `{key}`"))
                    .with_labels(vec![
                        Label::primary(file_id, span).with_message("this key is ignored"),
                    ]),
            );
        }
        Ok(())
    }
}

/// Whether `text` is `word` with at most one typing mistake.
///
/// A typing mistake is a wrong, missing or extra character, or two neighboring ones swapped.
pub(crate) fn is_typo_of(text: &str, word: &str) -> bool {
    strsim::osa_distance(text, word) <= 1
}
