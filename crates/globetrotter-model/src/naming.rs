//! Names of the functions and parameters in generated bindings.

use crate::{ArgumentType, Translations};
use convert_case::Casing as _;
use itertools::Itertools as _;

pub use convert_case::Case;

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
/// The key and the argument names consist of ASCII letters, digits, spaces, `_`,
/// `-` and `.`, so they need no escaping in a string literal or a comment of any
/// language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function<'a> {
    /// The translation key.
    pub key: &'a str,
    /// The name of the function.
    pub name: String,
    /// One parameter per argument of the key.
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
        "key `{key}` cannot name a function: start it with a letter and use only ASCII letters, digits, `_`, `-`, `.` and spaces"
    )]
    InvalidKey {
        /// The translation key.
        key: String,
    },
    /// An argument has no parameter name.
    #[error(
        "argument `{argument}` of key `{key}` cannot name a parameter: start it with a letter and use only ASCII letters, digits, `_`, `-`, `.` and spaces"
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
    /// The namespace of the generated file is not an identifier.
    #[error(
        "`{namespace}` cannot be the namespace of the bindings, set `namespace` to another one"
    )]
    InvalidNamespace {
        /// The configured or derived namespace.
        namespace: String,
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
                    name: self
                        .name(key, self.function_case, self.taken_functions)
                        .ok_or_else(|| Error::InvalidKey {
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

    fn parameters<'a>(
        &self,
        key: &str,
        arguments: &'a crate::Arguments,
    ) -> Result<Vec<Parameter<'a>>, Error> {
        let parameters: Vec<_> = arguments
            .iter()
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
        let is_allowed = |character: char| {
            character.is_ascii_alphanumeric() || matches!(character, ' ' | '_' | '-' | '.')
        };
        let mut name = convert(source, case);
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
}

/// Converts a key or an argument to `case`, with `.` and `-` separating words.
#[must_use]
pub fn convert(name: &str, case: Case<'_>) -> String {
    name.replace(' ', "").replace(['-', '.'], "_").to_case(case)
}

/// Checks that `namespace` is an identifier of ASCII letters, digits and `_`.
///
/// # Errors
///
/// Returns [`Error::InvalidNamespace`] if it is not.
pub fn check_namespace(namespace: &str) -> Result<(), Error> {
    let is_allowed = |character: char| character.is_ascii_alphanumeric() || character == '_';
    if namespace.chars().all(is_allowed)
        && namespace.starts_with(|first: char| first.is_ascii_alphabetic())
    {
        Ok(())
    } else {
        Err(Error::InvalidNamespace {
            namespace: namespace.to_string(),
        })
    }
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

    /// Reserved names get an underscore, and the original names are kept for
    /// rendering.
    #[test_util::test]
    fn names_functions_and_parameters() -> eyre::Result<()> {
        let catalog = catalog(indoc::indoc! {r#"
            [message]
            en = "Hello"

            [shopping-cart.item_count]
            en = "{{type}} {{itemCount}}"
            arguments = { type = "string", itemCount = "integer" }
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
                    "shopping-cart.item_count",
                    "ShoppingCartItemCount",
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
}
