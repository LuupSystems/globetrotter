//! In-place TOML formatting that preserves comment ownership.

use crate::options::{FormatOptions, SortOrder};
use color_eyre::eyre::{self, ContextCompat, WrapErr};
use globetrotter::config::{Settings, SettingsLayer};
use globetrotter::error::Tally;
use globetrotter::progress::{display_path, print_line};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use toml_edit::{DocumentMut, Item, KeyMut, RawString, Table, Value};
use toml_parser::{Source, lexer::TokenKind};

/// The settings that decide how `format` treats a file.
#[derive(Clone, Copy)]
struct FileSettings {
    dry_run: bool,
    print_absolute_path: bool,
}

impl crate::Globetrotter {
    /// Formats translation files in place by sorting their keys.
    ///
    /// Translation files are discovered from the loaded configurations and from
    /// any paths passed via `--translation`.
    /// Ordinary comments move with their keys; `#!` comments are collected at
    /// the top of the file in source order, followed by one blank line.
    /// Values are preserved and spacing between keys and sections is normalized.
    ///
    /// A file that only dry runs select is named instead of changed.
    ///
    /// # Errors
    ///
    /// Returns an error if an input pattern cannot be resolved, or matches nothing
    /// with `--strict`; if a translation file cannot be read, parsed as TOML, or
    /// written back; or — in `--check` mode — if any file is not already formatted.
    pub async fn format(self, options: &FormatOptions) -> eyre::Result<()> {
        let strict = self.options.strict.unwrap_or(false);
        let overrides = self.options.settings_layer();
        let resolve = |layer: &SettingsLayer| {
            let settings = Settings::resolve(layer, &overrides);
            FileSettings {
                dry_run: settings.dry_run,
                print_absolute_path: settings.print_absolute_paths,
            }
        };

        // Pair every selected file with the settings of its source.
        let mut selected = Vec::new();
        let mut tally = Tally::default();
        for config_file in &self.configs {
            let mut diagnostics = Vec::new();
            let files = globetrotter::executor::resolve_input_files(
                std::slice::from_ref(config_file),
                strict,
                &mut diagnostics,
            );
            // Emit the diagnostics collected before the first resolution error.
            for diagnostic in &diagnostics {
                tally.record(diagnostic.severity);
                self.diagnostic_printer.emit(diagnostic).await?;
            }
            let settings = resolve(&config_file.config.settings);
            selected.extend(files?.into_iter().map(|path| (path, settings)));
        }
        tally.fail_on_errors()?;
        let settings = resolve(&SettingsLayer::default());
        selected.extend(
            options
                .translations
                .iter()
                .map(|path| (path.clone(), settings)),
        );

        // Canonicalize all sources so aliases and overlapping globs cannot
        // format the same file twice.
        // A file stays unchanged only if every source that selects it is a dry run,
        // and is named by its absolute path if any of them asks for that.
        let mut paths = BTreeMap::new();
        for (path, settings) in selected {
            let path = tokio::fs::canonicalize(&path)
                .await
                .wrap_err_with(|| eyre::eyre!("failed to open: {path:?}"))?;
            paths
                .entry(path)
                .and_modify(|merged: &mut FileSettings| {
                    merged.dry_run &= settings.dry_run;
                    merged.print_absolute_path |= settings.print_absolute_path;
                })
                .or_insert(settings);
        }

        if paths.is_empty() {
            eyre::bail!(
                "no translation files found to format; pass --translation <FILE> or --config <FILE>"
            );
        }

        // Format or verify every unique translation file.
        let mut unformatted = 0;
        let mut writes = Vec::new();
        for (path, settings) in &paths {
            let original = tokio::fs::read_to_string(path)
                .await
                .wrap_err_with(|| eyre::eyre!("failed to read: {path:?}"))?;
            let formatted = format_str(&original, options.order)
                .wrap_err_with(|| eyre::eyre!("failed to format: {path:?}"))?;

            if formatted == original {
                continue;
            }

            unformatted += 1;
            let display_path = display_path(
                self.global_base_dir_for_display.as_deref(),
                path,
                settings.print_absolute_path,
            );
            if options.check {
                tracing::warn!(path = %display_path.display(), "not formatted");
            } else if settings.dry_run {
                print_line(format_args!("would format {}", display_path.display()))?;
            } else {
                writes.push((path, display_path, formatted));
            }
        }

        // Check mode reports every unformatted file before failing.
        if options.check && unformatted > 0 {
            eyre::bail!("{unformatted} translation file(s) are not formatted");
        }

        // Write only now, so that an invalid file leaves all others unchanged.
        for (path, display_path, formatted) in writes {
            globetrotter::fs::replace_file(path, formatted).wrap_err("failed to write")?;
            tracing::info!(path = %display_path.display(), "formatted");
        }

        Ok(())
    }
}

