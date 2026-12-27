//! Syntax-aware scanning includes scripts and expressions embedded in web templates.

use super::GeneratedName;
use super::source::{CallReference, Dialect, DynamicReference, References};
use literals::{constructs_string, first_interpolation, literal, literal_prefix};
use web::{AttributeSource, merge_expression, visit_template};

mod angular;
mod calls;
mod css;
mod literals;
#[cfg(test)]
mod tests;
mod web;
use std::io;
use std::path::Path;
use tree_sitter::{Language, Node, Parser, Range};

impl Dialect {
    fn language(self) -> Language {
        match self {
            Self::Javascript => tree_sitter_javascript::LANGUAGE.into(),
            Self::Typescript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::AngularExpression => tree_sitter_angular::language(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Self::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            Self::Java => tree_sitter_java::LANGUAGE.into(),
            Self::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
            Self::Swift => tree_sitter_swift::LANGUAGE.into(),
            Self::Dart => tree_sitter_dart::LANGUAGE.into(),
            Self::Elixir => tree_sitter_elixir::LANGUAGE.into(),
            Self::Lua => tree_sitter_lua::LANGUAGE.into(),
            Self::Zig => tree_sitter_zig::LANGUAGE.into(),
            Self::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Self::Typst => arborium_typst::language().into(),
            Self::Html => tree_sitter_html::LANGUAGE.into(),
            Self::Vue => tree_sitter_vue_next::LANGUAGE.into(),
            Self::Svelte => tree_sitter_svelte_next::LANGUAGE.into(),
            Self::Astro => tree_sitter_astro_next::LANGUAGE.into(),
        }
    }

    fn is_web_template(self) -> bool {
        matches!(self, Self::Html | Self::Vue | Self::Svelte | Self::Astro)
    }
}

pub(super) fn scan(path: &Path, content: &str, functions: &[String]) -> io::Result<References> {
    let mut references = References::default();
    if let Some(dialect) = Dialect::for_path(path) {
        parse_region(content, dialect, None, functions, &mut references)?;
    }
    Ok(references)
}

/// Collects the references in a region of `source`, or in all of it.
///
/// A grammar does not know all the syntax of its language, and a file may be broken.
/// The parser recovers behind what it cannot read, so the scan goes on there.
fn parse_region(
    source: &str,
    dialect: Dialect,
    range: Option<Range>,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let mut parser = Parser::new();
    parser
        .set_language(&dialect.language())
        .map_err(io::Error::other)?;
    if let Some(range) = range {
        parser
            .set_included_ranges(&[range])
            .map_err(io::Error::other)?;
    }
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| io::Error::other("source parsing was cancelled"))?;
    references.add_syntax_error(first_syntax_error(tree.root_node()));
    // Included ranges keep every candidate's offsets in the original file,
    // including calls inside script blocks and template attributes.
    visit(tree.root_node(), source, dialect, functions, references)
}

/// Returns where the first syntax error in `node` is, which tells whether a file was read
/// completely.
///
/// An error counts wherever it is, also in what the walk skips, such as a type.
/// A parser that has lost its way puts code there: it reads both sides of a merge conflict
/// as the type arguments of an assertion.
fn first_syntax_error(node: Node<'_>) -> Option<usize> {
    if !node.has_error() {
        return None;
    }
    if node.is_error() || node.is_missing() {
        return Some(node.start_byte());
    }
    let mut cursor = node.walk();
    node.children(&mut cursor).find_map(first_syntax_error)
}

/// Returns whether the walk reads no syntax error in `node`, which tells whether a call is
/// what it seems to be.
///
/// An error in what the walk skips, such as a type, changes neither the key nor the arguments
/// of the call around it.
fn is_intact(node: Node<'_>, source: &str, dialect: Dialect) -> bool {
    if !node.has_error() || is_non_runtime(node, source, dialect) {
        return true;
    }
    let mut cursor = node.walk();
    !node.is_error()
        && !node.is_missing()
        && node
            .children(&mut cursor)
            .all(|child| is_intact(child, source, dialect))
}

fn text<'a>(node: Node<'_>, source: &'a str) -> io::Result<&'a str> {
    node.utf8_text(source.as_bytes()).map_err(io::Error::other)
}

