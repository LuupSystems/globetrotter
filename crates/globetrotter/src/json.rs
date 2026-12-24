//! Per-language JSON output generation and output-path templating.

use crate::{
    config::{
        settings::Settings,
        v1::{self as config},
    },
    executor::{self, Output},
    model,
};
use colored::Colorize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An error produced while generating JSON translation output.
#[derive(thiserror::Error, Debug)]
pub enum JsonOutputError {
    /// Serializing the translations to JSON failed.
    #[error(transparent)]
    Json(#[from] model::json::Error),

    /// Rendering the output path template failed.
    #[error("failed to template {template:?}")]
    Template {
        /// The template that could not be rendered.
        template: String,
        /// The underlying render error.
        #[source]
        source: handlebars::RenderError,
    },

    /// A spawned task failed to join.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}

#[allow(
    clippy::cast_precision_loss,
    reason = "byte counts are well within f64's exact-integer range; precision loss is irrelevant for human-readable display"
)]
fn human_readable_bytes(len: usize) -> String {
    human_bytes::human_bytes(len as f64)
}

impl executor::Executor {
    fn resolve_json_output_path(
        &self,
        path: &Path,
        language: model::Language,
    ) -> Result<PathBuf, JsonOutputError> {
        #[derive(Debug, serde::Serialize)]
        struct TemplateData {
            language: model::Language,
        }
        let template = path.to_string_lossy().to_string();
        let path = self
            .handlebars
            .render_template(&template, &TemplateData { language })
            .map_err(|source| JsonOutputError::Template { template, source })?;
        Ok(path.into())
    }

    /// Generates one language's JSON for every configured JSON output.
    async fn generate_json_language<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &model::Translations,
        settings: &Settings,
        language: model::Language,
    ) -> Result<Output, JsonOutputError> {
        let config = &config_file.config;

        let paths = config
            .outputs
            .json
            .iter()
            .map(|output| {
                let path = self.resolve_json_output_path(&output.path, language)?;
                Ok(executor::resolve_path(
                    config_file.config_dir.as_deref(),
                    &path,
                ))
            })
            .collect::<Result<_, JsonOutputError>>()?;

        // Serialize the language once for every output path and for sizing.
        let json = translations.translations_json(
            language,
            settings
                .template_engine
                .as_ref()
                .map(|engine| engine.as_ref().clone()),
            settings.strict,
        )?;
        let json = serde_json::to_vec_pretty(&json).map_err(model::json::Error::from)?;

        // Compression is CPU-bound, so it runs off the async runtime.
        let (json, num_bytes_gzip) = tokio::task::spawn_blocking(move || {
            let num_bytes_gzip = crate::gzip::gzipped_size(json.as_slice()).unwrap_or(0);
            (json, num_bytes_gzip)
        })
        .await?;
        let size = if settings.dry_run {
            format!(
                "({}, {} gzipped)",
                human_readable_bytes(json.len()),
                human_readable_bytes(num_bytes_gzip).bold()
            )
            .bright_black()
        } else {
            format!(
                "({}, {} gzipped)",
                human_readable_bytes(json.len()),
                human_readable_bytes(num_bytes_gzip).bold().magenta()
            )
            .normal()
        };

        Ok(Output {
            name: language.to_string(),
            log_prefix: self.logger.language_log_prefix(&config.name, language),
            paths,
            contents: json,
            size: Some(size.to_string()),
        })
    }

    pub(crate) async fn generate_json_outputs<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &Arc<model::Translations>,
        settings: &Settings,
        languages: &[model::Language],
    ) -> Result<Vec<Output>, JsonOutputError> {
        if config_file.config.outputs.json.is_empty() {
            return Ok(vec![]);
        }
        // Languages are independent, so they are generated concurrently.
        futures::future::try_join_all(languages.iter().map(|language| {
            self.generate_json_language(config_file, translations, settings, *language)
        }))
        .await
    }
}