/// Sort the keys of a TOML document, preserving comments and formatting.
///
/// Header tables (translation-key sections) and the language keys inside them
/// are reordered; inline values such as `arguments = { .. }` are not reordered.
/// A `#!` comment belongs to the file and is emitted before all keys and headers.
/// An ordinary comment stays attached to the section or language key it sits above
/// and moves with it (stacked comments included).
/// One right below the last entry of a section, before a blank line, stays at the
/// end of that section.
/// Blank lines between language keys are removed and sections are separated by
/// exactly one blank line, but a single blank line between two comment paragraphs
/// is preserved, so the result is clean and idempotent.
/// The result has the line endings of the input.
fn format_str(input: &str, order: SortOrder) -> eyre::Result<String> {
    // Validate the original source before extracting comments so invalid input
    // still reports errors at its original locations.
    let mut doc: DocumentMut = input.parse()?;
    let (file_comments, body) = extract_file_comments(input)?;
    if !file_comments.is_empty() {
        doc = body.parse()?;
    }
    let source = if file_comments.is_empty() {
        input
    } else {
        &body
    };
    let mut state = SortState {
        input: source,
        order,
        comments: take_comments_between_tables(&mut doc, source),
        position: 0,
        first_header: doc.get_values().is_empty(),
    };
    let root = doc.as_table_mut();
    let comments = state.take_comments(root);
    sort_table(root, &mut state);
    append_comments(root, &comments.below_last_entry, source);
    let mut formatted = doc.to_string();
    if !file_comments.is_empty() {
        // Document trailing decor can contain blank lines even without keys.
        // The file header owns the spacing before the rest of the document.
        formatted = format!(
            indoc::indoc! {r"
                {file_comments}
                {}"},
            formatted.trim_start_matches([' ', '\t', '\r', '\n']),
            file_comments = file_comments,
        );
    }
    Ok(keep_line_endings(input, &formatted))
}

/// Replaces every line break of `formatted` with the first one of `input`.
///
/// Line breaks inside a multiline string belong to the translation and stay as they are.
fn keep_line_endings(input: &str, formatted: &str) -> String {
    let input = Source::new(input);
    let line_break = input
        .lex()
        .find(|token| token.kind() == TokenKind::Newline)
        .and_then(|token| input.get(token))
        .map_or("\n", |line_break| line_break.as_str());
    let formatted = Source::new(formatted);
    formatted
        .lex()
        .filter_map(|token| match token.kind() {
            TokenKind::Newline => Some(line_break),
            _ => formatted.get(token).map(|text| text.as_str()),
        })
        .collect()
}

/// Separates file comments from the source without inspecting string contents.
///
/// The lexer visits comments in source order, including those inside arrays and
/// after values or headers, which a traversal of sorted tables cannot guarantee.
/// Standalone lines retain their indentation; inline comments start at `#!`.
/// Comment text is copied verbatim.
fn extract_file_comments(input: &str) -> eyre::Result<(String, String)> {
    let mut comments = String::new();
    let mut body = String::new();
    let mut remaining = input;
    for token in Source::new(input).lex() {
        if token.kind() != TokenKind::Comment {
            continue;
        }
        let offset = token.span().start() - (input.len() - remaining.len());
        let (before, tail) = remaining
            .split_at_checked(offset)
            .wrap_err("TOML comment starts outside the remaining source")?;
        let (comment, after) = tail
            .split_at_checked(token.span().len())
            .wrap_err("TOML comment ends outside the remaining source")?;
        if !comment.starts_with("#!") {
            continue;
        }

        let before_content = before.trim_end_matches([' ', '\t']);
        let standalone = before_content.is_empty() || before_content.ends_with('\n');
        if standalone {
            let indentation = before
                .get(before_content.len()..)
                .wrap_err("TOML comment indentation is outside the source")?;
            comments.push_str(indentation);
        }
        comments.push_str(comment);
        comments.push('\n');
        body.push_str(before_content);

        remaining = if standalone {
            after
                .strip_prefix("\r\n")
                .or_else(|| after.strip_prefix('\n'))
                .unwrap_or(after)
        } else {
            after
        };
    }
    if !comments.is_empty() {
        body.push_str(remaining);
    }
    Ok((comments, body))
}

/// The comments around a table's own lines, which move with it.
#[derive(Default)]
struct TableComments {
    above_header: String,
    below_last_entry: String,
}

struct SortState<'a> {
    input: &'a str,
    order: SortOrder,
    /// Comments by the position of their table in the source.
    comments: HashMap<Option<isize>, TableComments>,
    // `toml_edit` renders table headers by position, so sorting keys also
    // requires assigning new positions.
    position: isize,
    /// Whether nothing is rendered above the next header.
    first_header: bool,
}

