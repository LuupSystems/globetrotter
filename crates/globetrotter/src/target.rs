//! Typed-language output generation selected by Cargo features.

#[cfg(feature = "typst")]
use crate::config::settings::Settings;
#[cfg(any(
    feature = "rust",
    feature = "typescript",
    feature = "golang",
    feature = "python",
    feature = "typst"
))]
use crate::config::v1::{self as config};
#[cfg(any(feature = "rust", feature = "typescript", feature = "typst"))]
use crate::{
    executor::{self, Output},
    model,
};
#[cfg(any(feature = "rust", feature = "typescript", feature = "typst"))]
use std::path::PathBuf;
#[cfg(any(feature = "rust", feature = "typescript", feature = "typst"))]
use std::sync::Arc;

/// A code generation target language.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    strum::Display,
    strum::EnumIter,
)]
pub enum Target {
    /// TypeScript output.
    Typescript,
    /// Rust output.
    Rust,
    /// Typst output.
    Typst,
    /// Go output.
    Golang,
    /// Python output.
    Python,
}

impl Target {
    /// Iterates over all target variants.
    pub fn iter() -> <Self as strum::IntoEnumIterator>::Iterator {
        <Self as strum::IntoEnumIterator>::iter()
    }
}

/// An error produced while generating Typst output.
#[cfg(feature = "typst")]
#[derive(thiserror::Error, Debug)]
pub enum TypstOutputError {
    /// Building the Typst module failed, such as on a missing strict translation.
    #[error(transparent)]
    Codegen(#[from] globetrotter_typst::Error),

    /// A spawned task failed to join.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}

/// An error produced while generating Rust output.
#[cfg(feature = "rust")]
#[derive(thiserror::Error, Debug)]
pub enum RustOutputError {
    /// Generating the Rust code failed.
    #[error(transparent)]
    Codegen(#[from] globetrotter_rust::Error),

    /// A spawned task failed to join.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}

/// An error produced while generating TypeScript output.
#[cfg(feature = "typescript")]
#[derive(thiserror::Error, Debug)]
pub enum TypescriptOutputError {
    /// Generating the TypeScript code failed.
    #[error(transparent)]
    Codegen(#[from] globetrotter_typescript::Error),

    /// A spawned task failed to join.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}

impl crate::executor::Executor {
    /// Combines a target's generated code with every path configured for it.
    #[cfg(any(feature = "rust", feature = "typescript", feature = "typst"))]
    fn target_output<'a, F>(
        &self,
        config_file: &config::ConfigFile<F>,
        target: Target,
        paths: impl IntoIterator<Item = &'a PathBuf>,
        code: String,
    ) -> Output {
        Output {
            name: target.to_string().to_lowercase(),
            log_prefix: self
                .logger
                .target_log_prefix(&config_file.config.name, target),
            paths: paths
                .into_iter()
                .map(|path| executor::resolve_path(config_file.config_dir.as_deref(), path))
                .collect(),
            contents: code.into_bytes(),
            size: None,
        }
    }

    /// Warns when Go output is configured, since nothing generates it yet.
    #[cfg(feature = "golang")]
    pub(crate) fn warn_missing_golang_generator(config: &config::Config) {
        if config
            .outputs
            .golang
            .as_ref()
            .is_some_and(|go| !go.is_empty())
        {
            tracing::warn!(
                config = config.name.as_ref(),
                "Go output is configured, but there is no Go code generator yet; nothing is written"
            );
        }
    }

    /// Warns when Python output is configured, since nothing generates it yet.
    #[cfg(feature = "python")]
    pub(crate) fn warn_missing_python_generator(config: &config::Config) {
        if config
            .outputs
            .python
            .as_ref()
            .is_some_and(|python| !python.is_empty())
        {
            tracing::warn!(
                config = config.name.as_ref(),
                "Python output is configured, but there is no Python code generator yet; nothing is written"
            );
        }
    }

    #[cfg(feature = "typst")]
    pub(crate) async fn generate_typst_outputs<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &Arc<model::Translations>,
        settings: &Settings,
        languages: &[model::Language],
    ) -> Result<Vec<Output>, TypstOutputError> {
        let Some(typst_config) = &config_file.config.outputs.typst else {
            return Ok(vec![]);
        };
        if typst_config.is_empty() {
            return Ok(vec![]);
        }

        // Generate once, for every configured path.
        let engine = settings
            .template_engine
            .as_ref()
            .map(|engine| engine.as_ref().clone());
        let languages = languages.to_vec();
        let strict = settings.strict;
        let code = tokio::task::spawn_blocking({
            let translations = Arc::clone(translations);
            move || {
                globetrotter_typst::generate_module(
                    &translations,
                    engine.as_ref(),
                    &languages,
                    strict,
                )
            }
        })
        .await??;
        Ok(vec![self.target_output(
            config_file,
            Target::Typst,
            &typst_config.output_paths,
            code,
        )])
    }

    #[cfg(feature = "rust")]
    pub(crate) async fn generate_rust_outputs<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &Arc<model::Translations>,
    ) -> Result<Vec<Output>, RustOutputError> {
        let Some(rust_config) = &config_file.config.outputs.rust else {
            return Ok(vec![]);
        };
        if rust_config.is_empty() {
            return Ok(vec![]);
        }

        // Generate once, for every configured path.
        let code = tokio::task::spawn_blocking({
            let translations = Arc::clone(translations);
            move || globetrotter_rust::generate_translation_enum(&translations)
        })
        .await??;
        Ok(vec![self.target_output(
            config_file,
            Target::Rust,
            &rust_config.output_paths,
            code,
        )])
    }

    #[cfg(feature = "typescript")]
    pub(crate) async fn generate_typescript_outputs<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &Arc<model::Translations>,
    ) -> Result<Vec<Output>, TypescriptOutputError> {
        let Some(typescript_config) = &config_file.config.outputs.typescript else {
            return Ok(vec![]);
        };
        if typescript_config.is_empty() {
            return Ok(vec![]);
        }

        // Generate once, for every configured path.
        let code = tokio::task::spawn_blocking({
            let translations = Arc::clone(translations);
            move || globetrotter_typescript::generate_translations_type_export(&translations)
        })
        .await??;
        Ok(vec![
            self.target_output(
                config_file,
                Target::Typescript,
                typescript_config
                    .interface_type
                    .iter()
                    .map(|interface| &interface.path),
                code,
            ),
        ])
    }
}
