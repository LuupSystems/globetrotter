//! JSON representations of translations for one language.

use crate::{Language, TemplateEngine, diagnostics::Spanned};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// A single translation in the JSON output for one language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Translation {
    /// A plain, non-templated string.
    #[serde(rename = "literal")]
    Literal(String),
    /// A template string to be rendered by a template engine.
    #[serde(rename = "template")]
    Template(String),
}

/// Schema version of the JSON translation output.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize, Default,
)]
pub enum Version {
    /// Version 1 of the schema.
    #[serde(rename = "1", alias = "v1", alias = "latest")]
    #[default]
    V1,
}

/// Errors that can occur while producing JSON translations.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// A required translation key was missing for the requested language.
    #[error("missing translation of key {key:?} for language {language:?}")]
    MissingKey {
        /// The key that was missing a translation.
        key: Spanned<String>,
        /// The language the translation was missing for.
        language: Language,
    },
    /// JSON serialization failed.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// The JSON representation of all translations for a single language.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Translations {
    /// The schema version.
    #[serde(default)]
    pub version: Version,
    /// The template engine used to render template translations, if any.
    pub template_engine: Option<TemplateEngine>,
    /// The language these translations are for.
    pub language: Language,
    /// The translations, keyed by their dotted key path.
    pub translations: IndexMap<String, Translation>,
}

impl crate::Translations {
    /// Builds the JSON representation for one language.
    ///
    /// When `strict` is `false`, a missing value is replaced with a descriptive
    /// placeholder string, which is a template for a key with arguments like its
    /// other texts.
    /// When `strict` is `true`, it returns [`Error::MissingKey`] instead.
    ///
    /// # Errors
    ///
    /// Returns an error if a required translation is missing while `strict`
    /// is enabled.
    pub fn translations_json(
        &self,
        language: Language,
        template_engine: Option<TemplateEngine>,
        strict: bool,
    ) -> Result<Translations, Error> {
        let translations = self
            .0
            .iter()
            .map(|(key, translation)| {
                let text = match translation.language.get(&language) {
                    Some(text) => text.as_ref().clone(),
                    None if strict => {
                        return Err(Error::MissingKey {
                            key: key.clone(),
                            language,
                        });
                    }
                    None => format!("missing translation {key} for {language:?}"),
                };
                let value = if translation.is_template() {
                    Translation::Template(text)
                } else {
                    Translation::Literal(text)
                };
                Ok((key.clone().into_inner(), value))
            })
            .collect::<Result<IndexMap<_, _>, _>>()?;
        Ok(Translations {
            version: Version::V1,
            template_engine,
            translations,
            language,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Translation, Version};
    use crate::{Language, Translations};
    use color_eyre::eyre;

    /// The moving `latest` input alias resolves to the only supported schema
    /// while serialization remains pinned to its stable version number.
    #[test_util::test]
    fn latest_alias_resolves_to_v1() -> serde_json::Result<()> {
        assert_eq!(serde_json::from_str::<Version>(r#""latest""#)?, Version::V1);
        assert_eq!(serde_json::to_string(&Version::V1)?, r#""1""#);
        Ok(())
    }

    /// An application treats every language of a key the same way, so a placeholder
    /// has the kind of the texts that it stands in for.
    #[test_util::test]
    fn placeholders_have_the_kind_of_their_key() -> eyre::Result<()> {
        let catalog = indoc::indoc! {r#"
            greeting = { en = "Hello {{name}}", arguments = { name = "string" } }
            title = { en = "Inbox" }
        "#};
        let catalog = Translations::from_str(catalog, 0, false, &mut vec![])?;
        let json = catalog.translations_json(Language::De, None, false)?;
        assert!(matches!(
            json.translations.get("greeting"),
            Some(Translation::Template(text)) if text == "missing translation greeting for De"
        ));
        assert!(matches!(
            json.translations.get("title"),
            Some(Translation::Literal(text)) if text == "missing translation title for De"
        ));
        Ok(())
    }
}
