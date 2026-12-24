//! Names of the functions and parameters in generated bindings.

use crate::{ArgumentType, Translations};
use convert_case::Casing as _;
use itertools::Itertools as _;

pub use convert_case::Case;

/// The characters that separate the words of a key or an argument.
const SEPARATORS: [char; 6] = [' ', '_', '-', '.', ':', '/'];

/// How the bindings of one language name their functions and parameters.
///
/// A name that is a keyword or taken gets a trailing underscore.
#[derive(Debug, Clone, Copy)]
pub struct Naming {
    /// The case of the function for a key.
    pub function_case: Case<'static>,
    /// The case of the parameter for an argument.
    pub parameter_case: Case<'static>,
    /// The keywords of the language.
    pub keywords: &'static [&'static str],
    /// Names with another meaning next to the functions.
    pub taken_functions: &'static [&'static str],
    /// Names with another meaning inside the functions.
    pub taken_parameters: &'static [&'static str],
}

/// The function generated for one translation key.
///
/// The key and the argument names consist of ASCII letters, digits, spaces and
/// `_-.:/`, so they need no escaping in a string literal of any language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function<'a> {
    /// The translation key.
    pub key: &'a str,
    /// The name of the function.
    pub name: String,
    /// One parameter per argument of the key, sorted by the names of the arguments.
    pub parameters: Vec<Parameter<'a>>,
}

/// The parameter generated for one argument of a translation key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter<'a> {
    /// The name of the argument in the templates.
    pub argument: &'a str,
    /// The name of the parameter.
    pub name: String,
    /// The declared type of the argument.
    pub argument_type: ArgumentType,
}

/// A name in the catalog or the config that generated bindings cannot use.
#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum Error {
    /// A key has no function name.
    #[error(
        "key `{key}` cannot name a function: start it with a letter and use only ASCII letters, digits, spaces and `_-.:/`"
    )]
    InvalidKey {
        /// The translation key.
        key: String,
    },
    /// An argument has no parameter name.
    #[error(
        "argument `{argument}` of key `{key}` cannot name a parameter: start it with a letter and use only ASCII letters, digits, spaces and `_-.:/`"
    )]
    InvalidArgument {
        /// The translation key that declares the argument.
        key: String,
        /// The name of the argument.
        argument: String,
    },
    /// Several keys have the same function name.
    #[error("keys {} have the same function name `{name}`", quoted(keys))]
    DuplicateKeys {
        /// The function name.
        name: String,
        /// The translation keys.
        keys: Vec<String>,
    },
    /// Several arguments of a key have the same parameter name.
    #[error(
        "arguments {} of key `{key}` have the same parameter name `{name}`",
        quoted(arguments)
    )]
    DuplicateArguments {
        /// The translation key that declares the arguments.
        key: String,
        /// The parameter name.
        name: String,
        /// The names of the arguments.
        arguments: Vec<String>,
    },
    /// The package, namespace or class of the generated file is not a name.
    #[error(
        "`{name}` cannot name a package, namespace or class: use an identifier that is no keyword"
    )]
    InvalidName {
        /// The configured package or namespace, or the name of the file.
        name: String,
    },
}

fn quoted(names: &[String]) -> String {
    names.iter().map(|name| format!("`{name}`")).join(", ")
}

impl Naming {
    /// Names the function for every key and the parameter for each of its
    /// arguments, in the order of the catalog.
    ///
    /// # Errors
    ///
    /// Returns an error if a key or an argument does not form a name, or if
    /// several of them form the same one.
    pub fn functions<'a>(
        &self,
        translations: &'a Translations,
    ) -> Result<Vec<Function<'a>>, Error> {
        let functions: Vec<_> = translations
            .0
            .iter()
            .map(|(key, translation)| {
                let key = key.as_ref().as_str();
                Ok(Function {
                    key,
                    name: self.function_name(key).ok_or_else(|| Error::InvalidKey {
                        key: key.to_string(),
                    })?,
                    parameters: self.parameters(key, &translation.arguments)?,
                })
            })
            .try_collect()?;

        if let Some(duplicate) = functions.iter().duplicates_by(|it| &it.name).next() {
            let same_name = functions.iter().filter(|it| it.name == duplicate.name);
            return Err(Error::DuplicateKeys {
                name: duplicate.name.clone(),
                keys: same_name.map(|it| it.key.to_string()).collect(),
            });
        }
        Ok(functions)
    }

    /// The name of the function for a key, or `None` if the key does not form one.
    #[must_use]
    pub fn function_name(&self, key: &str) -> Option<String> {
        self.name(key, self.function_case, self.taken_functions)
    }

    fn parameters<'a>(
        &self,
        key: &str,
        arguments: &'a crate::Arguments,
    ) -> Result<Vec<Parameter<'a>>, Error> {
        // A call that passes its arguments by position must not change its meaning
        // when a catalog lists them in another order.
        let parameters: Vec<_> = arguments
            .iter()
            .sorted_by_key(|(argument, _)| *argument)
            .map(|(argument, argument_type)| {
                Ok(Parameter {
                    argument,
                    name: self
                        .name(argument, self.parameter_case, self.taken_parameters)
                        .ok_or_else(|| Error::InvalidArgument {
                            key: key.to_string(),
                            argument: argument.clone(),
                        })?,
                    argument_type: *argument_type,
                })
            })
            .try_collect()?;

        if let Some(duplicate) = parameters.iter().duplicates_by(|it| &it.name).next() {
            let same_name = parameters.iter().filter(|it| it.name == duplicate.name);
            return Err(Error::DuplicateArguments {
                key: key.to_string(),
                name: duplicate.name.clone(),
                arguments: same_name.map(|it| it.argument.to_string()).collect(),
            });
        }
        Ok(parameters)
    }

    /// The name for a key or an argument, or `None` if it does not form one.
    fn name(&self, source: &str, case: Case<'_>, taken: &[&str]) -> Option<String> {
        let is_allowed =
            |character: char| character.is_ascii_alphanumeric() || SEPARATORS.contains(&character);
        let mut name = source.replace(SEPARATORS, "_").to_case(case);
        if !source.chars().all(is_allowed)
            || !name.starts_with(|first: char| first.is_ascii_alphabetic())
        {
            return None;
        }
        if self.keywords.contains(&name.as_str()) || taken.contains(&name.as_str()) {
            name.push('_');
        }
        Some(name)
    }

    /// Checks that the generated file can have a package, namespace or class called
    /// `name`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidName`] if it is a keyword or not an identifier.
    pub fn check_name(&self, name: &str) -> Result<(), Error> {
        let is_allowed = |character: char| character.is_ascii_alphanumeric() || character == '_';
        if name.chars().all(is_allowed)
            && name.starts_with(|first: char| !first.is_ascii_digit())
            && name != "_"
            && !self.keywords.contains(&name)
        {
            Ok(())
        } else {
            Err(Error::InvalidName {
                name: name.to_string(),
            })
        }
    }
}

