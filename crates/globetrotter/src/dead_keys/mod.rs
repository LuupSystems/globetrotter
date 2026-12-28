//! Detects translation keys without references in their owning source roots.
//!
//! Each scan belongs to one config: source references are matched against that
//! catalog and its dynamic-call policy before diagnostics are combined.
//! Static calls are checked across all configs by [`call_checks`], because a call
//! may belong to any catalog that recognizes it.
//! The `tree-sitter` feature excludes comments and type-only references; without
//! it, a text scan provides conservative, less precise matches and checks no calls.

pub(crate) mod call_checks;
mod source;
#[cfg(feature = "tree-sitter")]
mod syntax;

use crate::config::usages::{DynamicUsages, UsageConfig};
use crate::target::Target;
use codespan_reporting::diagnostic::{Diagnostic, Label};
use globetrotter_model::{
    Arguments,
    diagnostics::{DiagnosticExt, FileId, Span},
    lint::{AllowEntry, LintCode, is_allowed},
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Oversized source files fail the scan instead of producing incomplete usage results.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// A name that code in one language uses for a key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GeneratedName {
    /// The language.
    pub target: Target,
    /// The variant or function in the generated bindings.
    pub name: String,
}

/// A translation key as defined in a translation file.
#[derive(Clone)]
pub struct DefinedKey {
    /// The fully-resolved dotted key.
    pub key: String,
    /// The names of the key in this config's bindings.
    ///
    /// These are distinct from literal key spellings even when the text is equal.
    pub generated_names: BTreeSet<GeneratedName>,
    /// The source file the key was defined in.
    pub file_id: FileId,
    /// The span of the key within its source file.
    pub span: Span,
    /// Lint codes suppressed for this key.
    pub allow: BTreeSet<AllowEntry>,
    /// The key's declared template arguments, which static calls must match.
    pub arguments: Arguments,
}

fn is_key_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_' | '-')
}

fn is_source_file(path: &Path) -> bool {
    source::Dialect::for_path(path).is_some()
}

/// Keeps one catalog's usage outcomes separate from diagnostic ownership.
#[derive(Default)]
pub(crate) struct UsageScan {
    pub unused: Vec<UnusedKey>,
    pub dynamic: Vec<DynamicSource>,
    /// Static and prefixed dynamic calls, checked across configs by [`call_checks`].
    pub calls: Vec<call_checks::CallSource>,
    /// The first syntax error of each file that has one.
    pub syntax_errors: BTreeSet<SyntaxError>,
}

/// A key without a use in the files that the scan reads.
pub(crate) struct UnusedKey {
    pub key: DefinedKey,
    /// The files with the key in their text, but that no parser reads as code.
    pub unread_files: BTreeSet<PathBuf>,
}

/// Where a parser could not read a source file, so that references may be missing.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SyntaxError {
    path: PathBuf,
    line: usize,
    column: usize,
}

impl SyntaxError {
    fn new(path: PathBuf, source: &str, offset: usize) -> Self {
        let before = source.get(..offset).unwrap_or(source);
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        Self {
            path,
            line: before.matches('\n').count() + 1,
            column: before.get(line_start..).unwrap_or("").chars().count() + 1,
        }
    }
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.path.display(), self.line, self.column)
    }
}

pub(crate) struct DynamicSource {
    pub path: PathBuf,
    pub content: String,
    pub references: Vec<source::DynamicReference>,
}

