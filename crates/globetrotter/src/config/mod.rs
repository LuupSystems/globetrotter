//! Configuration discovery, version selection, and schema parsing.

/// Resolved settings and precedence layers.
pub mod settings;
pub mod usages;
/// Version 1 of the configuration schema and its parsing routines.
pub mod v1;

pub use settings::{Settings, SettingsLayer};

use codespan_reporting::diagnostic::{Diagnostic, Label};

use globetrotter_model::diagnostics::{DiagnosticExt, Span, ToDiagnostics};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use yaml_spanned::Value;

/// The configuration schema version.
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize, Default,
)]
pub enum Version {
    /// Version 1 of the configuration schema.
    #[serde(rename = "1", alias = "v1", alias = "V1")]
    V1,
    /// An input alias that resolves to the latest supported schema.
    #[serde(rename = "latest")]
    #[default]
    Latest,
}

/// Returns supported configuration file names in discovery order.
pub fn config_file_names() -> impl Iterator<Item = &'static str> {
    [".globetrotter.yaml", "globetrotter.yaml"].into_iter()
}

/// Searches a directory for the first supported configuration file.
///
/// The returned path is canonicalized. Hidden `.globetrotter.yaml` takes
/// precedence over `globetrotter.yaml`.
///
/// # Errors
///
/// Returns an error if accessing the filesystem fails while probing for the
/// supported configuration file names.
pub async fn find_config_file(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    for path in config_file_names().map(|name| dir.join(name)) {
        match tokio::fs::canonicalize(&path).await {
            Ok(path) => return Ok(Some(path)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Try the next supported config file name.
            }
            Err(err) => return Err(err),
        }
    }
    Ok(None)
}

/// Parses a raw YAML string into [`v1::Configs`].
///
/// Version and schema diagnostics are appended to `diagnostics`; existing
/// diagnostics are retained.
/// `strict` decides whether those parse-time findings are errors; the file's
/// own `strict` key governs generation only and is not consulted here.
///
/// # Errors
///
/// Returns an error if the YAML cannot be parsed or if the configuration
/// schema is invalid for the detected version.
pub fn from_str<F: Copy + PartialEq>(
    raw_config: &str,
    config_dir: &Path,
    file_id: F,
    strict: Option<bool>,
    diagnostics: &mut Vec<Diagnostic<F>>,
) -> Result<v1::Configs<F>, ConfigError> {
    let value = yaml_spanned::from_str(raw_config).map_err(ConfigError::YAML)?;
    let version = parse_version(&value, file_id, strict, diagnostics)?;

    match version {
        Version::Latest | Version::V1 => {
            v1::parse_configs(&value, config_dir, file_id, strict, diagnostics)
        }
    }
}