impl Function<'_> {
    /// Formats every parameter and separates them with commas.
    pub fn join_parameters(&self, format: impl Fn(&Parameter<'_>) -> String) -> String {
        self.parameters.iter().map(format).join(", ")
    }
}

/// The variant of the generated Rust enum for a key, such as
/// `TranslationGreeting` for `translation.greeting`.
#[must_use]
pub fn rust_variant(key: &str) -> String {
    key.replace(' ', "")
        .replace(['-', '.'], "_")
        .to_case(Case::UpperCamel)
}

#[cfg(test)]
mod tests {
    use super::{Case, Error, Naming};
    use crate::Translations;
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;

    const NAMING: Naming = Naming {
        function_case: Case::UpperCamel,
        parameter_case: Case::Snake,
        keywords: &["type"],
        taken_functions: &["Message"],
        taken_parameters: &[],
    };

    fn catalog(toml: &str) -> eyre::Result<Translations> {
        Ok(Translations::from_str(toml, 0, true, &mut vec![])?)
    }

    /// Reserved names get an underscore, the original names are kept for rendering,
    /// and the parameters do not follow the order of the catalog.
    #[test_util::test]
    fn names_functions_and_parameters() -> eyre::Result<()> {
        let catalog = catalog(indoc::indoc! {r#"
            [message]
            en = "Hello"

            ["shopping-cart:log in"]
            en = "{{type}} {{itemCount}}"
            arguments = ["type", "itemCount"]
        "#})?;
        let functions = NAMING.functions(&catalog)?;
        let names: Vec<_> = functions
            .iter()
            .map(|function| {
                let parameters = function.parameters.iter();
                let parameters = parameters.map(|it| (it.argument, it.name.as_str()));
                (function.key, function.name.as_str(), parameters.collect())
            })
            .collect();
        sim_assert_eq!(
            have: names,
            want: vec![
                ("message", "Message_", vec![]),
                (
                    "shopping-cart:log in",
                    "ShoppingCartLogIn",
                    vec![("itemCount", "item_count"), ("type", "type_")]
                ),
            ]
        );
        Ok(())
    }

    /// Names that are no identifiers or not unique are errors that name every key
    /// and argument involved.
    #[test_util::test]
    fn rejects_unusable_names() -> eyre::Result<()> {
        for (toml, want) in [
            (
                r#""404" = { en = "Not found" }"#,
                Error::InvalidKey { key: "404".into() },
            ),
            (
                r#""größe" = { en = "Size" }"#,
                Error::InvalidKey {
                    key: "größe".into(),
                },
            ),
            (
                r#"a = { en = "{{ü}}", arguments = { "ü" = "any" } }"#,
                Error::InvalidArgument {
                    key: "a".into(),
                    argument: "ü".into(),
                },
            ),
            (
                indoc::indoc! {r#"
                    "a.b" = { en = "1" }
                    a_b = { en = "2" }
                "#},
                Error::DuplicateKeys {
                    name: "AB".into(),
                    keys: vec!["a.b".into(), "a_b".into()],
                },
            ),
            (
                r#"a = { en = "{{b-c}} {{b_c}}", arguments = { "b-c" = "any", b_c = "any" } }"#,
                Error::DuplicateArguments {
                    key: "a".into(),
                    name: "b_c".into(),
                    arguments: vec!["b-c".into(), "b_c".into()],
                },
            ),
        ] {
            assert_eq!(NAMING.functions(&catalog(toml)?), Err(want), "{toml}");
        }
        Ok(())
    }

    #[test_util::test]
    fn checks_names() {
        assert_eq!(NAMING.check_name("_catalog2"), Ok(()));
        for name in ["", "_", "type", "my-app", "2d", "a.b"] {
            let invalid = Error::InvalidName {
                name: name.to_string(),
            };
            assert_eq!(NAMING.check_name(name), Err(invalid));
        }
    }
}