/// Finds keys unused under the default dynamic-call policy.
///
/// Prefer configured roots and policy through the executor for multi-config linting.
/// Ignore files and generated-output exclusions apply to every source root.
///
/// # Errors
///
/// Returns an error when a root or eligible source cannot be read.
pub fn find_unused_keys(
    keys: &[DefinedKey],
    usage_dirs: &[PathBuf],
    excluded: &BTreeSet<PathBuf>,
    strict: bool,
) -> std::io::Result<Vec<Diagnostic<FileId>>> {
    let usages = UsageConfig {
        roots: usage_dirs.to_vec(),
        ..UsageConfig::default()
    };
    let result = scan_config(keys, &usages, excluded)?;
    let unused = result.unused.iter().map(|unused| {
        let mut diagnostic = unused_diagnostic(&unused.key, strict);
        diagnostic
            .notes
            .extend(unread_files_note(&unused.unread_files));
        diagnostic
    });
    let mut diagnostics: Vec<_> = unused.collect();
    if !diagnostics.is_empty() {
        diagnostics.extend(syntax_error_note(&result.syntax_errors));
    }
    Ok(diagnostics)
}

pub(crate) fn unused_diagnostic(key: &DefinedKey, strict: bool) -> Diagnostic<FileId> {
    Diagnostic::warning_or_error(strict)
        .with_code(LintCode::UnusedKey)
        .with_message(format!(
            "translation key `{}` is potentially unused",
            key.key
        ))
        .with_labels(vec![
            Label::primary(key.file_id, key.span.clone())
                .with_message("defined here but not referenced in this config's source roots"),
        ])
}

/// Names the files that may use a key although it is reported as unused.
pub(crate) fn unread_files_note(files: &BTreeSet<PathBuf>) -> Option<String> {
    let files = first_lines(files.iter().map(|path| path.display())).join("\n");
    (!files.is_empty())
        .then(|| format!("the key is in the text of files that are not read as code:\n{files}"))
}

/// Lists the first few of `items`, and how many there are besides.
fn first_lines<T: std::fmt::Display>(items: impl IntoIterator<Item = T>) -> Vec<String> {
    const SHOWN: usize = 3;
    let mut lines: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
    if lines.len() > SHOWN {
        let more = lines.len() - SHOWN;
        lines.truncate(SHOWN);
        lines.push(format!("and {more} more"));
    }
    lines
}

fn source_files(
    usages: &UsageConfig,
    excluded: &BTreeSet<PathBuf>,
) -> std::io::Result<Option<ignore::Walk>> {
    let scan_roots: BTreeSet<PathBuf> = usages
        .roots
        .iter()
        .map(|path| {
            path.canonicalize().map_err(|err| {
                std::io::Error::new(err.kind(), format!("{}: {err}", path.display()))
            })
        })
        .collect::<Result<_, _>>()?;
    let mut roots = scan_roots.iter();
    let Some(first) = roots.next() else {
        return Ok(None);
    };
    let mut builder = ignore::WalkBuilder::new(first);
    for root in roots {
        builder.add(root);
    }
    // Respect ignore files even when the source directory is not a Git checkout.
    builder
        .require_git(false)
        .hidden(false)
        .ignore(usages.respect_ignore_files)
        .git_ignore(usages.respect_gitignore)
        .git_global(usages.respect_gitignore)
        .git_exclude(usages.respect_gitignore);
    let excluded_dirs = excluded.clone();
    builder.filter_entry(move |entry| {
        !entry.file_type().is_some_and(|kind| kind.is_dir())
            || (entry.file_name() != ".git"
                && !entry
                    .path()
                    .canonicalize()
                    .is_ok_and(|path| excluded_dirs.contains(&path)))
    });

    Ok(Some(builder.build()))
}

/// The text of a source file.
///
/// Old C and C++ files are often in another encoding than UTF-8, mostly because of a comment,
/// so a file is read as far as the two agree.
struct SourceText {
    content: String,
    /// Where the first byte is that is no UTF-8.
    undecoded: Option<usize>,
}

impl SourceText {
    fn read(path: &Path) -> std::io::Result<Self> {
        if std::fs::metadata(path)?.len() > MAX_FILE_BYTES {
            return Err(std::io::Error::other(format!(
                "{} exceeds the usage scanner's 4 MiB limit; exclude generated files with an ignore rule",
                path.display()
            )));
        }
        Ok(match String::from_utf8(std::fs::read(path)?) {
            Ok(content) => Self {
                content,
                undecoded: None,
            },
            Err(err) => Self {
                content: String::from_utf8_lossy(err.as_bytes()).into_owned(),
                undecoded: Some(err.utf8_error().valid_up_to()),
            },
        })
    }
}

