//! Embedded scripts and template expressions retain their original source locations.

use super::literals::{decode_escapes, first_interpolation, is_string};
use super::{Dialect, References, last_member, parse_region, text, unwrap_expression, visit};
use std::collections::BTreeSet;
use std::io;
use tree_sitter::{Node, Parser};

pub(super) fn visit_template(
    node: Node<'_>,
    source: &str,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    if matches!(node.kind(), "style_element" | "style") {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "start_tag" {
                visit(child, source, dialect, functions, references)?;
            } else if child.kind() == "raw_text" && dialect == Dialect::Vue {
                super::css::visit_bindings(child, source, functions, references)?;
            }
        }
        return Ok(());
    }
    if dialect == Dialect::Vue && node.kind() == "element" && has_attribute(node, source, "v-pre")?
    {
        return Ok(());
    }
    if dialect == Dialect::Astro && node.kind() == "html_interpolation" {
        let raw = text(node, source)?;
        let expression = raw.strip_prefix('{').unwrap_or(raw);
        let start = node.end_byte() - expression.len();
        return parse_expression(
            expression.strip_suffix('}').unwrap_or(expression),
            start,
            Dialect::Tsx,
            functions,
            references,
        );
    }
    if node.kind() == "attribute_backtick_string" {
        return parse_expression(
            text(node, source)?,
            node.start_byte(),
            Dialect::Typescript,
            functions,
            references,
        );
    }
    if node.kind() == "svelte_raw_text" {
        return parse_svelte_expression(node, source, functions, references);
    }
    if node.kind() == "attribute_js_expr" {
        return parse_expression(
            text(node, source)?,
            node.start_byte(),
            Dialect::Typescript,
            functions,
            references,
        );
    }
    let injected = injected_dialect(node, source, dialect, references)?;
    if let Some(injected) = injected {
        if node.kind() == "attribute_value" {
            return parse_attribute(node, source, injected, functions, references);
        }
        if node
            .parent()
            .is_some_and(|parent| parent.kind() == "interpolation")
        {
            return parse_expression(
                text(node, source)?,
                node.start_byte(),
                injected,
                functions,
                references,
            );
        }
        return parse_region(source, injected, Some(node.range()), functions, references);
    }
    if node.kind() == "attribute_value"
        && node.named_child_count() == 0
        && is_component_attribute(node, source, dialect)?
    {
        let value = html_escape::decode_html_entities(text(node, source)?);
        references.literals.insert(value.into_owned());
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        visit(child, source, dialect, functions, references)?;
    }
    Ok(())
}

fn injected_dialect(
    node: Node<'_>,
    source: &str,
    dialect: Dialect,
    references: &mut References,
) -> io::Result<Option<Dialect>> {
    Ok(match node.kind() {
        "frontmatter_js_block" => Some(Dialect::Typescript),
        "raw_text"
            if node
                .parent()
                .is_some_and(|parent| parent.kind() == "script_element") =>
        {
            script_dialect(node.parent(), source, dialect, references)?
        }
        "raw_text"
            if node
                .parent()
                .is_some_and(|parent| parent.kind() == "interpolation") =>
        {
            Some(Dialect::Typescript)
        }
        "attribute_value"
            if matches!(dialect, Dialect::Vue | Dialect::Html)
                && (is_expression_attribute(node, source)?
                    || (dialect == Dialect::Html && text(node, source)?.contains("{{"))) =>
        {
            Some(if dialect == Dialect::Html {
                Dialect::AngularExpression
            } else {
                Dialect::Typescript
            })
        }
        _ => None,
    })
}

fn has_attribute(node: Node<'_>, source: &str, name: &str) -> io::Result<bool> {
    Ok(attributes(node, source)?
        .iter()
        .any(|(key, _)| *key == name))
}