fn is_non_runtime(node: Node<'_>, source: &str, dialect: Dialect) -> bool {
    // The path of a JavaScript module follows `from`, or `import` alone.
    if matches!(node.kind(), "string" | "string_literal")
        && std::iter::successors(node.prev_sibling(), Node::prev_sibling)
            .find(|previous| !previous.kind().contains("comment"))
            .is_some_and(|previous| matches!(previous.kind(), "from" | "import"))
    {
        return true;
    }
    // Typst module paths and math-mode text are not code literals.
    if dialect == Dialect::Typst
        && node.kind() == "string"
        && node
            .parent()
            .is_some_and(|parent| matches!(parent.kind(), "import" | "include" | "formula"))
    {
        return true;
    }
    if dialect == Dialect::Rust
        && matches!(node.kind(), "attribute_item" | "inner_attribute_item")
        && node
            .named_child(0)
            .and_then(|attribute| attribute.named_child(0))
            .is_some_and(|name| text(name, source).is_ok_and(|name| name == "doc"))
    {
        return true;
    }
    if dialect == Dialect::Elixir
        && node.kind() == "unary_operator"
        && node
            .child_by_field_name("operator")
            .is_some_and(|operator| operator.kind() == "@")
        && node
            .child_by_field_name("operand")
            .and_then(|operand| operand.child_by_field_name("target"))
            .is_some_and(|target| {
                text(target, source).is_ok_and(|name| {
                    matches!(
                        name,
                        "doc" | "moduledoc" | "typedoc" | "spec" | "type" | "typep" | "callback"
                    )
                })
            })
    {
        return true;
    }

    let kind = node.kind();
    if kind.contains("comment") || matches!(kind, "regex" | "regex_pattern") {
        return true;
    }
    if matches!(
        dialect,
        Dialect::Typescript | Dialect::Tsx | Dialect::AngularExpression
    ) {
        return kind.ends_with("_type")
            || matches!(
                kind,
                "type_annotation"
                    | "type_alias_declaration"
                    | "interface_declaration"
                    | "type_arguments"
                    | "type_parameters"
                    | "type_query"
                    | "ambient_declaration"
                    | "import_statement"
            );
    }
    dialect == Dialect::Python
        && kind == "expression_statement"
        && node.named_child(0).is_some_and(|child| {
            let child = unwrap_expression(child);
            matches!(child.kind(), "string" | "concatenated_string")
                && first_interpolation(child).is_none()
        })
}

fn visit(
    node: Node<'_>,
    source: &str,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    if is_non_runtime(node, source, dialect) {
        return Ok(());
    }
    if dialect.is_web_template() {
        return visit_template(node, source, dialect, functions, references);
    }
    if dialect == Dialect::Cpp && matches!(node.kind(), "preproc_def" | "preproc_function_def") {
        return visit_macro(node, source, functions, references);
    }

    // With a syntax error in it, a call may have another key or other arguments than it seems to.
    let is_intact = is_intact(node, source, dialect);
    if dialect == Dialect::AngularExpression && is_intact {
        angular::classify_pipes(node, source, functions, references)?;
    }
    if is_intact && let Some(argument) = translation_argument(node, source, dialect, functions)? {
        if constructs_string(argument, source, dialect)? {
            references.dynamic.push(DynamicReference {
                prefix: literal_prefix(argument, source, dialect)?.filter(|prefix| {
                    prefix.contains('.') && prefix.chars().all(super::is_key_char)
                }),
                span: argument.byte_range(),
            });
        } else if let Some(key) = literal(argument, source, dialect)? {
            references.calls.push(CallReference {
                key,
                span: argument.byte_range(),
                arguments: calls::arguments(node, argument, source, dialect)?,
            });
        }
    }
    // Literal evidence stands on its own, including inside opaque call arguments.
    if let Some(value) = literal(node, source, dialect)? {
        references.literals.insert(value);
        return Ok(());
    }
    // Rust code names a variant, and other languages call a function.
    // In C++, a function is often passed on, and macros make calls look like something else.
    let name = match dialect {
        Dialect::Rust if matches!(node.kind(), "identifier" | "struct_expression") => {
            rust_identifier(node, source)?
        }
        Dialect::Cpp if matches!(node.kind(), "identifier" | "type_identifier") => {
            Some(text(node, source)?.to_owned())
        }
        Dialect::Rust | Dialect::Cpp => None,
        _ => callee(node, source, dialect)?.map(|callee| last_member(&callee).to_owned()),
    };
    if let Some(name) = name {
        let names = dialect.targets().iter().map(|&target| GeneratedName {
            target,
            name: name.clone(),
        });
        references.names.extend(names);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        visit(child, source, dialect, functions, references)?;
    }
    Ok(())
}

/// Reads the text of a `#define`, which the C++ grammar leaves alone and ends at a comment.
fn visit_macro(
    definition: Node<'_>,
    source: &str,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let Some(value) = definition.child_by_field_name("value") else {
        return Ok(());
    };
    // A backslash continues the macro on the next line.
    let rest = source.get(value.start_byte()..).unwrap_or("");
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        end += line.len();
        if !line.trim_end().ends_with('\\') {
            break;
        }
    }
    // `#` and `##` are for the preprocessor and no part of the code.
    let text = rest.get(..end).unwrap_or(rest).replace('#', " ");
    // The text is only a piece of code, so it says nothing about the syntax of the file.
    let syntax_error = references.syntax_error;
    let text = AttributeSource::new(&text, value.start_byte(), "", "", false);
    merge_expression(&text, Dialect::Cpp, functions, references)?;
    references.syntax_error = syntax_error;
    Ok(())
}