pub(crate) fn scan_config(
    keys: &[DefinedKey],
    usages: &UsageConfig,
    excluded: &BTreeSet<PathBuf>,
) -> std::io::Result<UsageScan> {
    let Some(files) = source_files(usages, excluded)? else {
        return Ok(UsageScan::default());
    };
    let key_names: BTreeSet<&str> = keys.iter().map(|key| key.key.as_str()).collect();
    let generated: BTreeSet<_> = keys.iter().flat_map(|key| &key.generated_names).collect();

    let mut literals = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    let mut dynamic = Vec::new();
    let mut calls = Vec::new();
    let mut syntax_errors = BTreeSet::new();
    let mut scanned = BTreeSet::new();
    let mut unread = Vec::new();
    for entry in files {
        let entry = entry.map_err(std::io::Error::other)?;
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let is_source = is_source_file(entry.path());
        let path = match entry.path().canonicalize() {
            Err(_) if !is_source => continue,
            path => path?,
        };
        if excluded.contains(&path) || !scanned.insert(path.clone()) {
            continue;
        }
        // The expressions of a Blade template are text to the parser for PHP.
        if !is_source || path.to_string_lossy().ends_with(".blade.php") {
            unread.push(path.clone());
        }
        if !is_source {
            continue;
        }
        let SourceText { content, undecoded } = SourceText::read(&path)?;
        let mut references = source::scan(&path, &content, &usages.functions)
            .map_err(|err| std::io::Error::new(err.kind(), format!("{}: {err}", path.display())))?;
        references.add_syntax_error(undecoded);
        if let Some(offset) = references.syntax_error {
            syntax_errors.insert(SyntaxError::new(path.clone(), &content, offset));
        }
        literals.extend(
            references
                .literals
                .into_iter()
                .filter(|literal| key_names.contains(literal.as_str())),
        );
        names.extend(
            references
                .names
                .into_iter()
                .filter(|name| generated.contains(name)),
        );
        if usages.dynamic != DynamicUsages::Deny {
            prefixes.extend(
                references
                    .dynamic
                    .iter()
                    .filter_map(|usage| usage.prefix.clone()),
            );
        }
        // A key that was not decoded is another one than the source names.
        let is_checkable = undecoded.is_none()
            && source::Dialect::for_path(&path).is_some_and(source::Dialect::has_checkable_calls);
        if is_checkable {
            let prefixes = references.dynamic.iter();
            let prefixes: Vec<_> = prefixes
                .filter(|usage| usage.prefix.is_some())
                .cloned()
                .collect();
            if !references.calls.is_empty() || !prefixes.is_empty() {
                calls.push(call_checks::CallSource {
                    path: path.clone(),
                    content: content.clone(),
                    calls: references.calls,
                    prefixes,
                });
            }
        }
        if usages.dynamic != DynamicUsages::Allow && !references.dynamic.is_empty() {
            dynamic.push(DynamicSource {
                path,
                content,
                references: references.dynamic,
            });
        }
    }
    let unused = keys
        .iter()
        .filter(|key| {
            let referenced = literals.contains(&key.key)
                || !key.generated_names.is_disjoint(&names)
                || prefixes.iter().any(|prefix| key.key.starts_with(prefix));
            !referenced && !is_allowed(&key.allow, LintCode::UnusedKey)
        })
        .cloned()
        .collect();
    Ok(UsageScan {
        unused: find_in_unread_files(unused, &unread),
        dynamic,
        calls,
        syntax_errors,
    })
}