/// Reads an inline template, as in `template: "<p>{{ t('title') }}</p>"`.
///
/// That of Angular's `@Component` is read like a template file.
/// Any other string with this name can be something else than a template of the application,
/// and a `${…}` can insert a part of a key, so only the string literals of these count.
pub(super) fn visit_inline_template(
    node: Node<'_>,
    source: &str,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let is_script = matches!(
        dialect,
        Dialect::Javascript | Dialect::Typescript | Dialect::Tsx
    );
    if !is_script || node.kind() != "pair" {
        return Ok(());
    }
    let (Some(key), Some(value)) = (
        node.child_by_field_name("key"),
        node.child_by_field_name("value").map(unwrap_expression),
    ) else {
        return Ok(());
    };
    if text(key, source)?.trim_matches(['"', '\'']) != "template" || !is_string(value) {
        return Ok(());
    }

    let mut template = EmbeddedSource::default();
    let mut cursor = value.walk();
    for part in value.named_children(&mut cursor) {
        let raw = text(part, source)?;
        if part.kind() == "escape_sequence" {
            template.push(&decode_escapes(raw), part.start_byte());
        } else {
            // A `${…}` stays as it is written, so the text around it forms no key together.
            template.text.push_str(raw);
            template.offsets.extend(part.byte_range());
        }
    }
    template.offsets.push(value.end_byte());

    if first_interpolation(value).is_none() && is_component_metadata(node.parent(), source)? {
        return merge_expression(&template, Dialect::Html, functions, references);
    }
    references.literals.extend(literals_in(&template.text)?);
    Ok(())
}

/// Returns the string literals in a string that may be a template of any kind, or none.
///
/// What else the parsers find or cannot read there says nothing about the application, so
/// only the literals leave this function.
fn literals_in(template: &str) -> io::Result<BTreeSet<String>> {
    let mut found = References::default();
    // Each syntax has code where the other has text, such as the condition of Angular's `@if`.
    for dialect in [Dialect::Html, Dialect::Vue] {
        parse_region(template, dialect, None, &[], &mut found)?;
    }
    Ok(found.literals)
}

/// Returns whether an object is the argument of Angular's `@Component`.
fn is_component_metadata(object: Option<Node<'_>>, source: &str) -> io::Result<bool> {
    let call = object
        .and_then(|object| object.parent())
        .and_then(|arguments| arguments.parent())
        .filter(|call| {
            call.parent()
                .is_some_and(|parent| parent.kind() == "decorator")
        });
    let function = call.and_then(|call| call.child_by_field_name("function"));
    function.map_or(Ok(false), |function| {
        Ok(last_member(text(function, source)?) == "Component")
    })
}

/// Maps offsets in code that is embedded in a file back to that file.
///
/// Decoding and parser delimiters change lengths, so a constant offset cannot preserve
/// diagnostic spans.
#[derive(Default)]
struct EmbeddedSource {
    text: String,
    offsets: Vec<usize>,
}

impl EmbeddedSource {
    fn new(raw: &str, base: usize, prefix: &str, suffix: &str, decode_entities: bool) -> Self {
        let mut result = Self::default();
        result.push(prefix, base);
        let mut remaining = raw;
        while !remaining.is_empty() {
            let offset = base + raw.len() - remaining.len();
            if decode_entities
                && remaining.starts_with('&')
                && let Some(end) = remaining
                    .char_indices()
                    .skip(1)
                    .find(|(_, c)| !c.is_ascii_alphanumeric() && *c != '#')
                    .filter(|(_, c)| *c == ';')
                    .map(|(index, _)| index)
                && let Some(entity) = remaining.get(..=end)
            {
                let decoded = html_escape::decode_html_entities(entity);
                if decoded != entity {
                    result.push(&decoded, offset);
                    remaining = remaining.strip_prefix(entity).unwrap_or("");
                    continue;
                }
            }
            let Some(c) = remaining.chars().next() else {
                break;
            };
            result.push(&c.to_string(), offset);
            remaining = remaining.strip_prefix(c).unwrap_or("");
        }
        result.push(suffix, base + raw.len());
        result.offsets.push(base + raw.len());
        result
    }

    fn push(&mut self, text: &str, offset: usize) {
        self.text.push_str(text);
        self.offsets.extend(std::iter::repeat_n(offset, text.len()));
    }

    fn original_span(&self, span: std::ops::Range<usize>) -> io::Result<std::ops::Range<usize>> {
        let start = self
            .offsets
            .get(span.start)
            .copied()
            .ok_or_else(|| io::Error::other("invalid decoded attribute start"))?;
        let end = self
            .offsets
            .get(span.end)
            .copied()
            .ok_or_else(|| io::Error::other("invalid decoded attribute end"))?;
        Ok(start..end)
    }
}

