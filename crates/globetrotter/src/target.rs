//! The languages that bindings can be generated for, and their generators.

use crate::{
    config::{settings::Settings, v1 as config},
    error::OutputError,
    executor::{self, Executor, Output},
    model,
};
use std::{ffi::OsStr, sync::Arc};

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
#[cfg_attr(test, derive(strum::EnumMessage))]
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
    /// Go, abbreviated `go`.
    #[strum(to_string = "golang", serialize = "go")]
    Golang,
    /// Python, abbreviated `py`.
    #[strum(to_string = "python", serialize = "py")]
    Python,
    /// Java.
    #[strum(to_string = "java")]
    Java,
    /// Kotlin, abbreviated `kt`.
    #[strum(to_string = "kotlin", serialize = "kt")]
    Kotlin,
    /// C#, abbreviated `cs`.
    #[strum(to_string = "csharp", serialize = "cs")]
    Csharp,
    /// Swift.
    #[strum(to_string = "swift")]
    Swift,
    /// Dart.
    #[strum(to_string = "dart")]
    Dart,
    /// C++.
    #[strum(to_string = "cpp")]
    Cpp,
    /// Zig.
    #[strum(to_string = "zig")]
    Zig,
    /// PHP.
    #[strum(to_string = "php")]
    Php,
    /// Ruby, abbreviated `rb`.
    #[strum(to_string = "ruby", serialize = "rb")]
    Ruby,
    /// Elixir, abbreviated `ex`.
    #[strum(to_string = "elixir", serialize = "ex")]
    Elixir,
    /// Lua.
    #[strum(to_string = "lua")]
    Lua,
}

impl Target {
    /// Iterates over all target variants.
    pub fn iter() -> <Self as strum::IntoEnumIterator>::Iterator {
        <Self as strum::IntoEnumIterator>::iter()
    }

    /// The config option for the package or namespace of the generated file, if the
    /// language has them.
    pub(crate) fn namespace_option(self) -> Option<&'static str> {
        match self {
            Self::Golang | Self::Java | Self::Kotlin => Some("package"),
            Self::Csharp | Self::Cpp | Self::Php => Some("namespace"),
            Self::Ruby | Self::Elixir => Some("module"),
            Self::Typescript
            | Self::Rust
            | Self::Typst
            | Self::Python
            | Self::Swift
            | Self::Dart
            | Self::Zig
            | Self::Lua => None,
        }
    }

    /// The name that code uses for `key` in the target's bindings, or `None` if it
    /// uses the key itself.
    pub(crate) fn generated_name(self, key: &str) -> Option<String> {
        match self {
            Self::Typescript | Self::Typst => None,
            Self::Rust => Some(model::naming::rust_variant(key)),
            Self::Golang => globetrotter_golang::NAMING.function_name(key),
            Self::Python => globetrotter_python::NAMING.function_name(key),
            Self::Java => globetrotter_java::NAMING.function_name(key),
            Self::Kotlin => globetrotter_kotlin::NAMING.function_name(key),
            Self::Csharp => globetrotter_csharp::NAMING.function_name(key),
            Self::Swift => globetrotter_swift::NAMING.function_name(key),
            Self::Dart => globetrotter_dart::NAMING.function_name(key),
            Self::Cpp => globetrotter_cpp::NAMING.function_name(key),
            Self::Zig => globetrotter_zig::NAMING.function_name(key),
            Self::Php => globetrotter_php::NAMING.function_name(key),
            Self::Ruby => globetrotter_ruby::NAMING.function_name(key),
            Self::Elixir => globetrotter_elixir::NAMING.function_name(key),
            Self::Lua => globetrotter_lua::NAMING.function_name(key),
        }
    }
}

impl config::Binding {
    /// Generates the bindings for a validated catalog.
    fn generate(
        &self,
        translations: &model::Translations,
        settings: &Settings,
        languages: &[model::Language],
    ) -> Result<String, BindingError> {
        let namespace = self.namespace.as_deref().unwrap_or_default();
        let file_stem = self.path.file_stem().and_then(OsStr::to_str);
        let class = file_stem.unwrap_or_default();
        match self.target {
            #[cfg(feature = "typescript")]
            Target::Typescript => Ok(globetrotter_typescript::generate_translations_type_export(
                translations,
            )?),
            #[cfg(not(feature = "typescript"))]
            Target::Typescript => Err(BindingError::Disabled(self.target)),
            #[cfg(feature = "rust")]
            Target::Rust => Ok(globetrotter_rust::generate_translation_enum(translations)?),
            #[cfg(not(feature = "rust"))]
            Target::Rust => Err(BindingError::Disabled(self.target)),
            Target::Typst => Ok(globetrotter_typst::generate_module(
                translations,
                settings.template_engine.as_ref().map(AsRef::as_ref),
                languages,
                settings.strict,
            )?),
            Target::Golang => Ok(globetrotter_golang::generate(translations, namespace)?),
            Target::Python => Ok(globetrotter_python::generate(translations)?),
            Target::Java => Ok(globetrotter_java::generate(translations, namespace, class)?),
            Target::Kotlin => Ok(globetrotter_kotlin::generate(
                translations,
                namespace,
                class,
            )?),
            Target::Csharp => Ok(globetrotter_csharp::generate(
                translations,
                namespace,
                class,
            )?),
            Target::Swift => Ok(globetrotter_swift::generate(translations, class)?),
            Target::Dart => Ok(globetrotter_dart::generate(translations)?),
            Target::Cpp => Ok(globetrotter_cpp::generate(translations, namespace)?),
            Target::Zig => Ok(globetrotter_zig::generate(translations)?),
            Target::Php => Ok(globetrotter_php::generate(translations, namespace, class)?),
            Target::Ruby => Ok(globetrotter_ruby::generate(translations, namespace)?),
            Target::Elixir => Ok(globetrotter_elixir::generate(translations, namespace)?),
            Target::Lua => Ok(globetrotter_lua::generate(translations)?),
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

    /// A name in the catalog or the config has no equivalent in the target.
    #[error(transparent)]
    Naming(#[from] model::naming::Error),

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
                let binding = binding.clone();
                let translations = Arc::clone(translations);
                let settings = settings.clone();
                let languages = languages.to_vec();
                move || binding.generate(&translations, &settings, &languages)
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
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::BTreeSet;
    use strum::EnumMessage as _;

    /// The config schema is written by hand, so it must accept exactly the names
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

        let names = Target::iter().flat_map(|target| target.get_serializations().iter().copied());
        sim_assert_eq!(
            have: outputs.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            want: names.chain(["json", "translations"]).collect::<BTreeSet<_>>()
        );
        Ok(())
    }
}
