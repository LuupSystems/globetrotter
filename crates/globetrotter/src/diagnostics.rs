//! Concurrent diagnostic rendering backed by a shared source-file registry.

use codespan_reporting::{
    diagnostic::Diagnostic,
    files,
    term::{self, termcolor::WriteColor},
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use tokio::sync::{Mutex, RwLock};

/// Renders diagnostics and tracks the source files their labels refer to.
///
/// Clones share the source registry and serialized stderr writer, so files may
/// be registered and diagnostics emitted safely from concurrent tasks.
#[derive(Clone)]
pub struct Printer {
    writer: Arc<Mutex<term::StylesWriter<'static, term::termcolor::StandardStream>>>,
    /// Whether diagnostics are written with colors.
    pub(crate) use_color: bool,
    diagnostic_config: term::Config,
    files: Arc<RwLock<SourceFiles>>,
}

#[derive(Default)]
struct SourceFiles {
    files: files::SimpleFiles<String, String>,
    ids: HashMap<String, Vec<usize>>,
}

impl Default for Printer {
    fn default() -> Self {
        Self::new(term::termcolor::ColorChoice::Auto)
    }
}

static DEFAULT_STYLES: LazyLock<term::Styles> = LazyLock::new(term::Styles::default);

impl Printer {
    /// Creates a printer that writes to stderr using the given color choice.
    #[must_use]
    pub fn new(color_choice: term::termcolor::ColorChoice) -> Self {
        let writer = term::termcolor::StandardStream::stderr(color_choice);
        let use_color = writer.supports_color();
        let writer = term::StylesWriter::new(writer, &DEFAULT_STYLES);
        let diagnostic_config = term::Config::default();
        Self {
            writer: Arc::new(Mutex::new(writer)),
            use_color,
            diagnostic_config,
            files: Arc::new(RwLock::new(SourceFiles::default())),
        }
    }

    /// Registers a source file and returns the id its diagnostic labels use.
    ///
    /// `name` is the path diagnostics display for the file, so callers pass
    /// the form they want shown, such as a path relative to the project.
    /// Registering the same name and contents again reuses its id, allowing
    /// diagnostics from overlapping configs to identify the same source.
    pub async fn add_source_file(&self, name: impl AsRef<Path>, source: String) -> usize {
        let mut files = self.files.write().await;
        let name = name.as_ref().to_string_lossy().into_owned();
        if let Some(ids) = files.ids.get(&name)
            && let Some(&id) = ids.iter().find(|&&id| {
                files
                    .files
                    .get(id)
                    .is_ok_and(|file| file.source() == &source)
            })
        {
            return id;
        }
        let id = files.files.add(name.clone(), source);
        files.ids.entry(name).or_default().push(id);
        id
    }

    /// Returns the display name registered for a diagnostic source.
    ///
    /// # Errors
    ///
    /// Returns an error if `file_id` is not registered.
    pub async fn source_name(&self, file_id: usize) -> Result<String, files::Error> {
        Ok(self.files.read().await.files.get(file_id)?.name().clone())
    }

    /// Renders a diagnostic to a string for printing above a progress bar, where
    /// the normal streaming writer cannot be used directly.
    ///
    /// It has ANSI colors if the printer uses colors, which
    /// [`ColorChoice::AlwaysAnsi`](term::termcolor::ColorChoice::AlwaysAnsi) makes
    /// sure of.
    ///
    /// # Errors
    ///
    /// Returns an error if the diagnostic cannot be formatted.
    pub async fn render(&self, diagnostic: &Diagnostic<usize>) -> Result<String, files::Error> {
        let mut buffer = if self.use_color {
            term::termcolor::Buffer::ansi()
        } else {
            term::termcolor::Buffer::no_color()
        };
        {
            let mut styled = term::StylesWriter::new(&mut buffer, &DEFAULT_STYLES);
            term::emit_to_write_style(
                &mut styled,
                &self.diagnostic_config,
                &self.files.read().await.files,
                diagnostic,
            )?;
        }
        Ok(String::from_utf8_lossy(buffer.as_slice()).into_owned())
    }

    /// Emit a single diagnostic to the configured writer.
    ///
    /// The diagnostic is dropped if the reader of the output stream is gone, as
    /// in [`print_line`](crate::progress::print_line).
    ///
    /// # Errors
    ///
    /// Returns an error if the diagnostic cannot be formatted, or if writing it
    /// fails for any reason but a closed pipe.
    pub async fn emit(&self, diagnostic: &Diagnostic<usize>) -> Result<(), files::Error> {
        let mut writer = self.writer.lock().await;

        match term::emit_to_write_style(
            &mut *writer,
            &self.diagnostic_config,
            &self.files.read().await.files,
            diagnostic,
        ) {
            Err(files::Error::Io(error)) if error.kind() == std::io::ErrorKind::BrokenPipe => {
                Ok(())
            }
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Printer;

    #[test_util::test]
    async fn repeated_source_versions_reuse_their_original_ids() {
        let printer = Printer::default();
        let first = printer
            .add_source_file("catalog.toml", "first".into())
            .await;
        let second = printer
            .add_source_file("catalog.toml", "second".into())
            .await;
        assert_ne!(first, second);
        assert_eq!(
            printer
                .add_source_file("catalog.toml", "first".into())
                .await,
            first
        );
        assert_ne!(
            printer.add_source_file("other.toml", "first".into()).await,
            first
        );
    }
}