impl SortState<'_> {
    fn take_comments(&mut self, table: &Table) -> TableComments {
        self.comments.remove(&table.position()).unwrap_or_default()
    }
}

/// Assigns the comments before each header, and those at the end of the document, to
/// the tables around them.
///
/// TOML keeps all of them with what follows, so this has to happen in the order of
/// the source, before the tables are sorted.
fn take_comments_between_tables(
    document: &mut DocumentMut,
    input: &str,
) -> HashMap<Option<isize>, TableComments> {
    let root = document.as_table();
    let mut headers = Vec::new();
    collect_headers(root, input, &mut headers);
    headers.sort_by_key(|(position, _)| *position);

    let mut comments: HashMap<_, TableComments> = HashMap::new();
    // A document that starts with a header has nothing before its comments.
    let mut previous = (!root.get_values().is_empty()).then(|| root.position());
    for (position, text) in headers {
        // Without a blank line, the comments touch the next header as well.
        let (below, above) = split_at_blank_line(&text)
            .filter(|_| previous.is_some())
            .unwrap_or(("", &text));
        if let Some(previous) = previous {
            comments.entry(previous).or_default().below_last_entry = comment_lines(below);
        }
        comments.entry(position).or_default().above_header = comment_lines(above);
        previous = Some(position);
    }

    if let Some(previous) = previous {
        let text = raw_text(Some(document.trailing()), input).to_owned();
        let (below, rest) = split_at_blank_line(&text).unwrap_or((&text, ""));
        comments.entry(previous).or_default().below_last_entry = comment_lines(below);
        document.set_trailing(rest);
    }
    comments
}

/// Collects the position of every table with a header, and the text before it.
fn collect_headers(table: &Table, input: &str, headers: &mut Vec<(Option<isize>, String)>) {
    for (key, item) in table {
        // The text may sit in the key's leaf decor (rendered before the `[` of a
        // dotted header) and in the table's own decor.
        let mut lead = table
            .key(key)
            .map_or("", |key| raw_text(key.leaf_decor().prefix(), input));
        let children: Vec<&Table> = match item {
            Item::Table(child) => vec![child],
            Item::ArrayOfTables(children) => children.iter().collect(),
            Item::Value(_) | Item::None => vec![],
        };
        for child in children {
            if has_header(child) {
                let text = raw_text(child.decor().prefix(), input);
                headers.push((child.position(), format!("{lead}{text}")));
                lead = "";
            }
            collect_headers(child, input, headers);
        }
    }
}