/// An error that can occur while parsing a configuration file.
#[derive(thiserror::Error, Debug)]
pub enum ConfigError {
    /// A required key was missing from the configuration.
    #[error("{message}")]
    MissingKey {
        /// The name of the missing key.
        key: String,
        /// A human-readable description of the problem.
        message: String,
        /// The span of the surrounding value.
        span: Span,
    },
    /// A value had a type other than the one expected.
    #[error("{message}")]
    UnexpectedType {
        /// A human-readable description of the problem.
        message: String,
        /// The kinds that would have been accepted.
        expected: Vec<yaml_spanned::value::Kind>,
        /// The kind that was actually found.
        found: yaml_spanned::value::Kind,
        /// The span of the offending value.
        span: Span,
    },
    /// A mapping had a key that nothing reads.
    #[error("{message}")]
    UnknownKey {
        /// A human-readable description of the problem.
        message: String,
        /// The keys that would have been accepted.
        expected: Vec<String>,
        /// The span of the unknown key.
        span: Span,
    },
    /// An `allow` entry could not be parsed into a lint suppression.
    #[error("invalid `allow` entry `{entry}`: {source}")]
    InvalidAllowEntry {
        /// The entry as written.
        entry: String,
        /// Why the entry could not be parsed.
        #[source]
        source: globetrotter_model::lint::ParseAllowEntryError,
        /// The span of the offending entry.
        span: Span,
    },
    /// Deserialization of a value into a typed representation failed.
    #[error("{source}")]
    Serde {
        /// The underlying deserialization error.
        #[source]
        source: yaml_spanned::error::SerdeError,
        /// The span of the offending value.
        span: Span,
    },
    /// The underlying YAML could not be parsed.
    #[error(transparent)]
    YAML(#[from] yaml_spanned::Error),
}

impl ToDiagnostics for ConfigError {
    fn to_diagnostics<F: Copy + PartialEq>(&self, file_id: F) -> Vec<Diagnostic<F>> {
        match self {
            Self::MissingKey {
                message, key, span, ..
            } => vec![
                Diagnostic::error()
                    .with_message(format!("missing required key `{key}`"))
                    .with_labels(vec![
                        Label::secondary(file_id, span.clone()).with_message(message),
                    ]),
            ],
            Self::UnexpectedType {
                expected,
                found,
                span,
                ..
            } => {
                let expected = expected
                    .iter()
                    .map(|ty| format!("`{ty:?}`"))
                    .collect::<Vec<_>>()
                    .join(", or ");
                let diagnostic = Diagnostic::error()
                    .with_message(self.to_string())
                    .with_labels(vec![
                        Label::primary(file_id, span.clone())
                            .with_message(format!("expected {expected}")),
                    ])
                    .with_notes(vec![indoc::formatdoc!(
                        "
                        expected type {expected}
                           found type `{found:?}`
                        "
                    )]);
                vec![diagnostic]
            }
            Self::UnknownKey {
                message,
                expected,
                span,
            } => vec![Diagnostic::error().with_message(message).with_labels(
                vec![Label::primary(file_id, span.clone()).with_message(
                        format!("expected one of `{}`", expected.join("`, `")),
                    )],
            )],
            Self::InvalidAllowEntry {
                entry,
                source,
                span,
            } => vec![
                Diagnostic::error()
                    .with_message(self.to_string())
                    .with_labels(vec![
                        Label::primary(file_id, span.clone()).with_message(source.to_string()),
                    ])
                    .with_notes(vec![source.note(entry)]),
            ],
            Self::Serde { source, span } => vec![
                Diagnostic::error()
                    .with_message(self.to_string())
                    .with_labels(vec![
                        Label::primary(file_id, span.clone()).with_message(source.to_string()),
                    ]),
            ],
            Self::YAML(source) => {
                use yaml_spanned::error::ToDiagnostics;
                source.to_diagnostics(file_id)
            }
        }
    }
}

/// Parses the configuration `version` field from a YAML value.
///
/// A missing field resolves to [`Version::Latest`] and appends a warning, or an
/// error when `strict` is explicitly `true`.
///
/// # Errors
///
/// Returns an error if the `version` field is present but cannot be parsed
/// into a supported `Version` value.
pub fn parse_version<F>(
    value: &yaml_spanned::Spanned<Value>,
    file_id: F,
    strict: Option<bool>,
    diagnostics: &mut Vec<Diagnostic<F>>,
) -> Result<Version, ConfigError> {
    match value.get("version") {
        None => {
            let diagnostic = Diagnostic::warning_or_error(strict.unwrap_or(false))
                .with_message("missing version")
                .with_labels(vec![
                    Label::primary(file_id, value.span)
                        .with_message("no version is specified - assuming version 1"),
                ]);
            diagnostics.push(diagnostic);
            Ok(Version::Latest)
        }
        Some(yaml_spanned::Spanned {
            inner: Value::Number(n),
            ..
        }) if n.as_f64() == Some(1.0) => Ok(Version::V1),
        Some(value) => {
            let version = v1::parse::<Version>(value)?;
            Ok(version.into_inner())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ConfigError;
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::BTreeSet;
    use yaml_spanned::{Spanned, Value};

    /// Every settings key parses into the config's [`SettingsLayer`],
    /// including the `engine` and `absolute` spelling aliases.
    #[test_util::test]
    fn parses_settings_keys_and_aliases() -> eyre::Result<()> {
        use globetrotter_model::{TemplateEngine, diagnostics::Spanned};

        let raw = indoc::indoc! {r#"
            version: 1
            config:
              languages: ["en"]
              engine: handlebars
              strict: true
              check_templates: false
              dry_run: true
              absolute: true
              inputs:
                - ./translations/a.toml
              outputs:
                json:
                  - ./out/{{language}}.json
        "#};
        let mut diagnostics = vec![];
        let configs = super::from_str(raw, std::path::Path::new("."), (), None, &mut diagnostics)?;

        // Spanned comparisons ignore spans, so dummy spans match parsed ones.
        sim_assert_eq!(
            have: configs[0].config.settings,
            want: super::SettingsLayer {
                strict: Some(true),
                check_templates: Some(false),
                dry_run: Some(true),
                print_absolute_paths: Some(true),
                template_engine: Some(Spanned::dummy(TemplateEngine::Handlebars)),
            }
        );
        Ok(())
    }

    /// A config-wide `allow` list parses into typed suppression entries.
    #[test_util::test]
    fn parses_config_allow_list() -> eyre::Result<()> {
        use globetrotter_model::lint::{AllowEntry, LintCode};

        let raw = indoc::indoc! {r#"
            version: 1
            config:
              languages: ["en"]
              allow: ["lint:duplicate", "lint:llm-drift"]
              inputs:
                - ./translations/a.toml
              outputs:
                json:
                  - ./out/{{language}}.json
        "#};
        let mut diagnostics = vec![];
        let configs = super::from_str(raw, std::path::Path::new("."), (), None, &mut diagnostics)?;

        sim_assert_eq!(
            have: configs[0].config.allow,
            want: [
                AllowEntry::Code(LintCode::Duplicate),
                AllowEntry::Code(LintCode::LlmDrift),
            ]
            .into_iter()
            .collect()
        );
        Ok(())
    }

    /// A file with neither `config` nor `configs` parses to nothing but says
    /// so.
    #[test_util::test]
    fn warns_about_missing_configurations() -> eyre::Result<()> {
        use codespan_reporting::diagnostic::Severity;

        let mut diagnostics = vec![];
        let path = std::path::Path::new(".");
        let configs = super::from_str("version: 1", path, (), None, &mut diagnostics)?;

        assert!(configs.is_empty());
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].severity, Severity::Warning);
        assert_eq!(diagnostics[0].message, "empty configurations");
        Ok(())
    }

    /// Every target takes a path or a list of paths, under its name or its short
    /// form, Go a mapping with its package, and TypeScript also a mapping.
    /// Every path counts, also when an output appears under two names.
    #[test_util::test]
    fn parses_bindings() -> eyre::Result<()> {
        use super::v1::{Binding, Outputs};
        use crate::target::Target;

        let raw = indoc::indoc! {"
            version: 1
            config:
              languages: [en]
              inputs: [./translations.toml]
              outputs:
                json: ./out/{{language}}.json
                translations: ./out/second_{{language}}.json
                rs: ./out/translations.rs
                typescript:
                  type: [./out/a.ts, ./out/b.ts]
                  dts: ./out/c.ts
                typst: [./out/a.typ, ./out/b.typ]
                go: { path: ./out/translations.go, package: main }
        "};
        let mut diagnostics = vec![];
        let configs = super::from_str(raw, std::path::Path::new("."), (), None, &mut diagnostics)?;
        let outputs = &configs[0].config.outputs;

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(outputs.json.len(), 2);
        let expected = Outputs::new()
            .with_binding(Binding::new(Target::Rust, "./out/translations.rs"))
            .with_binding(Binding::new(Target::Typescript, "./out/a.ts"))
            .with_binding(Binding::new(Target::Typescript, "./out/b.ts"))
            .with_binding(Binding::new(Target::Typescript, "./out/c.ts"))
            .with_binding(Binding::new(Target::Typst, "./out/a.typ"))
            .with_binding(Binding::new(Target::Typst, "./out/b.typ"))
            .with_binding(
                Binding::new(Target::Golang, "./out/translations.go").with_namespace("main"),
            );
        sim_assert_eq!(have: outputs.bindings, want: expected.bindings);
        Ok(())
    }

    /// An output or option that nothing reads is an error, since ignoring it would
    /// look like success.
    #[test_util::test]
    fn rejects_unknown_outputs_and_options() {
        for (outputs, want) in [
            (
                "{ cobol: ./out/translations.cob }",
                "unknown output `cobol`",
            ),
            (
                "{ typescript: { type: ./out/translations.ts, name: x } }",
                "unknown `typescript` option `name`",
            ),
            (
                "{ json: { path: ./out/en.json, indent: 2 } }",
                "unknown `json` option `indent`",
            ),
        ] {
            let raw = indoc::formatdoc! {"
                version: 1
                config:
                  languages: [en]
                  inputs: [./translations.toml]
                  outputs: {outputs}
            "};
            let result =
                super::from_str(&raw, std::path::Path::new("."), (), None, &mut Vec::new());
            assert!(
                matches!(&result, Err(ConfigError::UnknownKey { message, .. }) if message == want),
                "{result:?}"
            );
        }
    }

    /// A misspelled key is an error at every level, since the config would do
    /// something else than it says.
    /// So is a YAML merge, which the parser does not resolve.
    #[test_util::test]
    fn rejects_unknown_keys() {
        for (raw, want) in [
            (
                "{ version: 1, configuration: {} }",
                "unknown key `configuration`",
            ),
            (
                "{ version: 1, config: { check_template: false } }",
                "unknown config option `check_template`",
            ),
            (
                "{ version: 1, configs: { api: { <<: { languages: [en] } } } }",
                "unknown config option `<<`",
            ),
            (
                "{ version: 1, config: { inputs: [{ path: a.toml, excludes: b.toml }] } }",
                "unknown input option `excludes`",
            ),
        ] {
            let path = std::path::Path::new(".");
            let result = super::from_str(raw, path, (), None, &mut Vec::new());
            assert!(
                matches!(&result, Err(ConfigError::UnknownKey { message, .. }) if message == want),
                "{result:?}"
            );
        }
    }

    /// The schema is written by hand, so it must accept exactly the keys that the
    /// parser reads.
    #[test_util::test]
    fn schema_lists_every_config_key() -> eyre::Result<()> {
        let schema = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../globetrotter.schema.json"
        );
        let schema: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(schema)?)?;
        let keys = schema["definitions"]["config"]["properties"]
            .as_object()
            .ok_or_else(|| eyre::eyre!("the schema has no config"))?;
        sim_assert_eq!(
            have: keys.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            want: super::v1::CONFIG_KEYS.iter().copied().collect::<BTreeSet<_>>()
        );
        Ok(())
    }

    /// An input's `exclude` accepts one pattern or a list of patterns.
    #[test_util::test]
    fn parses_exclude_as_string_or_sequence() -> eyre::Result<()> {
        let raw = indoc::indoc! {"
            version: 1
            configs:
              app:
                languages: [en]
                inputs:
                  - path: ./translations/**/*.toml
                    exclude: ./translations/drafts/*.toml
                  - path: ./translations/**/*.toml
                    exclude:
                      - ./translations/drafts/*.toml
                      - ./translations/legacy.toml
                outputs:
                  json: ./out/{{language}}.json
        "};
        let mut diagnostics = vec![];
        let configs = super::from_str(raw, std::path::Path::new("."), (), None, &mut diagnostics)?;

        let excludes: Vec<Vec<&str>> = configs[0]
            .config
            .inputs
            .iter()
            .map(|input| {
                input
                    .exclude
                    .iter()
                    .map(|pattern| pattern.as_ref().as_str())
                    .collect()
            })
            .collect();
        sim_assert_eq!(
            have: excludes,
            want: vec![
                vec!["./translations/drafts/*.toml"],
                vec!["./translations/drafts/*.toml", "./translations/legacy.toml"],
            ]
        );
        Ok(())
    }

    /// A bare lint code is rejected in the config file just as it is in a
    /// translation file, so the `lint:` prefix stays the only spelling.
    #[test_util::test]
    fn rejects_unprefixed_config_allow_entry() {
        use globetrotter_model::lint::ParseAllowEntryError;

        let raw = indoc::indoc! {r#"
            version: 1
            config:
              languages: ["en"]
              allow: ["duplicate"]
        "#};
        let mut diagnostics = vec![];
        let result = super::from_str(raw, std::path::Path::new("."), (), None, &mut diagnostics);
        assert!(
            matches!(
                &result,
                Err(ConfigError::InvalidAllowEntry {
                    entry,
                    source: ParseAllowEntryError::MissingPrefix,
                    ..
                }) if entry == "duplicate"
            ),
            "{result:?}"
        );
    }

    /// Numeric, string, and prefixed version-one spellings parse identically.
    #[test_util::test]
    fn test_parse_version() -> eyre::Result<()> {
        fn parse_version_wrapper(
            value: impl Into<Spanned<Value>>,
            strict: bool,
        ) -> Result<super::Version, ConfigError> {
            let mut diagnostics = vec![];

            super::parse_version(&value.into(), (), Some(strict), &mut diagnostics)
        }

        let have = parse_version_wrapper(
            Value::Mapping([("version".into(), 1.into())].into_iter().collect()),
            true,
        )?;
        sim_assert_eq!(
            have: have,
            want: super::Version::V1
        );

        let have = parse_version_wrapper(
            Value::Mapping([("version".into(), "1".into())].into_iter().collect()),
            true,
        )?;
        sim_assert_eq!(
            have: have,
            want: super::Version::V1
        );

        let have = parse_version_wrapper(
            Value::Mapping([("version".into(), "v1".into())].into_iter().collect()),
            true,
        )?;
        sim_assert_eq!(
            have: have,
            want: super::Version::V1
        );
        Ok(())
    }
}