/// Finds the unused keys in the text of files that no parser reads as code.
///
/// A key counts if it is in quotes, or on its own if it has a dot.
/// Any text can contain a word such as `title`.
fn find_in_unread_files(unused: Vec<DefinedKey>, files: &[PathBuf]) -> Vec<UnusedKey> {
    let names = unused.iter().map(|key| key.key.clone());
    let mut found: BTreeMap<String, BTreeSet<PathBuf>> =
        names.map(|name| (name, BTreeSet::new())).collect();
    // Without a key to look for, no file has to be read.
    let files = if found.is_empty() { &[] } else { files };
    for path in files {
        if !std::fs::metadata(path).is_ok_and(|metadata| metadata.len() <= MAX_FILE_BYTES) {
            continue;
        }
        // Images and most other files without text are no UTF-8.
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        // Other quotes between two of a kind belong to the text, as in `"user's"`.
        let quoted = ['"', '\'', '`'].into_iter();
        let quoted = quoted.flat_map(|quote| content.split(quote));
        let words = content.split(|c| !is_key_char(c));
        for text in quoted.chain(words.filter(|word| word.contains('.'))) {
            if let Some(files) = found.get_mut(text) {
                files.insert(path.clone());
            }
        }
    }
    let unused = unused.into_iter().map(|key| UnusedKey {
        unread_files: found.remove(&key.key).unwrap_or_default(),
        key,
    });
    unused.collect()
}

/// Explains that keys may be reported as unused because of files that were not fully read.
pub(crate) fn syntax_error_note(errors: &BTreeSet<SyntaxError>) -> Option<Diagnostic<FileId>> {
    if errors.is_empty() {
        return None;
    }
    let files = if errors.len() == 1 { "file" } else { "files" };
    let note = Diagnostic::note()
        .with_message(format!(
            "{} source {files} could not be read completely, so a key may be used there although \
             it is reported as unused",
            errors.len()
        ))
        .with_notes(first_lines(errors));
    Some(note)
}

