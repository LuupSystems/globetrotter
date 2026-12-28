//! Source parsing separates references from catalog matching and per-config policy.

use super::GeneratedName;
use crate::target::Target;
use globetrotter_model::diagnostics::Span;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Javascript,
    Typescript,
    Tsx,
    #[cfg(feature = "tree-sitter")]
    AngularExpression,
    Rust,
    Go,
    Python,
    Ruby,
    Php,
    Java,
    Kotlin,
    Swift,
    Dart,
    Elixir,
    Lua,
    Zig,
    CSharp,
    Cpp,
    Typst,
    Html,
    Vue,
    Svelte,
    Astro,
}

impl Dialect {
    /// The bindings that code in this language uses.
    pub(super) fn targets(self) -> &'static [Target] {
        match self {
            Self::Rust => &[Target::Rust],
            Self::Go => &[Target::Golang],
            Self::Python => &[Target::Python],
            Self::Java | Self::Kotlin => &[Target::Java, Target::Kotlin],
            Self::CSharp => &[Target::Csharp],
            Self::Cpp => &[Target::Cpp],
            Self::Swift => &[Target::Swift],
            Self::Dart => &[Target::Dart],
            Self::Zig => &[Target::Zig],
            Self::Php => &[Target::Php],
            Self::Ruby => &[Target::Ruby],
            Self::Elixir => &[Target::Elixir],
            Self::Lua => &[Target::Lua],
            _ => &[],
        }
    }

    /// Whether a call in the source is one for certain, so that its key can be checked.
    ///
    /// Without a parser, a call cannot be told from other text.
    /// In C++, only the preprocessor knows what a call is: `t("title")` can be a macro that
    /// makes another key of it.
    pub(super) fn has_checkable_calls(self) -> bool {
        cfg!(feature = "tree-sitter") && self != Self::Cpp
    }

    pub(super) fn for_path(path: &Path) -> Option<Self> {
        // The expressions of a Blade template are text to PHP.
        if path.to_string_lossy().ends_with(".blade.php") {
            return None;
        }
        Some(
            match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
                "ts" | "mts" | "cts" => Self::Typescript,
                "tsx" => Self::Tsx,
                "js" | "jsx" | "mjs" | "cjs" => Self::Javascript,
                "rs" => Self::Rust,
                "go" => Self::Go,
                "py" => Self::Python,
                "rb" | "rake" => Self::Ruby,
                "php" | "phtml" => Self::Php,
                "java" => Self::Java,
                "kt" | "kts" => Self::Kotlin,
                "swift" => Self::Swift,
                "dart" => Self::Dart,
                "ex" | "exs" => Self::Elixir,
                "lua" => Self::Lua,
                "zig" => Self::Zig,
                "cs" => Self::CSharp,
                // A `.h` file can also be C or Objective-C, which the C++ grammar mostly reads.
                "cpp" | "cc" | "cxx" | "c++" | "cppm" | "ixx" | "hpp" | "hh" | "hxx" | "h++"
                | "h" | "inl" | "ipp" | "tpp" => Self::Cpp,
                "typ" => Self::Typst,
                "html" | "htm" => Self::Html,
                "vue" => Self::Vue,
                "svelte" => Self::Svelte,
                "astro" => Self::Astro,
                _ => return None,
            },
        )
    }
}

#[derive(Default)]
pub(super) struct References {
    pub literals: BTreeSet<String>,
    /// Names that generated bindings could have given to keys.
    pub names: BTreeSet<GeneratedName>,
    pub dynamic: Vec<DynamicReference>,
    /// Recognized translation calls whose key argument is a string literal.
    pub calls: Vec<CallReference>,
    /// Where the first syntax is that the parser could not read.
    /// References are still collected around it, but some may be missing.
    pub syntax_error: Option<usize>,
}

impl References {
    /// Keeps the first of the syntax errors in a file, whose parts are not read in order.
    pub(super) fn add_syntax_error(&mut self, offset: Option<usize>) {
        self.syntax_error = self.syntax_error.into_iter().chain(offset).min();
    }
}

#[derive(Clone)]
pub(crate) struct DynamicReference {
    pub prefix: Option<String>,
    pub span: Span,
}

/// A translation call with a literal key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CallReference {
    pub key: String,
    /// The span of the key argument.
    pub span: Span,
    /// The complete set of template arguments the call passes.
    ///
    /// `None` means the arguments are not statically visible, such as a spread, a variable
    /// holding the arguments, or a language whose call shape the scanner does not interpret.
    pub arguments: Option<Vec<CallArgument>>,
}

/// One named template argument of a [`CallReference`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CallArgument {
    pub name: String,
    /// The span of the whole argument, including its name.
    pub span: Span,
    pub value: ArgumentValue,
}

/// The statically known kind of an argument value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    all(not(feature = "tree-sitter"), not(test)),
    expect(
        dead_code,
        reason = "Only the syntax-aware scanner and the call-check tests build argument values; text scans report no calls, but the shared call checks still match every value kind."
    )
)]
pub(crate) enum ArgumentValue {
    String,
    Number,
    Boolean,
    /// Any other expression, whose type the scanner does not infer.
    Other,
}

#[cfg_attr(
    not(feature = "tree-sitter"),
    expect(
        clippy::unnecessary_wraps,
        reason = "The parser-enabled implementation is fallible; both feature configurations share this scanner interface."
    )
)]
pub(super) fn scan(
    path: &Path,
    content: &str,
    functions: &[String],
) -> std::io::Result<References> {
    #[cfg(feature = "tree-sitter")]
    {
        super::syntax::scan(path, content, functions)
    }
    #[cfg(not(feature = "tree-sitter"))]
    {
        let _ = functions;
        Ok(scan_text(path, content))
    }
}

#[cfg(not(feature = "tree-sitter"))]
fn scan_text(path: &Path, content: &str) -> References {
    let literals: BTreeSet<String> = content
        .split(|c| !super::is_key_char(c))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let names = Dialect::for_path(path)
        .into_iter()
        .flat_map(Dialect::targets)
        .flat_map(|&target| {
            content
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .map(move |name| GeneratedName {
                    target,
                    name: name.to_owned(),
                })
        })
        .collect();
    let mut references = References {
        names,
        literals,
        dynamic: Vec::new(),
        calls: Vec::new(),
        syntax_error: None,
    };
    for (pos, _) in content.match_indices("${") {
        let Some(before) = content.get(..pos) else {
            continue;
        };
        let prefix: String = before
            .chars()
            .rev()
            .take_while(|c| super::is_key_char(*c))
            .collect();
        let prefix: String = prefix.chars().rev().collect();
        if prefix.contains('.') {
            references.dynamic.push(DynamicReference {
                span: pos - prefix.len()..pos + 2,
                prefix: Some(prefix),
            });
        }
    }
    references
}