fn parse_attribute(
    node: Node<'_>,
    source: &str,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let name = ancestor_attribute_name(node, source)?.unwrap_or("title");
    let angular_binding =
        dialect == Dialect::AngularExpression && is_expression_attribute(node, source)?;
    let prefix = if angular_binding {
        format!("<p {name}=\"")
    } else {
        "(".to_owned()
    };
    // Vue passes the slot's props to parameters, which can have defaults.
    let is_slot = dialect == Dialect::Typescript
        && (name.starts_with('#') || name == "v-slot" || name.starts_with("v-slot:"));
    let suffix = if angular_binding {
        "\"></p>"
    } else if is_slot {
        ") => 0"
    } else {
        ")"
    };
    let (prefix, suffix) = if (dialect == Dialect::AngularExpression && !angular_binding)
        || name.starts_with('@')
        || name.starts_with("v-on:")
    {
        ("", "")
    } else {
        (prefix.as_str(), suffix)
    };
    let mut attribute =
        EmbeddedSource::new(text(node, source)?, node.start_byte(), prefix, suffix, true);
    if dialect == Dialect::Typescript
        && ancestor_attribute_name(node, source)?.is_some_and(|name| name == "v-for")
    {
        // Vue's iterable is a runtime expression; the aliases before in/of are bindings.
        let boundary = attribute
            .text
            .match_indices("in")
            .chain(attribute.text.match_indices("of"))
            .filter(|(at, word)| {
                attribute
                    .text
                    .get(..*at)
                    .and_then(|s| s.chars().next_back())
                    .is_some_and(char::is_whitespace)
                    && attribute
                        .text
                        .get(at + word.len()..)
                        .and_then(|s| s.chars().next())
                        .is_some_and(char::is_whitespace)
            })
            .map(|(at, word)| at + word.len())
            .min();
        if let Some(boundary) = boundary {
            attribute.text = attribute
                .text
                .get(boundary..)
                .ok_or_else(|| io::Error::other("invalid v-for expression"))?
                .to_owned();
            attribute.offsets.drain(..boundary);
            attribute.text.insert(0, '(');
            attribute.offsets.insert(0, node.start_byte() + boundary);
        }
    }
    merge_expression(&attribute, dialect, functions, references)
}

pub(super) fn parse_expression(
    raw: &str,
    base: usize,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    if raw.trim().is_empty()
        || ((raw.trim_start().starts_with("/*") || raw.trim_start().starts_with("//"))
            && only_comments(raw, dialect)?)
    {
        return Ok(());
    }
    let spread = raw.trim_start().starts_with("...");
    let (prefix, suffix) = if spread { ("({", "})") } else { ("(", ")") };
    merge_expression(
        &EmbeddedSource::new(raw, base, prefix, suffix, false),
        dialect,
        functions,
        references,
    )
}

fn only_comments(raw: &str, dialect: Dialect) -> io::Result<bool> {
    let mut parser = Parser::new();
    parser
        .set_language(&dialect.language())
        .map_err(io::Error::other)?;
    let tree = parser
        .parse(raw, None)
        .ok_or_else(|| io::Error::other("expression parsing was cancelled"))?;
    let mut cursor = tree.root_node().walk();
    Ok(tree
        .root_node()
        .named_children(&mut cursor)
        .all(|child| child.kind().contains("comment")))
}

fn merge_expression(
    attribute: &EmbeddedSource,
    dialect: Dialect,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let mut parsed = References::default();
    parse_region(&attribute.text, dialect, None, functions, &mut parsed)?;
    if let Some(offset) = parsed.syntax_error {
        references.add_syntax_error(Some(attribute.original_span(offset..offset)?.start));
    }
    references.literals.extend(parsed.literals);
    references.names.extend(parsed.names);
    for mut dynamic in parsed.dynamic {
        dynamic.span = attribute.original_span(dynamic.span)?;
        references.dynamic.push(dynamic);
    }
    for mut call in parsed.calls {
        call.span = attribute.original_span(call.span)?;
        for argument in call.arguments.iter_mut().flatten() {
            argument.span = attribute.original_span(argument.span.clone())?;
        }
        references.calls.push(call);
    }
    Ok(())
}

