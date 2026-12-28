//! `globetrotter` command-line interface.
//!
//! Generates type-safe translation bindings for multiple target languages from
//! a shared set of translation files and configuration.

mod base_dir;
mod format;
mod lint;
mod options;
mod telemetry;

use clap::Parser;
use codespan_reporting::diagnostic::{Diagnostic, Severity};
use color_eyre::eyre::{self, WrapErr};
use futures::stream::{StreamExt, TryStreamExt};
use globetrotter::{
    config,
    diagnostics::Printer as DiagnosticsPrinter,
    model::diagnostics::{FileId, ToDiagnostics},
    progress::print_line,
};
use std::path::PathBuf;
use termcolor::ColorChoice;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Holds parsed options, registered source files, and loaded configurations.
pub struct Globetrotter {
    /// Parsed command-line options.
    pub options: options::Options,
    /// Printer used to emit diagnostics for configuration files.
    pub diagnostic_printer: DiagnosticsPrinter,
    /// Common base directory of all config files, used to shorten displayed paths.
    pub global_base_dir_for_display: Option<PathBuf>,
    /// Loaded and validated configurations.
    pub configs: config::v1::Configs<FileId>,
}

impl Globetrotter {
    /// Loads configuration files and creates the application state.
    ///
    /// Explicit paths may name files or directories. With no explicit path,
    /// the current directory and its ancestors are searched for a config file.
    ///
    /// # Errors
    ///
    /// Returns an error if configuration files cannot be loaded or parsed.
    pub async fn new(
        options: options::Options,
        diagnostic_printer: DiagnosticsPrinter,
    ) -> eyre::Result<Self> {
        let mut config_file_paths = futures::stream::iter(&options.config_paths)
            .map(|config_path| async move {
                let config_path = tokio::fs::canonicalize(&config_path)
                    .await
                    .wrap_err_with(|| eyre::eyre!("failed to open: {config_path:?}"))?;
                let metadata = tokio::fs::metadata(&config_path)
                    .await
                    .wrap_err_with(|| eyre::eyre!("failed to open: {config_path:?}"))?;

                if metadata.is_file() {
                    Ok(config_path.clone())
                } else if metadata.is_dir() {
                    globetrotter::config::find_config_file(&config_path).await?.ok_or_else(|| eyre::eyre!("directory {config_path:?} does not contain a globetrotter config file"))
                } else {
                    Err(eyre::eyre!("neither file nor directory: {config_path:?}"))
                }
            })
            .buffered(8)
            .try_collect::<Vec<_>>()
            .await?;

        if config_file_paths.is_empty() {
            let cwd = std::env::current_dir()?;
            if let Some(config_file_path) = globetrotter::config::find_config_file(&cwd).await? {
                config_file_paths.push(config_file_path);
            }
        }

        let global_base_dir_for_display = base_dir::common_base_directory(&config_file_paths);
        tracing::debug!(
            configs = ?config_file_paths,
            dir = ?global_base_dir_for_display,
            "configurations",
        );

        let configs = futures::stream::iter(config_file_paths)
            .map(|config_file_path| async move {
                let raw_config = tokio::fs::read_to_string(&config_file_path).await?;
                Ok((config_file_path, raw_config))
            })
            .buffered(8)
            .and_then(|(config_file_path, raw_config)| {
                let diagnostic_printer = diagnostic_printer.clone();
                async move {
                    let config_dir = config_file_path.parent().ok_or_else(|| {
                        eyre::eyre!("failed to get parent directory of {config_file_path:?}")
                    })?;
                    debug_assert!(tokio::fs::metadata(&config_dir).await?.is_dir());
                    let file_id = diagnostic_printer
                        .add_source_file(&config_file_path, raw_config.clone())
                        .await;
                    let mut diagnostics: Vec<Diagnostic<usize>> = vec![];
                    match globetrotter::config::from_str(
                        &raw_config,
                        config_dir,
                        file_id,
                        options.strict,
                        &mut diagnostics,
                    ) {
                        Err(err) => {
                            diagnostics.extend(err.to_diagnostics(file_id));
                            Ok::<_, eyre::Report>((vec![], diagnostics))
                        }
                        Ok(valid_configs) => Ok::<_, eyre::Report>((valid_configs, diagnostics)),
                    }
                }
            })
            .try_collect::<Vec<_>>()
            .await?;

        let (configs, diagnostics): (Vec<_>, Vec<_>) = configs.into_iter().unzip();
        let configs = configs.into_iter().flatten().collect();

        // Emit every config diagnostic before rejecting the complete batch.
        let has_error = diagnostics
            .iter()
            .flatten()
            .any(|d| d.severity == Severity::Error);
        for diagnostic in diagnostics.into_iter().flatten() {
            diagnostic_printer.emit(&diagnostic).await?;
        }
        if has_error {
            eyre::bail!("failed to parse config");
        }

        Ok(Self {
            options,
            diagnostic_printer,
            global_base_dir_for_display,
            configs,
        })
    }

