//! Template analysis for linting.
//!
//! A lint needs to know which value each name in a template refers to, and what the template
//! does with it.
//! The value decides which names have to be declared: an argument of the key has to be, a
//! field of an item that the template iterates over does not.
//! Whether the value reaches the output, or only selects a wording, decides which values every
//! language of a key must share.
//!
//! A template does not always settle which value a name refers to.
//! The [`Analysis`] then keeps every value that it may be, and a lint makes only the claims
//! that hold for all of them.
//!
//! The analysis result is engine-independent; producing it is not.
//! Each supported engine has a submodule that walks that engine's own syntax
//! tree, and [`crate::template::Analyzer::for_engine`] is the one place that maps a
//! [`TemplateEngine`] to it.
//! Adding an engine means adding a submodule and one match arm there.

mod handlebars;

use crate::{Arguments, TemplateEngine};
use std::collections::BTreeSet;

/// How a template uses the names it references.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// The names that the template references, each as what it may refer to.
    references: BTreeSet<Reference>,
    /// Conditions whose two branches are identical and therefore have no
    /// effect, as written in the template (`{{#if my_condition}}`).
    pub dead_conditions: Vec<String>,
}

impl Analysis {
    /// The arguments of the key that the template uses for certain.
    ///
    /// A name that may refer to several values is no certain use of any of them.
    pub fn arguments(&self) -> impl Iterator<Item = &str> {
        self.references
            .iter()
            .filter_map(|reference| match reference.values.as_slice() {
                [value] if value.origin == Origin::Arguments => value.names.first(),
                _ => None,
            })
            .map(String::as_str)
    }

    /// Whether a name in the template may refer to `argument`, to a part of it, or to all
    /// arguments at once.
    #[must_use]
    pub fn may_use(&self, argument: &str) -> bool {
        let mut values = self
            .references
            .iter()
            .flat_map(|reference| &reference.values);
        values.any(|value| {
            let is_argument = value.names.first().is_none_or(|first| first == argument);
            value.origin == Origin::Arguments && is_argument
        })
    }

    /// The values that this template puts into the text for certain and that `other` cannot,
    /// each as the path that leads to it from the arguments, such as `items.price`.
    ///
    /// A name that may refer to several values is reported as the first of them, and only if
    /// `other` can put none of them into its text.
    pub fn missing_from(&self, other: &Self) -> impl Iterator<Item = String> {
        self.references
            .iter()
            .filter(|reference| matches!(reference.role, Role::Interpolated | Role::Formatted))
            .filter(|reference| {
                let mut values = reference.values.iter();
                values.all(|value| value.origin == Origin::Arguments && !other.may_render(value))
            })
            .filter_map(|reference| reference.values.first())
            .map(|value| match value.names.as_slice() {
                [] => "this".to_string(),
                names => names.join("."),
            })
    }

    /// Whether the template may put `value`, which comes from the arguments, or a part of it
    /// into its text.
    fn may_render(&self, value: &Value) -> bool {
        self.references.iter().any(|reference| {
            // A helper can render any field of what it is given.
            let is_given = matches!(reference.role, Role::Formatted | Role::Passed);
            let mut values = reference.values.iter();
            reference.role != Role::Control
                && values.any(|own| match own.origin {
                    Origin::Arguments => {
                        own.names.starts_with(&value.names)
                            || is_given && value.names.starts_with(&own.names)
                    }
                    // An unknown value can be any value that has the fields named on it.
                    Origin::Unknown => !own.names.is_empty() && value.names.ends_with(&own.names),
                })
        })
    }
}

/// A name in a template, as what it may refer to and what the template does with that.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reference {
    /// What the template does with the value.
    role: Role,
    /// The values that the name may refer to, never none.
    ///
    /// They are several where the arguments that the template is rendered with decide.
    /// The one in the innermost block comes first.
    values: Vec<Value>,
}

/// What a template does with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    /// The value is put into the text as it is.
    Interpolated,
    /// The value is passed to a helper whose result is put into the text.
    Formatted,
    /// The value is passed to a helper that renders a block or returns the value of one.
    /// The value, a part of it or nothing of it may reach the text.
    Passed,
    /// The value selects a wording or repeats one, as the parameter of `if` or `each` does.
    /// It is no part of the text, so a language without the distinction may leave it out.
    Control,
}

/// A value that a template refers to, as the names that lead to it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Value {
    /// Where the names start.
    origin: Origin,
    /// The names of the fields from there, such as `items` and `price` for `items.price`.
    /// The items of a list share the names of the list.
    names: Vec<String>,
}

/// Where the names of a [`Value`] start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    /// The arguments of the key.
    Arguments,
    /// A value that the template does not determine, such as what a helper of the
    /// application returns or renders its block with.
    Unknown,
}

/// A template that its engine refuses to compile.
///
/// The message is the engine's own one-line reason, suitable as a diagnostic
/// label; it never includes a source excerpt.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CompileError {
    /// The engine's reason for rejecting the template.
    pub message: String,
}

/// The analysis function of one template engine.
///
/// Resolve it once from the configured engine; a `None` from
/// [`Analyzer::for_engine`] means the engine has no analysis support, and
/// callers skip template checks entirely instead of asking per template.
#[derive(Clone, Copy)]
pub struct Analyzer(fn(&str, &Arguments) -> Result<Analysis, CompileError>);

impl Analyzer {
    /// The analyzer for `engine`, if it has one.
    ///
    /// The match is exhaustive so that a new [`TemplateEngine`] variant forces
    /// a decision here.
    #[must_use]
    pub fn for_engine(engine: &TemplateEngine) -> Option<Self> {
        match engine {
            TemplateEngine::Handlebars => Some(Self(handlebars::analyze)),
            TemplateEngine::Golang
            | TemplateEngine::Mustache
            | TemplateEngine::Jinja2
            | TemplateEngine::Other(_) => None,
        }
    }

    /// Analyzes `source` as a template of this engine, for a key that declares `arguments`.
    ///
    /// # Errors
    ///
    /// Returns a [`CompileError`] if the engine rejects `source`.
    pub fn analyze(self, source: &str, arguments: &Arguments) -> Result<Analysis, CompileError> {
        (self.0)(source, arguments)
    }
}

#[cfg(test)]
mod tests {
    use super::Analyzer;
    use crate::{Arguments, TemplateEngine};

    /// Only Handlebars has analysis support; other engines are not guessed at.
    #[test_util::test]
    fn resolves_by_engine() {
        let analyzer = Analyzer::for_engine(&TemplateEngine::Handlebars);
        assert!(
            analyzer.is_some_and(|analyzer| analyzer
                .analyze("{{name}}", &Arguments::default())
                .is_ok())
        );
        for engine in [
            TemplateEngine::Jinja2,
            TemplateEngine::Golang,
            TemplateEngine::Mustache,
            TemplateEngine::Other("tera".to_string()),
        ] {
            assert!(Analyzer::for_engine(&engine).is_none(), "{engine:?}");
        }
    }
}