fn rust_identifier(node: Node<'_>, source: &str) -> io::Result<Option<String>> {
    let node = unwrap_expression(node);
    match node.kind() {
        "identifier" | "type_identifier" => Ok(Some(text(node, source)?.to_owned())),
        "scoped_identifier" | "scoped_type_identifier" | "struct_expression" => {
            match node.child_by_field_name("name") {
                Some(name) => rust_identifier(name, source),
                None => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

/// Returns the function that a call names, such as `i18n.t`.
fn callee(node: Node<'_>, source: &str, dialect: Dialect) -> io::Result<Option<String>> {
    if !matches!(
        node.kind(),
        "call_expression"
            | "call"
            | "function_call"
            | "function_call_expression"
            | "member_call_expression"
            | "scoped_call_expression"
            | "nullsafe_member_call_expression"
            | "method_invocation"
            | "invocation_expression"
    ) {
        return Ok(None);
    }
    let callee = node
        .child_by_field_name("function")
        .or_else(|| node.child_by_field_name("method"))
        .or_else(|| node.child_by_field_name("name"))
        .or_else(|| node.named_child(0));
    let Some(callee) = callee.map(unwrap_expression) else {
        return Ok(None);
    };
    let mut callee = text(callee, source)?.to_owned();
    if dialect == Dialect::AngularExpression
        && let Some(object) = node
            .parent()
            .filter(|parent| {
                parent.kind() == "member_expression"
                    && parent.child_by_field_name("call") == Some(node)
            })
            .and_then(|parent| parent.child_by_field_name("object"))
    {
        callee = format!("{}.{callee}", text(object, source)?);
    }
    let callee: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
    Ok(Some(callee.replace("?.", ".")))
}

fn last_member(callee: &str) -> &str {
    callee.rsplit(['.', ':', '>']).next().unwrap_or(callee)
}

fn translation_argument<'a>(
    node: Node<'a>,
    source: &str,
    dialect: Dialect,
    functions: &[String],
) -> io::Result<Option<Node<'a>>> {
    let Some(callee) = callee(node, source, dialect)? else {
        return Ok(None);
    };
    if !functions.iter().any(|function| {
        function == &callee || (!function.contains('.') && last_member(&callee) == function)
    }) {
        return Ok(None);
    }
    if dialect == Dialect::Typst {
        return Ok(typst_argument(node));
    }
    let mut cursor = node.walk();
    let arguments = node.child_by_field_name("arguments").or_else(|| {
        node.named_children(&mut cursor).find(|child| {
            matches!(
                child.kind(),
                "arguments" | "argument_list" | "value_arguments" | "call_suffix"
            )
        })
    });
    if dialect == Dialect::Zig && arguments.is_none() {
        let mut cursor = node.walk();
        return Ok(node
            .named_children(&mut cursor)
            .skip(1)
            .find(|child| !child.kind().contains("comment"))
            .map(unwrap_expression));
    }
    Ok(arguments
        .and_then(|arguments| {
            if arguments.kind() == "template_string" {
                return Some(arguments);
            }
            let mut cursor = arguments.walk();
            arguments
                .named_children(&mut cursor)
                .find(|child| !child.kind().contains("comment"))
        })
        .map(unwrap_expression))
}

/// Returns a Typst call's first positional argument.
///
/// Typst parses both the callee and the argument list as `group` nodes in `(t)("key")`.
/// Named arguments may precede the first positional one, and a call with only trailing
/// content blocks, such as `t[text]`, has no key argument.
fn typst_argument(call: Node<'_>) -> Option<Node<'_>> {
    let callee = call.child_by_field_name("item");
    let mut cursor = call.walk();
    let arguments = call
        .named_children(&mut cursor)
        .find(|child| Some(*child) != callee && child.kind() == "group")?;
    let mut cursor = arguments.walk();
    arguments
        .named_children(&mut cursor)
        .find(|child| !matches!(child.kind(), "comment" | "tagged"))
        .map(unwrap_expression)
}

/// Returns the single expression inside a parenthesized group.
///
/// Typst also uses `group` for argument lists and arrays, which stay intact.
fn parenthesized(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    if node.children(&mut cursor).any(|child| child.kind() == ",") {
        return None;
    }
    let mut cursor = node.walk();
    let mut children = node
        .named_children(&mut cursor)
        .filter(|child| !child.kind().contains("comment"));
    let inner = children.next()?;
    children.next().is_none().then_some(inner)
}

fn unwrap_expression(mut node: Node<'_>) -> Node<'_> {
    loop {
        let inner = match node.kind() {
            "type_assertion" | "value_argument" | "argument" => {
                let mut cursor = node.walk();
                node.child_by_field_name("value").or_else(|| {
                    node.named_children(&mut cursor)
                        .filter(|child| !child.kind().contains("comment"))
                        .last()
                })
            }
            "keyword_argument"
            | "cast_expression"
            | "type_cast_expression"
            | "reference_expression" => node
                .child_by_field_name("value")
                .or_else(|| node.child_by_field_name("expression"))
                .or_else(|| node.named_child(0)),
            "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression"
            | "value_arguments" => node.named_child(0),
            "group" => parenthesized(node),
            "expression" if node.child_by_field_name("pipes").is_none() => node.named_child(0),
            _ => None,
        };
        let Some(inner) = inner else { return node };
        node = inner;
    }
}