    /// Generates all outputs configured for the loaded translation catalogs.
    ///
    /// # Errors
    ///
    /// Returns an error if there is no config, or if translation processing or
    /// output generation fails.
    pub async fn execute(self) -> eyre::Result<()> {
        let start = std::time::Instant::now();
        if self.configs.is_empty() {
            let names = globetrotter::config::config_file_names().collect::<Vec<_>>();
            eyre::bail!(
                "found no config to generate from; add a `config` to {} in the current directory, or pass --config <FILE>",
                names.join(" or ")
            );
        }

        let executor = globetrotter::Executor {
            overrides: self.options.settings_layer(),
            global_base_dir_for_display: self.global_base_dir_for_display,
            max_keys: self.options.max_keys,
            ..globetrotter::Executor::new(&self.configs, self.diagnostic_printer)
        };

        print_line("")?;
        let executor = executor.execute(self.configs).await?;
        print_line(executor.logger.completed(&start.elapsed()))?;

        Ok(())
    }
}

#[tokio::main]
async fn main() -> eyre::Result<std::process::ExitCode> {
    let start = std::time::Instant::now();
    let mut options = options::Options::parse();

    // Diagnostics and the final error go to stderr.
    let color_choice = options.logging.color_choice(&std::io::stderr());
    // The place of an error in this source code is shown along with a backtrace, for which
    // `color_eyre` reads the same variables.
    let backtrace =
        std::env::var("RUST_LIB_BACKTRACE").or_else(|_| std::env::var("RUST_BACKTRACE"));
    let mut error_report = color_eyre::config::HookBuilder::default()
        .display_location_section(backtrace.is_ok_and(|value| value != "0"))
        .display_env_section(false);
    if color_choice == ColorChoice::Never {
        error_report = error_report.theme(color_eyre::config::Theme::new());
    }
    error_report.install()?;
    let diagnostic_printer = DiagnosticsPrinter::new(color_choice);

    // Progress and logs go to stdout.
    let use_color = options.logging.color_choice(&std::io::stdout()) != ColorChoice::Never;
    colored::control::set_override(use_color);
    telemetry::setup_logging(
        options.logging.log_level,
        options.logging.log_format,
        use_color,
    )?;

    let command = options.command.take();
    let globetrotter = Globetrotter::new(options, diagnostic_printer).await?;
    let exit_code = match command {
        None => {
            globetrotter.execute().await?;
            std::process::ExitCode::SUCCESS
        }
        Some(options::Command::Format(format_options)) => {
            globetrotter.format(&format_options).await?;
            std::process::ExitCode::SUCCESS
        }
        Some(options::Command::Lint(lint_options)) => globetrotter.lint(&lint_options).await?,
    };

    tracing::debug!(elapsed = ?start.elapsed(), "completed");
    Ok(exit_code)
}