#[cfg(test)]
mod tests {
    use super::{DefinedKey, find_unused_keys};
    #[cfg(feature = "tree-sitter")]
    use crate::config::usages::DynamicUsages;
    use crate::config::usages::UsageConfig;
    use color_eyre::eyre;
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir(prefix: &str) -> eyre::Result<PathBuf> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);

        let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "globetrotter-dead-keys-{prefix}-{}-{nanos}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(path)
    }

    /// An empty catalog has no unused keys, even when a source root is configured.
    #[test_util::test]
    fn empty_key_set_returns_no_diagnostics() -> eyre::Result<()> {
        let dir = temp_dir("empty")?;
        let diagnostics =
            find_unused_keys(&[], std::slice::from_ref(&dir), &BTreeSet::new(), false)?;
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// An explicitly requested root is scanned even when it contains a config.
    #[test_util::test]
    fn explicit_root_with_config_file_is_still_scanned() -> eyre::Result<()> {
        let dir = temp_dir("root-config")?;
        std::fs::write(
            dir.join(".globetrotter.yaml"),
            indoc::indoc! {"
                version: 1
                configs: []
            "},
        )?;
        std::fs::write(
            dir.join("app.ts"),
            indoc::indoc! {"
                export const title = t('upload.title');
            "},
        )?;

        let key = DefinedKey {
            key: "upload.title".to_string(),
            generated_names: BTreeSet::new(),
            file_id: 0,
            span: 0..0,
            allow: BTreeSet::new(),
            arguments: globetrotter_model::Arguments::default(),
        };

        let diagnostics =
            find_unused_keys(&[key], std::slice::from_ref(&dir), &BTreeSet::new(), false)?;
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// A call in C++ can be a macro that makes another key, and a key that was not decoded is
    /// another one, so neither is checked against the catalog.
    #[cfg(feature = "tree-sitter")]
    #[test_util::test]
    fn only_reliable_calls_are_checked() -> eyre::Result<()> {
        let source = br#"t("gone"); t("gone." + kind);"#;
        for (name, comment, checked) in [
            ("app.js", &b"// UTF-8\n"[..], vec![(1, 1)]),
            ("app.js", b"// Latin-1: \xfc\n", vec![]),
            ("app.cpp", b"// UTF-8\n", vec![]),
        ] {
            let dir = temp_dir("checked-calls")?;
            std::fs::write(dir.join(name), [comment, source].concat())?;
            let usages = UsageConfig {
                roots: vec![dir.clone()],
                ..UsageConfig::default()
            };
            let scan = super::scan_config(&[], &usages, &BTreeSet::new())?;
            let counts = scan.calls.iter();
            let counts: Vec<_> = counts
                .map(|source| (source.calls.len(), source.prefixes.len()))
                .collect();
            assert_eq!(counts, checked, "{name}: {comment:?}");
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    /// A file in another encoding than UTF-8 is read as far as the two agree, and the note
    /// names its first byte that is no UTF-8.
    /// U+FFFD in a UTF-8 file is a character like any other.
    #[test_util::test]
    fn sources_in_other_encodings_are_read() -> eyre::Result<()> {
        for (comment, unread) in [
            (&b"// Latin-1: \xfc\n"[..], vec![(1, 13)]),
            ("// UTF-8: \u{fffd}\n".as_bytes(), vec![]),
        ] {
            let dir = temp_dir("encoding")?;
            let code = br#"auto title = t("title");"#;
            std::fs::write(dir.join("app.h"), [comment, code].concat())?;
            let usages = UsageConfig {
                roots: vec![dir.clone()],
                ..UsageConfig::default()
            };
            let scan = super::scan_config(&[defined_key("title")], &usages, &BTreeSet::new())?;
            assert!(scan.unused.is_empty());
            let places: Vec<_> = scan
                .syntax_errors
                .iter()
                .map(|error| (error.line, error.column))
                .collect();
            assert_eq!(places, unread);
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    fn defined_key(key: &str) -> DefinedKey {
        DefinedKey {
            key: key.to_string(),
            generated_names: BTreeSet::new(),
            file_id: 0,
            span: 0..0,
            allow: BTreeSet::new(),
            arguments: globetrotter_model::Arguments::default(),
        }
    }

    /// Typst documents are discovered by extension and follow the configured dynamic policy.
    #[cfg(feature = "tree-sitter")]
    #[test_util::test]
    fn typst_documents_follow_the_dynamic_usage_policy() -> eyre::Result<()> {
        let dir = temp_dir("typst")?;
        std::fs::write(
            dir.join("report.typ"),
            indoc::indoc! {r#"
                #import "translations.typ": translator
                #let t = translator("en")
                = #t("report.title")
                // #t("report.commented")
                #for kind in kinds [#t("report.status." + kind)]
            "#},
        )?;
        let keys = ["report.title", "report.commented", "report.status.open"].map(defined_key);
        let unused_under = |dynamic| -> eyre::Result<_> {
            let usages = UsageConfig {
                roots: vec![dir.clone()],
                dynamic,
                ..UsageConfig::default()
            };
            let scan = super::scan_config(&keys, &usages, &BTreeSet::new())?;
            let unused = scan.unused.into_iter().map(|unused| unused.key.key);
            let unused: Vec<String> = unused.collect();
            let dynamic: usize = scan.dynamic.iter().map(|file| file.references.len()).sum();
            Ok((unused, dynamic))
        };

        // The literal call counts, the commented call does not, and the prefix keeps the
        // status subtree alive unless the policy denies dynamic usages.
        assert_eq!(
            unused_under(DynamicUsages::Allow)?,
            (vec!["report.commented".to_owned()], 0)
        );
        assert_eq!(
            unused_under(DynamicUsages::Warn)?,
            (vec!["report.commented".to_owned()], 1)
        );
        assert_eq!(
            unused_under(DynamicUsages::Deny)?,
            (
                vec![
                    "report.commented".to_owned(),
                    "report.status.open".to_owned()
                ],
                1
            )
        );

        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