/// Implicit (e.g. the `a` in `[a.b]`) and dotted tables do not render a header line.
fn has_header(table: &Table) -> bool {
    !table.is_implicit() && !table.is_dotted()
}

/// Splits text before its first blank line, if it has one.
fn split_at_blank_line(text: &str) -> Option<(&str, &str)> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() && line.ends_with('\n') {
            return text.split_at_checked(offset);
        }
        offset += line.len();
    }
    None
}

fn key_cmp(a: &str, b: &str, order: SortOrder) -> Ordering {
    // `arguments` and its alias `args` are metadata, not nested translation
    // keys, so they remain last in either sort direction.
    let pinned = |key: &str| key == "arguments" || key == "args";
    match (pinned(a), pinned(b)) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            let ordering = a.cmp(b);
            match order {
                SortOrder::Ascending => ordering,
                SortOrder::Descending => ordering.reverse(),
            }
        }
    }
}

fn sort_table(table: &mut Table, state: &mut SortState<'_>) {
    let order = state.order;
    table.sort_values_by(|a, _, b, _| key_cmp(a.get(), b.get(), order));
    for (mut key, item) in table.iter_mut() {
        match item {
            Item::Table(child) => sort_child(&mut key, child, state),
            Item::ArrayOfTables(children) => {
                for child in children.iter_mut() {
                    sort_child(&mut key, child, state);
                }
            }
            Item::Value(_) => {
                // A comment above a language key lives in the key's leaf decor;
                // keep it (sorted with the key) but drop blank lines between
                // language keys.
                let comments = comment_lines(raw_text(key.leaf_decor().prefix(), state.input));
                key.leaf_decor_mut().set_prefix(comments);
            }
            Item::None => {}
        }
    }
}

/// Moves a table to the next position with its comments, and sorts its entries.
fn sort_child(key: &mut KeyMut<'_>, table: &mut Table, state: &mut SortState<'_>) {
    let comments = if has_header(table) {
        let comments = state.take_comments(table);
        key.leaf_decor_mut().set_prefix("");
        table
            .decor_mut()
            .set_prefix(block_separator(&comments.above_header, state));
        comments
    } else {
        TableComments::default()
    };
    table.set_position(Some(state.position));
    state.position += 1;
    sort_table(table, state);
    append_comments(table, &comments.below_last_entry, state.input);
}

/// Puts comment lines below the last entry of a table, or below its header if it has
/// no entry of its own.
fn append_comments(table: &mut Table, comments: &str, input: &str) {
    if comments.is_empty() {
        return;
    }
    let decor = match last_value(table) {
        Some(value) => value.decor_mut(),
        None => table.decor_mut(),
    };
    // The encoder ends the line after the suffix.
    let suffix = format!(
        "{}\n{}",
        raw_text(decor.suffix(), input),
        comments.trim_end()
    );
    decor.set_suffix(suffix);
}

/// The value that renders last among a table's own lines.
fn last_value(table: &mut Table) -> Option<&mut Value> {
    table
        .iter_mut()
        .filter_map(|(_, item)| match item {
            Item::Value(value) => Some(value),
            Item::Table(child) if child.is_dotted() => last_value(child),
            _ => None,
        })
        .last()
}

/// Builds a header's decor prefix.
///
/// Comments are preceded by one blank line unless nothing is rendered above them.
fn block_separator(comments: &str, state: &mut SortState<'_>) -> String {
    let prefix = if state.first_header {
        comments.to_string()
    } else {
        format!("\n{comments}")
    };
    state.first_header = false;
    prefix
}