fn parse_svelte_expression(
    node: Node<'_>,
    source: &str,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    let parent = node.parent();
    let raw = text(node, source)?;
    let base = node.start_byte();
    if parent.is_some_and(|parent| {
        parent.kind() == "each_start" && parent.child_by_field_name("parameter") == Some(node)
    }) && let Some(parts) = svelte_binding(raw, base)?
    {
        return merge_svelte_parts(parts, functions, references);
    }
    if parent.is_some_and(|parent| parent.kind() == "await_start")
        && svelte_candidate(raw, base, "(", ")")?.is_none()
    {
        // Validate both sides so keywords inside strings or nested expressions
        // cannot split a block.
        for (offset, _) in raw.char_indices() {
            let Some(rest) = raw.get(offset..) else {
                continue;
            };
            let Some(keyword) = ["then", "catch"].into_iter().find(|&word| {
                rest.starts_with(word)
                    && raw
                        .get(..offset)
                        .and_then(|s| s.chars().next_back())
                        .is_some_and(char::is_whitespace)
                    && rest
                        .get(word.len()..)
                        .and_then(|s| s.chars().next())
                        .is_some_and(char::is_whitespace)
            }) else {
                continue;
            };
            let (Some(value), Some(binding)) = (
                svelte_candidate(raw.get(..offset).unwrap_or(""), base, "(", ")")?,
                svelte_candidate(
                    rest.get(keyword.len()..).unwrap_or(""),
                    base + offset + keyword.len(),
                    "(",
                    ") => 0",
                )?,
            ) else {
                continue;
            };
            return merge_svelte_parts(vec![value, binding], functions, references);
        }
    }
    parse_expression(raw, base, Dialect::Typescript, functions, references)
}

fn svelte_binding(raw: &str, base: usize) -> io::Result<Option<Vec<EmbeddedSource>>> {
    if let Some(binding) = svelte_candidate(raw, base, "(", ") => 0")? {
        return Ok(Some(vec![binding]));
    }
    // The final parenthesized expression is the each key; defaults belong to the binding.
    for (offset, _) in raw.match_indices('(').rev() {
        let (Some(binding), Some(key)) = (
            svelte_candidate(raw.get(..offset).unwrap_or(""), base, "(", ") => 0")?,
            svelte_candidate(raw.get(offset..).unwrap_or(""), base + offset, "(", ")")?,
        ) else {
            continue;
        };
        return Ok(Some(vec![binding, key]));
    }
    Ok(None)
}

fn svelte_candidate(
    raw: &str,
    base: usize,
    prefix: &str,
    suffix: &str,
) -> io::Result<Option<EmbeddedSource>> {
    let candidate = EmbeddedSource::new(raw, base, prefix, suffix, false);
    let mut parser = Parser::new();
    parser
        .set_language(&Dialect::Typescript.language())
        .map_err(io::Error::other)?;
    let tree = parser
        .parse(&candidate.text, None)
        .ok_or_else(|| io::Error::other("Svelte expression parsing was cancelled"))?;
    Ok((!tree.root_node().has_error()).then_some(candidate))
}

fn merge_svelte_parts(
    parts: Vec<EmbeddedSource>,
    functions: &[String],
    references: &mut References,
) -> io::Result<()> {
    for part in parts {
        merge_expression(&part, Dialect::Typescript, functions, references)?;
    }
    Ok(())
}

fn ancestor_attribute_name<'a>(node: Node<'_>, source: &'a str) -> io::Result<Option<&'a str>> {
    let mut parent = node.parent();
    while let Some(node) = parent {
        if matches!(node.kind(), "attribute" | "directive_attribute") {
            return Ok(Some(
                text(node, source)?.split('=').next().unwrap_or("").trim(),
            ));
        }
        parent = node.parent();
    }
    Ok(None)
}

fn attributes<'a>(node: Node<'_>, source: &'a str) -> io::Result<Vec<(&'a str, &'a str)>> {
    let mut cursor = node.walk();
    let Some(tag) = node
        .named_children(&mut cursor)
        .find(|child| matches!(child.kind(), "start_tag" | "self_closing_tag"))
    else {
        return Ok(Vec::new());
    };
    let mut result = Vec::new();
    let mut cursor = tag.walk();
    for attribute in tag.named_children(&mut cursor) {
        if matches!(attribute.kind(), "attribute" | "directive_attribute") {
            let raw = text(attribute, source)?;
            let (name, value) = raw.split_once('=').unwrap_or((raw, ""));
            result.push((name.trim(), value.trim().trim_matches(['\'', '"'])));
        }
    }
    Ok(result)
}

fn script_dialect(
    node: Option<Node<'_>>,
    source: &str,
    outer: Dialect,
    references: &mut References,
) -> io::Result<Option<Dialect>> {
    let Some(node) = node else { return Ok(None) };
    let attributes = attributes(node, source)?;
    if attributes.iter().any(|(name, value)| {
        *name == "type"
            && !matches!(
                *value,
                "module"
                    | "text/javascript"
                    | "application/javascript"
                    | "text/ecmascript"
                    | "application/ecmascript"
                    | ""
            )
    }) {
        return Ok(None);
    }
    match attributes
        .iter()
        .find_map(|(name, value)| (*name == "lang").then_some(*value))
    {
        Some("ts" | "typescript") => Ok(Some(Dialect::Typescript)),
        Some("tsx") => Ok(Some(Dialect::Tsx)),
        Some("js" | "javascript" | "jsx") => Ok(Some(Dialect::Javascript)),
        None => Ok(Some(if outer == Dialect::Astro {
            Dialect::Typescript
        } else {
            Dialect::Javascript
        })),
        // No parser knows the language, so the script is a part of the file that is not read.
        Some(_) => {
            references.add_syntax_error(Some(node.start_byte()));
            Ok(None)
        }
    }
}

