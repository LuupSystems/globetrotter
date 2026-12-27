//! Template analysis for linting.
//!
//! A lint needs to know what a template does with each name it references.
//! Whether it is an argument of the key, or a field of an item that the template
//! iterates over, decides which names have to be declared.
//! Whether the value reaches the output, or only selects a wording, decides which
//! names every language of a key must share.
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
    /// Names of the key's arguments, whichever way the template uses them.
    pub arguments: BTreeSet<String>,
    /// Values that reach the output: interpolated, passed to a helper, or iterated.
    /// A field is named by its path from the argument, such as `items.price`, whichever way
    /// the template reaches it, and the values that it is a part of are listed too.
    /// Every language of a key must reference these.
    /// A name that only selects a wording, such as the parameter of a conditional
    /// block, is not one of them: a language without the distinction may leave it out.
    pub substituted: BTreeSet<String>,
    /// Conditions whose two branches are identical and therefore have no
    /// effect, as written in the template (`{{#if my_condition}}`).
    pub dead_conditions: Vec<String>,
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