/// The source text of a decor's prefix or suffix.
fn raw_text<'a>(raw: Option<&'a RawString>, input: &'a str) -> &'a str {
    raw.and_then(|raw| {
        raw.as_str()
            .or_else(|| raw.span().and_then(|span| input.get(span)))
    })
    .unwrap_or("")
}

/// Collects comment lines from decor so they stay directly above the
/// key or header they annotate. Leading and trailing blank lines are dropped,
/// but a single blank line between two comment paragraphs is preserved (runs of
/// several blank lines collapse to one) — e.g. a file-level comment separated
/// from the first key's comment. The encoder emits a newline after every
/// key/header, so no leading newline is needed.
fn comment_lines(prefix: &str) -> String {
    let mut out = String::new();
    let mut pending_blank = false;
    for line in prefix.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            // Remember an interior blank only after a comment; leaving it
            // pending also drops trailing whitespace.
            pending_blank = !out.is_empty();
        } else {
            if pending_blank {
                out.push('\n');
                pending_blank = false;
            }
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{SortOrder, format_str};
    use indoc::indoc;
    use similar_asserts::assert_eq as sim_assert_eq;

    #[test_util::test]
    fn file_header_stays_above_sorted_tables() {
        let input = indoc! {r#"
            #! Advisor-facing document groups.
            #! Keep them filesystem-friendly.

            [property]
            en = "Property Documents"

            [applicant]
            en = "Applicant Documents"
        "#};
        let want = indoc! {r#"
            #! Advisor-facing document groups.
            #! Keep them filesystem-friendly.

            [applicant]
            en = "Applicant Documents"

            [property]
            en = "Property Documents"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
        sim_assert_eq!(have: format_str(&have, SortOrder::Ascending)?, want: want);

        // Adding an earlier key must not take ownership of the file header.
        let extended = format!(
            indoc::indoc! {r#"
            {have}
            [account]
            en = "Account"
            "#},
            have = have
        );
        for order in [SortOrder::Ascending, SortOrder::Descending] {
            let formatted = format_str(&extended, order)?;
            assert!(formatted.starts_with(indoc::indoc! {r"
                    #! Advisor-facing document groups.
                    #! Keep them filesystem-friendly.

                    ["}));
            sim_assert_eq!(have: format_str(&formatted, order)?, want: formatted);
        }
    }

    /// A comment right below the last entry of a table stays at the end of that table,
    /// also when it is the last one in the file.
    /// One after a blank line, or without any, belongs to the next header.
    #[test_util::test]
    fn comments_below_a_table_stay_with_it() {
        let input = indoc! {r#"
            zebra.en = "Zebra"
            # zebra.de = "Zebra"

            [zoo]
            fr = "Zoo"
            en = "Zoo" # Short.
            # de = "Tierpark"
            #   A second line.

            # About the pear.
            [pear]
            en = "Pear"
            # About the menu.
            [menu.file]
            args = { name = "string" }
            en = "File {{name}}"
            # de = "Datei {{name}}"

            [empty]
            # Nothing yet.

            [apple]
            en = "Apple"
            # de = "Apfel"

            # The end.
        "#};
        let want = indoc! {r#"
            zebra.en = "Zebra"
            # zebra.de = "Zebra"

            [apple]
            en = "Apple"
            # de = "Apfel"

            [empty]
            # Nothing yet.

            # About the menu.
            [menu.file]
            en = "File {{name}}"
            args = { name = "string" }
            # de = "Datei {{name}}"

            # About the pear.
            [pear]
            en = "Pear"

            [zoo]
            en = "Zoo" # Short.
            fr = "Zoo"
            # de = "Tierpark"
            #   A second line.

            # The end.
        "#};
        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
        sim_assert_eq!(have: format_str(&have, SortOrder::Ascending)?, want: want);
    }

    /// A blank line keeps the comments above the first header apart from the entries
    /// before it, so they still belong to that header when the order changes.
    /// The end of the file ends a table like a blank line does.
    #[test_util::test]
    fn comments_keep_their_table_when_the_order_changes() {
        let input = indoc! {r#"
            zebra.en = "Zebra"

            # About apples.

            # More about apples.
            [apple]
            en = "Apple"

            [pear]
            en = "Pear"
            # de = "Birne""#};
        let want = indoc! {r#"
            zebra.en = "Zebra"

            [pear]
            en = "Pear"
            # de = "Birne"

            # About apples.

            # More about apples.
            [apple]
            en = "Apple"
        "#};
        let ascending = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: ascending, want: format!("{input}\n"));
        sim_assert_eq!(have: format_str(&ascending, SortOrder::Descending)?, want: want);
        sim_assert_eq!(have: format_str(input, SortOrder::Descending)?, want: want);
    }

    #[test_util::test]
    fn collects_file_comments_in_source_order_from_every_position() {
        // Physical header order differs from tree order, and comments can live
        // in value decor, container trailing decor, or document trailing decor.
        let input = indoc! {r#"
            #! First.
            [z.last] #! Header suffix.
            en = "Z" #! Value suffix.
            #! Before a language.
            de = "Z (de)"
            arguments = [
                #! Inside an array.
                "name", #! After an array element.
                #! Array trailing comment.
            ]

            [a]
            en = "A"

            #! Before an array of tables.
            [[items]]
            en = "Item"

            #! Last.
        "#};
        let header = indoc! {"
            #! First.
            #! Header suffix.
            #! Value suffix.
            #! Before a language.
                #! Inside an array.
            #! After an array element.
                #! Array trailing comment.
            #! Before an array of tables.
            #! Last.

        "};

        for order in [SortOrder::Ascending, SortOrder::Descending] {
            let have = format_str(input, order)?;
            assert!(have.starts_with(header), "{have}");
            assert!(
                !have
                    .strip_prefix(header)
                    .ok_or_else(|| color_eyre::eyre::eyre!("missing file header"))?
                    .contains("#!")
            );
            sim_assert_eq!(have: format_str(&have, order)?, want: have);
        }
    }

    #[test_util::test]
    fn file_comments_leave_ordinary_comments_with_their_keys() {
        let input = indoc! {r#"
            # About b.
            #! File header.
            # More about b.
            [b]
            # About English.
            #! Another file paragraph.
            en = "B" # Inline note.
            de = "B (de)"

            # About a.
            [a]
            en = "A"

            # Ordinary footer.
        "#};
        let want = indoc! {r#"
            #! File header.
            #! Another file paragraph.

            # About a.
            [a]
            en = "A"

            # About b.
            # More about b.
            [b]
            de = "B (de)"
            # About English.
            en = "B" # Inline note.

            # Ordinary footer.
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
        sim_assert_eq!(have: format_str(&have, SortOrder::Ascending)?, want: want);
    }

    #[test_util::test]
    fn file_comment_text_and_paragraph_breaks_are_verbatim() {
        // Explicit escapes keep significant spaces, tabs, and CRLF visible.
        let input = indoc::indoc! {"[a]\r\nen = \"A\"\r\n  #!  Grüße!  \t\r\n#!\r\n\t#!\tSecond paragraph.  "};
        assert!(input.contains("\r\n"));
        let want = indoc::indoc! {"  #!  Grüße!  \t\r\n#!\r\n\t#!\tSecond paragraph.  \r\n\r\n[a]\r\nen = \"A\"\r\n"};
        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
        sim_assert_eq!(have: format_str(&have, SortOrder::Ascending)?, want: want);
    }

    /// A file that Git checked out with CRLF is as formatted as the same file with LF.
    #[test_util::test]
    fn line_endings_of_the_file_are_kept() {
        let input = indoc::indoc! {r#"
            [b]
            en = """
            one
            two
            """
            # Last entry.

            #! File comment.
            [a]
            en = "A"
        "#};
        let want = indoc::indoc! {r#"
            #! File comment.

            [a]
            en = "A"

            [b]
            en = """
            one
            two
            """
            # Last entry.
        "#};
        let crlf = |text: &str| text.replace('\n', "\r\n");
        sim_assert_eq!(have: format_str(input, SortOrder::Ascending)?, want: want);
        sim_assert_eq!(have: format_str(&crlf(input), SortOrder::Ascending)?, want: crlf(want));
        sim_assert_eq!(have: format_str(&crlf(want), SortOrder::Ascending)?, want: crlf(want));

        // In a file with both, the first line break decides about all but those of a translation.
        let mixed = |text: &str| crlf(text).replace("one\r\n", "one\n");
        let input = mixed(input).replace("\r\n[a]", "\n[a]");
        sim_assert_eq!(have: format_str(&input, SortOrder::Ascending)?, want: mixed(want));
    }

    #[test_util::test]
    fn file_comments_work_without_table_headers() {
        for (input, want) in [
            (
                "#! Header.",
                indoc::indoc! {r"
                #! Header.

                "},
            ),
            (
                concat!("\n", indoc::indoc! {"#!\n\n\n"}),
                indoc::indoc! {r"
                #!

                "},
            ),
            (
                indoc::indoc! {r"
                    #! Header.
                    # Ordinary footer.
                    "},
                indoc::indoc! {r"
                    #! Header.

                    # Ordinary footer.
                    "},
            ),
            (
                indoc::indoc! {r"
                z = 1
                #! Header.
                a = 2
                "},
                indoc::indoc! {r"
                #! Header.

                a = 2
                z = 1
                "},
            ),
        ] {
            let have = format_str(input, SortOrder::Ascending)?;
            sim_assert_eq!(have: have, want: want);
            sim_assert_eq!(have: format_str(&have, SortOrder::Ascending)?, want: want);
        }
    }

    #[test_util::test]
    fn file_comment_markers_in_strings_are_untouched() {
        let input = indoc! {r##"
            #! Actual file header.

            ["#! key"]
            basic = "Escaped quote: \" #! still a string"
            inline = { "#! key" = "#! value" }
            literal = '#! literal string'
            multiline_basic = """
            #! Translation text.
            Escaped delimiter: \"""
            #! Still translation text.
            """
            multiline_literal = '''
            #! Literal translation text.
            '''
            # #! Ordinary comment.
            ordinary = "Value" # #! Ordinary inline comment.
        "##};
        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: input);
    }

    #[test_util::test]
    fn file_comments_do_not_hide_invalid_toml() {
        for input in [
            indoc::indoc! {r#"
                #! Header.
                [a
                en = "A"
                "#},
            indoc::indoc! {"#! Invalid control character: \u{0001}\n[a]\nen = \"A\"\n"},
            indoc::indoc! {r#"
                [a]
                en = """
                #! Unterminated translation.
                "#},
        ] {
            assert!(format_str(input, SortOrder::Ascending).is_err());
        }
    }

    #[test_util::test]
    fn sorts_keys_and_preserves_comments() {
        let input = indoc! {r#"
            # leading comment
            [b.title]
            en = "B"
            de = "B (de)"

            # comment attached to a.title
            [a.title]
            fr = "A (fr)"
            en = "A"
            arguments = { name = "string" }
        "#};

        let want = indoc! {r#"
            # comment attached to a.title
            [a.title]
            en = "A"
            fr = "A (fr)"
            arguments = { name = "string" }

            # leading comment
            [b.title]
            de = "B (de)"
            en = "B"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn descending_reverses_key_order_but_keeps_arguments_last() {
        let input = indoc! {r#"
            [a]
            arguments = { name = "string" }
            en = "A"

            [b]
            en = "B"
        "#};

        let want = indoc! {r#"
            [b]
            en = "B"

            [a]
            en = "A"
            arguments = { name = "string" }
        "#};

        let have = format_str(input, SortOrder::Descending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn already_sorted_is_unchanged() {
        let input = indoc! {r#"
            [a]
            en = "A"

            [b]
            en = "B"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: input);
    }

    #[test_util::test]
    fn section_comments_move_with_their_section() {
        // A stack of comment lines sits on top of each section header; they must
        // travel with the section when the sections are reordered.
        let input = indoc! {r#"
            # top comment for b
            # second line for b
            [b.title]
            en = "B"

            # comment for a
            [a.title]
            en = "A"
        "#};

        let want = indoc! {r#"
            # comment for a
            [a.title]
            en = "A"

            # top comment for b
            # second line for b
            [b.title]
            en = "B"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn comment_above_a_language_key_moves_with_it() {
        let input = indoc! {r#"
            [greeting]
            # note about en
            en = "E"
            de = "D"
        "#};

        let want = indoc! {r#"
            [greeting]
            de = "D"
            # note about en
            en = "E"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn removes_blank_lines_between_language_keys() {
        let input = indoc! {r#"
            [greeting]
            de = "D"

            en = "E"


            fr = "F"
        "#};

        let want = indoc! {r#"
            [greeting]
            de = "D"
            en = "E"
            fr = "F"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn normalizes_blank_lines_between_sections_to_one() {
        let input = indoc! {r#"
            [a]
            en = "A"



            [b]
            en = "B"
        "#};

        let want = indoc! {r#"
            [a]
            en = "A"

            [b]
            en = "B"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn real_world_translation_file() {
        // Mixed, unsorted real-world input covers section and language
        // comments, blank language gaps, oversized section gaps, and argument
        // metadata that must remain last.
        let input = indoc! {r#"
            # Upload-related strings.
            [upload.title]
            en = "Upload"
            de = "Hochladen"


            [upload.message]
            # en is the source language
            en = "{count} files"

            de = "{count} Dateien"
            arguments = { count = "number" }

            [account]
            en = "Account"
            de = "Konto"
        "#};

        let want = indoc! {r#"
            [account]
            de = "Konto"
            en = "Account"

            [upload.message]
            de = "{count} Dateien"
            # en is the source language
            en = "{count} files"
            arguments = { count = "number" }

            # Upload-related strings.
            [upload.title]
            de = "Hochladen"
            en = "Upload"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);

        // A second pass must not introduce additional changes.
        let again = format_str(&have, SortOrder::Ascending)?;
        sim_assert_eq!(have: again, want: want);
    }

    #[test_util::test]
    fn preserves_blank_line_between_comment_paragraphs() {
        // Keep the file-level comment and its separating blank distinct from
        // the first key's comment while languages are reordered.
        let input = indoc! {r#"
            # This file contains greeting strings.

            # Shown to the user on login.
            [greeting]
            en = "Hello"
            de = "Hallo"

            [zzz_other]
            en = "x"
        "#};

        let want = indoc! {r#"
            # This file contains greeting strings.

            # Shown to the user on login.
            [greeting]
            de = "Hallo"
            en = "Hello"

            [zzz_other]
            en = "x"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);

        let again = format_str(&have, SortOrder::Ascending)?;
        sim_assert_eq!(have: again, want: want);
    }

    #[test_util::test]
    fn collapses_multiple_blank_lines_in_a_comment_block() {
        let input = indoc! {r#"
            # paragraph one



            # paragraph two
            [a]
            en = "A"
        "#};

        let want = indoc! {r#"
            # paragraph one

            # paragraph two
            [a]
            en = "A"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }

    #[test_util::test]
    fn multiline_strings_are_untouched() {
        // Sort keys around a multiline value without treating its blank-looking
        // lines as TOML decor.
        let input = indoc! {r#"
            [b]
            en = "B"

            [a]
            en = """
            line one

            line three
            """
            de = "A"
        "#};

        let want = indoc! {r#"
            [a]
            de = "A"
            en = """
            line one

            line three
            """

            [b]
            en = "B"
        "#};

        let have = format_str(input, SortOrder::Ascending)?;
        sim_assert_eq!(have: have, want: want);
    }
}
