//! The languages that bindings can be generated for, and their generators.

use crate::{
    config::{settings::Settings, v1 as config},
    error::OutputError,
    executor::{self, Executor, Output},
    model,
};
use std::sync::Arc;

/// A language that bindings can be generated for.
///
/// Its [`Display`](std::fmt::Display) form names it in configs and progress
/// output, and parsing also accepts the short form that configs may use.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    strum::Display,
    strum::EnumString,
    strum::EnumIter,
)]
pub enum Target {
    /// TypeScript, abbreviated `ts`.
    #[strum(to_string = "typescript", serialize = "ts")]
    Typescript,
    /// Rust, abbreviated `rs`.
    #[strum(to_string = "rust", serialize = "rs")]
    Rust,
    /// Typst.
    #[strum(to_string = "typst")]
    Typst,
}

impl Target {
    /// Iterates over all target variants.
    pub fn iter() -> <Self as strum::IntoEnumIterator>::Iterator {
        <Self as strum::IntoEnumIterator>::iter()
    }

    /// Generates the target's bindings for a validated catalog.
    fn generate(
        self,
        translations: &model::Translations,
        settings: &Settings,
        languages: &[model::Language],
    ) -> Result<String, BindingError> {
        match self {
            #[cfg(feature = "typescript")]
            Self::Typescript => Ok(globetrotter_typescript::generate_translations_type_export(
                translations,
            )?),
            #[cfg(not(feature = "typescript"))]
            Self::Typescript => Err(BindingError::Disabled(self)),
            #[cfg(feature = "rust")]
            Self::Rust => Ok(globetrotter_rust::generate_translation_enum(translations)?),
            #[cfg(not(feature = "rust"))]
            Self::Rust => Err(BindingError::Disabled(self)),
            Self::Typst => Ok(globetrotter_typst::generate_module(
                translations,
                settings.template_engine.as_ref().map(AsRef::as_ref),
                languages,
                settings.strict,
            )?),
        }
    }
}

/// An error produced while generating the bindings of one target.
#[derive(thiserror::Error, Debug)]
pub enum BindingError {
    /// Generating the TypeScript type failed.
    #[cfg(feature = "typescript")]
    #[error(transparent)]
    Typescript(#[from] globetrotter_typescript::Error),

    /// Generating the Rust enum failed, such as on a key that is not an
    /// identifier.
    #[cfg(feature = "rust")]
    #[error(transparent)]
    Rust(#[from] globetrotter_rust::Error),

    /// Generating the Typst module failed, such as on a missing strict translation.
    #[error(transparent)]
    Typst(#[from] globetrotter_typst::Error),

    /// The target's generator is not part of this build.
    #[error("this build of globetrotter lacks the `{0}` feature")]
    Disabled(Target),

    /// A spawned task failed to join.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}

impl Executor {
    /// Generates every configured binding.
    pub(crate) async fn generate_bindings<F>(
        &self,
        config_file: &config::ConfigFile<F>,
        translations: &Arc<model::Translations>,
        settings: &Settings,
        languages: &[model::Language],
    ) -> Result<Vec<Output>, OutputError> {
        let config = &config_file.config;
        let bindings = config.outputs.bindings.iter().map(|binding| async {
            let target = binding.target;
            // Generating is CPU-bound, so it runs off the async runtime.
            let code = tokio::task::spawn_blocking({
                let translations = Arc::clone(translations);
                let settings = settings.clone();
                let languages = languages.to_vec();
                move || target.generate(&translations, &settings, &languages)
            })
            .await
            .map_err(BindingError::from)
            .flatten()
            .map_err(|source| OutputError::Binding { target, source })?;

            Ok(Output {
                name: target.to_string(),
                log_prefix: self.logger.target_log_prefix(&config.name, target),
                paths: vec![executor::resolve_path(
                    config_file.config_dir.as_deref(),
                    &binding.path,
                )],
                contents: code.into_bytes(),
                size: None,
            })
        });
        futures::future::try_join_all(bindings).await
    }
}

#[cfg(test)]
mod tests {
    use super::Target;
    use color_eyre::eyre::{self, OptionExt as _};

    /// The config schema is written by hand, so it must name exactly the targets
    /// that the parser knows.
    #[test_util::test]
    fn schema_lists_every_target() -> eyre::Result<()> {
        let schema = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../globetrotter.schema.json"
        );
        let schema: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(schema)?)?;
        let outputs = schema["definitions"]["outputs"]["properties"]
            .as_object()
            .ok_or_eyre("the schema has no outputs")?;

        for target in Target::iter() {
            assert!(outputs.contains_key(&target.to_string()), "{target}");
        }
        for name in outputs
            .keys()
            .filter(|name| !["json", "translations"].contains(&name.as_str()))
        {
            assert!(name.parse::<Target>().is_ok(), "{name}");
        }
        Ok(())
    }

    /// Every target is spelled in configs as it is displayed.
    #[test_util::test]
    fn names_round_trip() {
        for target in Target::iter() {
            assert_eq!(target.to_string().parse(), Ok(target));
        }
        assert_eq!("ts".parse(), Ok(Target::Typescript));
        assert_eq!("rs".parse(), Ok(Target::Rust));
        assert!("kotln".parse::<Target>().is_err());
    }
}
