//! Polyglot, type-safe internationalization.
//!
//! This crate parses globetrotter configuration files, reads translation
//! sources, validates them, and generates JSON files with the texts and bindings
//! for the languages in [`target::Target`].
//!
//! The `typescript` and `rust` features include the generators with heavy
//! dependencies, and all others are always available.
//! The `llm-judge` feature adds optional semantic-drift review during linting.
//! The optional `tree-sitter` feature adds syntax-aware source usage scanning.
//! Without it, usage scanning uses less precise text matching.
//!
//! The same builder API used by the CLI is available for build scripts and
//! other programmatic integrations:
//!
//! ```no_run
//! use globetrotter::{
//!     Executor, Language,
//!     config::v1::{Config, ConfigFile, Input, JsonOutputConfig, Outputs},
//!     diagnostics::Printer,
//! };
//!
//! # async fn generate() -> Result<(), globetrotter::Error> {
//! let config = Config::new("app")
//!     .with_languages([Language::En, Language::De])
//!     .with_input(Input::new("translations.toml"))
//!     .with_outputs(
//!         Outputs::new().with_json([JsonOutputConfig::new(
//!             "generated/translations_{{language}}.json",
//!         )]),
//!     );
//! let configs: Vec<ConfigFile<usize>> = vec![ConfigFile {
//!     file_id: None,
//!     config_dir: None,
//!     config,
//! }];
//! let executor = Executor::new(&configs, Printer::default());
//! executor.execute(configs).await?;
//! # Ok(())
//! # }
//! ```

/// Configuration file discovery, parsing, and versioned schema types.
pub mod config;
/// Detection of translation keys unused in a source tree.
pub mod dead_keys;
/// Diagnostic rendering and source-file management.
pub mod diagnostics;
/// Error types surfaced while loading and generating outputs.
pub mod error;
/// Orchestration of translation loading, validation, and output generation.
pub mod executor;
/// Writing files.
pub mod fs;
/// Gzip size estimation for generated JSON outputs.
pub mod gzip;
/// JSON translation output generation.
pub mod json;
/// LLM-judged translation-consistency review during linting.
#[cfg(feature = "llm-judge")]
pub mod llm_judge;
/// Progress logging and output path formatting.
pub mod progress;
/// The languages that bindings can be generated for.
pub mod target;

pub use error::Error;
pub use executor::Executor;
pub use globetrotter_model as model;
pub use model::{Language, Translation, Translations};