/// Reads the expressions in the text of an Angular template and returns the source with blanks
/// in their place.
///
/// They have to be recognized before the HTML is parsed, since a `<` in an expression begins a
/// tag to an HTML parser.
/// Expressions in attributes are left to that parser.
pub(super) fn visit_angular_text(
    source: &str,
    functions: &[String],
    references: &mut References,
) -> io::Result<String> {
    let mut html = source.to_owned();
    let mut remaining = source;
    while let Some(index) = remaining.find(['<', '{', '@']) {
        let (_, template) = remaining.split_at(index);
        let offset = source.len() - template.len();
        let mut end = 1;
        if let Some(expression) = angular_expression(template) {
            let AngularExpression {
                start,
                text,
                prefix,
                suffix,
            } = expression;
            end = start + text.len();
            merge_expression(
                &EmbeddedSource::new(text, offset + start, prefix, suffix, true),
                Dialect::AngularExpression,
                functions,
                references,
            )?;
            html.replace_range(offset + start..offset + end, &" ".repeat(text.len()));
        } else if begins_tag(template) {
            end = tag_end(template).unwrap_or(end);
        } else if template.starts_with("{{") {
            references.add_syntax_error(Some(offset));
        }
        (_, remaining) = template.split_at(end);
    }
    Ok(html)
}

/// An expression in the text of an Angular template.
struct AngularExpression<'a> {
    start: usize,
    text: &'a str,
    /// What the grammar needs around the text to read it on its own.
    prefix: &'static str,
    suffix: &'static str,
}

/// Returns the expression of the interpolation, the `@let` or the control flow block that
/// `template` begins with.
/// It ends where it does for Angular.
fn angular_expression(template: &str) -> Option<AngularExpression<'_>> {
    let interpolation_or_let = |end| {
        Some(AngularExpression {
            start: 0,
            text: template.get(..end)?,
            prefix: "",
            suffix: "",
        })
    };
    if template.starts_with("{{") {
        return interpolation_or_let(expression_end(template, "}}")?);
    }
    if template.starts_with("@let ") {
        return interpolation_or_let(expression_end(template, ";")?);
    }

    let block = template.strip_prefix('@')?;
    let block = block.strip_prefix("else").map_or(block, str::trim_start);
    // The grammar reads every expression as the condition of an `@if`, but not as other values.
    let blocks = [
        ("if", "@if "),
        ("switch", "@if "),
        ("case", "@if "),
        ("for", "@for "),
    ];
    let (head, prefix) = blocks.iter().find_map(|(name, prefix)| {
        let head = block.strip_prefix(name)?.trim_start();
        head.starts_with('(').then_some((head, *prefix))
    })?;
    let (text, body) = head.split_at(expression_end(head, ")")?);
    body.trim_start()
        .starts_with('{')
        .then_some(AngularExpression {
            start: template.len() - head.len(),
            text,
            prefix,
            suffix: " {}",
        })
}

