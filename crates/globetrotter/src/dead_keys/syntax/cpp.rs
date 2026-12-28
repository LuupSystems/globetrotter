//! The text of a C++ macro is a sequence of tokens for the preprocessor and need not be code.
//!
//! The C++ grammar takes it for one token that ends at the first block comment.
//! So the string literals and the names in it are read here, and nothing in it is a call:
//! `prefix##translate("Open")` calls no `translate`, and no parser tells it from a call.

use super::literals::decode_escapes;
use super::{GeneratedName, References};
use crate::target::Target;

/// Collects the string literals and the names in a macro definition.
pub(super) fn visit_macro(definition: &str, references: &mut References) {
    let mut text = Text { rest: definition };
    loop {
        if let Some(mut literal) = text.next_string() {
            // The compiler joins adjacent string literals.
            while let Some(next) = text.next_string() {
                literal.push_str(&next);
            }
            references.literals.insert(literal);
            continue;
        }
        let Some(first) = text.rest.chars().next() else {
            return;
        };
        if first.is_alphanumeric() || first == '_' {
            // The digits of a number can be separated by `'`, which begins no character
            // literal there.
            let is_number = first.is_ascii_digit();
            let end = text
                .rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || (is_number && c == '\'')));
            let (word, rest) = text.rest.split_at(end.unwrap_or(text.rest.len()));
            text.rest = rest;
            if !is_number {
                references.names.insert(GeneratedName {
                    target: Target::Cpp,
                    name: word.to_owned(),
                });
            }
        } else {
            text.rest = text.rest.strip_prefix(first).unwrap_or("");
            if first == '\'' {
                text.quoted(first);
            }
        }
    }
}

struct Text<'source> {
    rest: &'source str,
}

impl<'source> Text<'source> {
    /// Takes the value of a string literal, behind what separates tokens: whitespace, the
    /// backslash that continues a line, and comments.
    /// If another token comes first, only what separates it is taken.
    fn next_string(&mut self) -> Option<String> {
        loop {
            let rest = self
                .rest
                .trim_start_matches(|c: char| c.is_whitespace() || c == '\\');
            let comment_end = if rest.starts_with("//") {
                "\n"
            } else if rest.starts_with("/*") {
                "*/"
            } else {
                self.rest = rest;
                break;
            };
            self.rest = rest.split_once(comment_end).map_or("", |(_, rest)| rest);
        }
        let raw = [r#"u8R""#, r#"uR""#, r#"UR""#, r#"LR""#, r#"R""#]
            .into_iter()
            .find_map(|prefix| self.rest.strip_prefix(prefix))
            .and_then(|raw| raw.split_once('('))
            .and_then(|(delimiter, raw)| raw.split_once(&format!(r#"){delimiter}""#)));
        if let Some((content, rest)) = raw {
            self.rest = rest;
            return Some(content.to_owned());
        }
        self.rest = self.rest.strip_prefix('"')?;
        Some(decode_escapes(self.quoted('"')))
    }

    /// Takes the rest of a string or character literal, which begins behind its opening quote.
    fn quoted(&mut self, quote: char) -> &'source str {
        let mut escaped = false;
        let end = self.rest.find(|c: char| {
            let closes = c == quote && !escaped;
            escaped = c == '\\' && !escaped;
            closes
        });
        let (body, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        self.rest = rest.strip_prefix(quote).unwrap_or(rest);
        body
    }
}