/// Returns the end of the first `close` in `text` that is in no string.
/// A closing parenthesis is the one that belongs to the first opening one.
/// An interpolation has no end if a tag begins before it, even in a string.
fn expression_end(text: &str, close: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut characters = text.char_indices();
    while let Some((index, character)) = characters.next() {
        let rest = text.get(index..)?;
        if close == "}}" && begins_tag(rest) {
            return None;
        }
        if let Some(open) = quote {
            if character == '\\' {
                characters.next();
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' | '`' => quote = Some(character),
            '(' => depth += 1,
            ')' if depth > 1 => depth -= 1,
            _ if rest.starts_with(close) => return Some(index + close.len()),
            _ => {}
        }
    }
    None
}

/// Whether `markup` begins with a tag or a comment, unlike the `<` of a comparison.
fn begins_tag(markup: &str) -> bool {
    markup.strip_prefix('<').is_some_and(|name| {
        name.starts_with(|first: char| first.is_ascii_alphabetic() || matches!(first, '/' | '!'))
    })
}

/// Returns the end of the tag or comment that `markup` begins with.
/// The text of a script or a style belongs to its tag.
fn tag_end(markup: &str) -> Option<usize> {
    if markup.starts_with("<!--") {
        return markup.find("-->");
    }
    // Unlike in an expression, a backslash in an attribute is a character like any other.
    let mut quote = None;
    let end = markup.find(|character| {
        match quote {
            Some(open) if open == character => quote = None,
            None if matches!(character, '\'' | '"') => quote = Some(character),
            _ => {}
        }
        quote.is_none() && character == '>'
    })? + 1;
    let (tag, content) = markup.split_at(end);
    let name = tag.split(['<', '>']).nth(1)?.split_whitespace().next()?;
    let mut raw_text = ["script", "style"].iter();
    if !raw_text.any(|raw| name.eq_ignore_ascii_case(raw)) {
        return Some(end);
    }
    let mut tags = content.match_indices("</");
    let close = tags.find_map(|(index, open)| {
        let closing = content.get(index + open.len()..)?.get(..name.len())?;
        closing.eq_ignore_ascii_case(name).then_some(index)
    });
    Some(end + close?)
}

/// Returns whether an attribute belongs to a component, to which it is an argument.
///
/// The names of HTML elements have only lowercase letters and digits, and in an HTML file also
/// capital letters.
/// Any other name is taken for a component, even `linearGradient` of SVG, since a missed use is
/// worse than a missed unused key.
fn is_component_attribute(value: Node<'_>, source: &str, dialect: Dialect) -> io::Result<bool> {
    let tag = std::iter::successors(value.parent(), Node::parent)
        .find(|parent| matches!(parent.kind(), "start_tag" | "self_closing_tag"));
    let Some(tag) = tag else {
        return Ok(false);
    };
    // The grammar for Vue ends a name at a dot.
    let name = text(tag, source)?
        .trim_start_matches('<')
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
        .next()
        .unwrap_or_default();
    let is_html = |c: char| {
        c.is_ascii_lowercase()
            || c.is_ascii_digit()
            || (dialect == Dialect::Html && c.is_ascii_uppercase())
    };
    // `component` is Vue's element for a component that is chosen at runtime.
    Ok(name == "component" || !name.chars().all(is_html))
}

fn is_expression_attribute(node: Node<'_>, source: &str) -> io::Result<bool> {
    let mut parent = node.parent();
    while let Some(attribute) = parent {
        if attribute.kind() == "directive_attribute" {
            return Ok(true);
        }
        if attribute.kind() == "attribute" {
            let mut cursor = attribute.walk();
            let name = attribute
                .named_children(&mut cursor)
                .find(|child| child.kind() == "attribute_name");
            return name.map_or(Ok(false), |name| {
                let name = text(name, source)?;
                Ok(name.starts_with([':', '@', '[', '(', '*']) || name.starts_with("v-"))
            });
        }
        parent = attribute.parent();
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::super::scan;
    use std::path::Path;

    #[test_util::test]
    fn each_defaults_and_keys_preserve_dynamic_source_spans() {
        let source = "{#each rows as { label = t(`app.${kind}`) }, index (t(`key.${kind}`))}<p>{label}</p>{/each}";
        let references = scan(Path::new("component.svelte"), source, &["t".into()])?;

        // Both executable regions retain their own original-file locations.
        assert!(references.literals.is_empty());
        assert_eq!(
            references
                .dynamic
                .iter()
                .map(|usage| source.get(usage.span.clone()))
                .collect::<Vec<_>>(),
            [Some("`app.${kind}`"), Some("`key.${kind}`")]
        );
    }

    #[test_util::test]
    fn await_boundaries_follow_syntax_and_accept_multiline_whitespace() {
        for source in [
            "{#await load(' then ', t('app.live')) then value}<p>{value}</p>{/await}",
            "{#await load(' catch ', t('app.live')) catch error}<p>{error}</p>{/await}",
            "{#await load(' then ').then(() => t('app.live'))}<p>Loading</p>{/await}",
            indoc::indoc! {"
                {#await load(t('app.live'))
                then value}<p>{value}</p>{/await}
            "},
            "{#await promise then {label = t('app.live')}}<p>{label}</p>{/await}",
        ] {
            let references = scan(Path::new("component.svelte"), source, &["t".into()])?;
            assert!(references.literals.contains("app.live"), "{source}");
            assert!(references.dynamic.is_empty(), "{source}");
        }
    }
}
