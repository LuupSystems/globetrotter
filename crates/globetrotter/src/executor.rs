//! Translation loading, validation, linting, and output orchestration.
//!
//! Each config follows a staged pipeline: resolve and parse source files, stop
//! on file-local errors, merge catalogs while reporting cross-file conflicts,
//! validate the complete catalog, and only then generate outputs.
//! Files are written once the outputs of every config are generated.

use crate::{
    config::{
        settings::{Settings, SettingsLayer},
        v1::{self as config, PathOrGlobPattern},
    },
    error::{Error, FailedWithErrors, IoError, OutputError, Tally},
    model,
    progress::{Logger, display_path, print_line},
};
use codespan_reporting::diagnostic::{Diagnostic, Label, Severity};
use futures::future::{Future, TryFutureExt};
use futures::stream::{self, StreamExt, TryStreamExt};
use globetrotter_model::{
    diagnostics::{DiagnosticExt, FileId, Spanned, ToDiagnostics, duplicate_key},
    lint::{AllowEntry, LintOptions},
    validation::ValidationOptions,
};
use itertools::Itertools;
use normalize_path::NormalizePath;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf, Prefix};
use std::pin::Pin;
use std::sync::Arc;

/// Parameters for the cross-cutting lint checks beyond per-key validation.
#[derive(Debug, Clone, Default)]
pub struct LintParams {
    /// Whether to report duplicate translations (across keys and within a key).
    pub detect_duplicates: bool,
    /// Nonempty roots override every config's declared roots.
    /// An empty list preserves each config's roots.
    pub usages: Vec<PathBuf>,
    /// A supplied policy overrides each config's dynamic-call policy.
    pub dynamic_usages: Option<crate::config::usages::DynamicUsages>,
    /// A supplied policy overrides each config's static-call policy.
    pub call_usages: Option<crate::config::usages::CallUsages>,
    /// A supplied value overrides each config's `.ignore` filtering.
    pub respect_ignore_files: Option<bool>,
    /// A supplied value overrides each config's Git ignore-file filtering.
    pub respect_gitignore: Option<bool>,
    /// LLM-judged translation-consistency review; `None` disables the check.
    ///
    /// Requires the `llm-judge` feature to be enabled in this build; otherwise
    /// a request is ignored with a warning.
    pub llm_judge: Option<LlmJudgeParams>,
}

/// Settings for the LLM-judged translation-consistency review.
///
/// Kept independent of the `llm-judge` feature so callers (e.g. the CLI) can
/// always construct [`LintParams`]; requests only go out when the feature is
/// compiled in. Field semantics match `globetrotter_llm_judge::Options` (not
/// linked: that crate is absent from default-feature builds).
#[derive(Debug, Clone)]
pub struct LlmJudgeParams {
    /// Base URL of the OpenAI-compatible endpoint.
    pub base_url: String,
    /// Model name as known to the endpoint.
    pub model: String,
    /// Environment variable read for the API key.
    pub api_key_env: String,
    /// Maximum number of in-flight requests.
    pub concurrency: usize,
    /// Sampling temperature.
    pub temperature: f32,
    /// Reasoning effort for models that support it; `None` sends none.
    pub effort: Option<LlmJudgeEffort>,
    /// Prompt template overriding the built-in one.
    pub template: Option<String>,
    /// Findings below this confidence are suppressed; `0.0` reports everything.
    pub min_confidence: f64,
    /// Verdict cache location; `None` uses the OS user cache directory.
    pub cache_dir: Option<PathBuf>,
    /// Maximum number of cached verdicts kept on disk; `0` disables caching.
    pub cache_capacity: usize,
}

/// Reasoning effort requested from the judge model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LlmJudgeEffort {
    /// Minimal reasoning; fastest.
    Low,
    /// Balanced reasoning; the tested sweet spot for drift detection.
    #[default]
    Medium,
    /// Maximal reasoning; slowest.
    High,
}

pub(crate) async fn write_to_file(path: &Path, data: impl AsRef<[u8]>) -> Result<(), IoError> {
    use tokio::io::AsyncWriteExt;

    let err = |source: std::io::Error| IoError::new(path, source);

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(err)?;
    }

    let output_file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .await
        .map_err(err)?;

    let mut writer = tokio::io::BufWriter::new(output_file);
    writer.write_all(data.as_ref()).await.map_err(err)?;
    writer.flush().await.map_err(err)
}

/// Returns the file that writing to `path` creates or replaces.
///
/// Two spellings of one file, such as a relative path or one through a symlinked
/// directory, give the same path even if the file does not exist yet.
fn destination(path: &Path) -> std::io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let resolved = path.ancestors().find_map(|existing| {
        let rest = path.strip_prefix(existing).ok()?;
        Some(existing.canonicalize().ok()?.join(rest))
    });
    Ok(resolved.unwrap_or(path))
}

pub(crate) fn resolve_path(base_dir: Option<&Path>, path: &Path) -> PathBuf {
    let output_path = match base_dir {
        None => path.to_path_buf(),
        Some(_) if path.is_absolute() => path.to_path_buf(),
        Some(base_dir) => base_dir.join(path),
    };
    output_path.normalize()
}

/// The files a path or glob pattern expands to, relative to `base_dir`.
struct Expanded {
    /// The pattern as resolved against `base_dir`, for diagnostics.
    pattern: String,
    /// Each match, or the error that stopped expansion.
    paths: Vec<Result<PathBuf, Error>>,
}

/// Escapes a directory so that a glob joined to it matches the directory itself.
///
/// Only names with glob syntax are escaped.
/// `glob` opens every other component by name, and the `?` in a Windows prefix
/// such as `\\?\C:` must stay as it is.
fn escape_glob(dir: &Path) -> PathBuf {
    dir.components()
        .map(|component| {
            let text = component.as_os_str().to_string_lossy();
            match component {
                Component::Normal(_) if text.contains(['*', '?', '[']) => {
                    glob::Pattern::escape(&text)
                }
                _ => text.into_owned(),
            }
        })
        .collect()
}

/// Spells the root of an absolute Windows path in the one form used for globbing.
///
/// Windows roots have two spellings, and an exclusion only removes a match that
/// has the same one.
/// Drives get the `\\?\C:\` form of canonical paths.
/// Network shares get the `\\server\share\` form, because `glob` finds nothing
/// below `\\?\UNC\`.
/// The separator after the share matters, because `glob` panics without it.
fn with_glob_root(path: PathBuf) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let root = match prefix.kind() {
        Prefix::Disk(letter) if path.has_root() => format!(r"\\?\{}:\", char::from(letter)),
        Prefix::VerbatimUNC(server, share) => {
            format!(r"\\{}\{}\", server.display(), share.display())
        }
        _ => return path,
    };
    let mut respelled = PathBuf::from(root);
    respelled.extend(components);
    respelled
}

/// Expands a path or glob pattern; the matches are what the file system
/// yields and are not canonicalized.
fn expand_pattern(base_dir: Option<&Path>, path_or_glob_pattern: &str) -> Expanded {
    let path_or_glob_pattern = Path::new(path_or_glob_pattern);
    let pattern = resolve_path(base_dir, path_or_glob_pattern)
        .to_string_lossy()
        .into_owned();
    // Only the configured part is a glob, not the directory of the config file.
    let base_dir = base_dir.map(escape_glob);
    let glob_pattern = with_glob_root(resolve_path(base_dir.as_deref(), path_or_glob_pattern));
    let options = glob::MatchOptions {
        case_sensitive: false,
        require_literal_separator: false,
        require_literal_leading_dot: false,
    };
    let paths = match glob::glob_with(&glob_pattern.to_string_lossy(), options) {
        Err(source) => vec![Err(Error::Pattern {
            source,
            path: pattern.clone(),
        })],
        Ok(entries) => entries
            .map(|entry| {
                entry.map_err(|source| Error::Glob {
                    source,
                    path: pattern.clone(),
                })
            })
            .collect(),
    };
    Expanded { pattern, paths }
}

/// Expands one input pattern, warning when it matches nothing.
pub(crate) fn resolve_input_paths(
    base_dir: Option<&Path>,
    path_or_glob_pattern: &Spanned<PathOrGlobPattern>,
    file_id: Option<FileId>,
    strict: bool,
    diagnostics: &mut Vec<Diagnostic<FileId>>,
) -> Vec<Result<PathBuf, Error>> {
    let Expanded { pattern, paths } = expand_pattern(base_dir, path_or_glob_pattern.as_ref());

    if paths.is_empty() {
        let mut diagnostic = Diagnostic::warning_or_error(strict)
            .with_message(format!("pattern {pattern:?} did not match input"));

        if let Some(file_id) = file_id {
            diagnostic = diagnostic.with_labels(vec![
                Label::primary(file_id, path_or_glob_pattern.span.clone())
                    .with_message("this file path or glob pattern matched zero files"),
            ]);
        }
        diagnostics.push(diagnostic);

        if let Some(file_id) = file_id {
            let diagnostic = Diagnostic::note().with_labels(vec![
                Label::secondary(file_id, path_or_glob_pattern.span.clone())
                    .with_message(format!("resolves to {pattern:?}")),
            ]);
            diagnostics.push(diagnostic);
        }
    }

    paths
}

type OutputFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<Output>, OutputError>> + 'a>>;

/// One generated output that has not been written yet.
pub(crate) struct Output {
    /// The language or target, such as `en` or `rust`.
    pub name: String,
    /// The aligned start of the output's progress lines.
    pub log_prefix: String,
    /// Every file the output is written to.
    pub paths: Vec<PathBuf>,
    /// The contents of each file.
    pub contents: Vec<u8>,
    /// The size of the contents, if progress lines show it.
    pub size: Option<String>,
}

/// Everything one config generates.
struct GeneratedConfig {
    config_file: Arc<config::ConfigFile<FileId>>,
    settings: Settings,
    outputs: Vec<Output>,
}

/// A translation file selected by an input and registered for diagnostics.
struct SourceFile {
    /// The input that selected the file, which decides its key prefix.
    input: config::Input,
    /// The canonical path of the file.
    path: PathBuf,
    /// The diagnostic file id the contents were registered under.
    file_id: FileId,
    /// The raw TOML contents.
    contents: String,
}

/// One parsed translation file with its file-local diagnostics.
struct ParsedFile {
    file_id: FileId,
    translations: model::Translations,
    diagnostics: Vec<Diagnostic<FileId>>,
}

/// The key prefix segments an input adds to every key of `path`.
///
/// `base_dir` is the config directory that relative-path prefixes are taken
/// from.
fn key_prefix(input: &config::Input, path: &Path, base_dir: Option<&Path>) -> Vec<String> {
    let mut prefix: Vec<String> = Vec::new();

    if input
        .prepend_relative_path
        .as_deref()
        .copied()
        .unwrap_or(false)
    {
        if let Some(base_dir) = base_dir
            && let Some(rel_path) = pathdiff::diff_paths(path, base_dir)
        {
            let mut components: Vec<String> = rel_path
                .components()
                .filter_map(|c| {
                    use std::path::Component;
                    match c {
                        Component::Normal(os) => Some(os.to_string_lossy().to_string()),
                        _ => None,
                    }
                })
                .collect();

            if let Some(last) = components.last_mut()
                && let Some(stripped) = Path::new(last).file_stem()
            {
                *last = stripped.to_string_lossy().to_string();
            }

            prefix.extend(components.into_iter().filter(|p| !p.is_empty()));
        }
    } else if input.prepend_filename.as_deref().copied().unwrap_or(false) {
        let file_stem = path
            .file_stem()
            .map(|name| name.to_string_lossy().to_string());
        if let Some(file_stem) = file_stem
            && !file_stem.is_empty()
        {
            prefix.push(file_stem);
        }
    }

    if let Some(extra_prefix) = input
        .prefix
        .as_ref()
        .map(|prefix| prefix.as_ref().as_str())
        .filter(|extra_prefix| !extra_prefix.is_empty())
    {
        prefix.push(extra_prefix.to_string());
    }

    prefix
}

/// Parses one translation file and applies its input's key prefix.
///
/// A file that fails to parse yields an empty catalog and the parse error as
/// a diagnostic, so every file's problems are reported in one run.
fn parse_source_file(file: &SourceFile, base_dir: Option<&Path>, strict: bool) -> ParsedFile {
    let mut diagnostics = vec![];
    let mut translations =
        match model::Translations::from_str(&file.contents, file.file_id, strict, &mut diagnostics)
        {
            Err(err) => {
                diagnostics.extend(err.to_diagnostics(file.file_id));
                model::Translations::default()
            }
            Ok(translations) => translations,
        };

    let prefix = key_prefix(&file.input, &file.path, base_dir);
    if !prefix.is_empty() {
        let separator = file
            .input
            .separator
            .as_ref()
            .map_or(".", |sep| sep.as_ref().as_str());
        translations.0 = translations
            .0
            .into_iter()
            .map(|(key, value)| {
                let prefixed_key = prefix
                    .iter()
                    .map(String::as_str)
                    .chain([key.as_ref().as_str()])
                    .join(separator);
                (Spanned::new(key.span, prefixed_key), value)
            })
            .collect();
    }

    ParsedFile {
        file_id: file.file_id,
        translations,
        diagnostics,
    }
}

fn combine_translations(
    files: Vec<ParsedFile>,
    diagnostics: &mut Vec<Diagnostic<FileId>>,
) -> model::Translations {
    // Detect cross-file duplicates before map insertion can hide an occurrence.
    let duplicates = files
        .iter()
        .flat_map(|file| file.translations.0.keys())
        .duplicates();

    for duplicate in duplicates {
        let definitions = files.iter().flat_map(|file| {
            file.translations
                .0
                .keys()
                .filter(|key| key == &duplicate)
                .map(|key| Spanned::new(key.span.clone(), file.file_id))
        });
        diagnostics.push(duplicate_key(duplicate, definitions));
    }

    // Merge only after diagnostics capture the source occurrences.
    // The first definition stays whole, so its key still names its place in its
    // file.
    let mut merged = model::Translations::default();
    for (key, translation) in files.into_iter().flat_map(|file| file.translations) {
        merged.0.entry(key).or_insert(translation);
    }
    merged
}

/// Assembles one configuration's catalog from its parsed input files.
///
/// Every file's keys are merged, reporting any key defined more than once, the
/// optional `max_keys` limit is applied, and the config's own `allow` entries
/// are added to every key.
/// Adding them here, rather than in one consumer, is what lets every pass that
/// reads a key's `allow` — linting, dead-key detection, the LLM judge — see the
/// same suppressions.
fn assemble_catalog(
    files: Vec<ParsedFile>,
    max_keys: Option<usize>,
    allow: &BTreeSet<AllowEntry>,
    diagnostics: &mut Vec<Diagnostic<FileId>>,
) -> model::Translations {
    let mut translations = combine_translations(files, diagnostics);
    limit_keys(max_keys, &mut translations);
    translations.extend_allow(allow);
    translations
}

/// Truncates `translations` to its first `max_keys` keys, warning about what is
/// dropped; `None` is a no-op. See [`Executor::max_keys`].
fn limit_keys(max_keys: Option<usize>, translations: &mut model::Translations) {
    let Some(max_keys) = max_keys else {
        return;
    };
    let total = translations.0.len();
    if total > max_keys {
        translations.0.truncate(max_keys);
        tracing::warn!(
            "processing only the first {max_keys} of {total} translation keys (max-keys limit)"
        );
    }
}

/// Drives the staged translation pipeline for a set of configs.
///
/// Within one config, source diagnostics and catalog validation must succeed
/// before any output future is polled.
pub struct Executor {
    /// The caller's settings overrides, applied over each config's own
    /// settings by [`Settings::resolve`].
    pub overrides: SettingsLayer,
    /// Base directory used to render output paths relative for display.
    pub global_base_dir_for_display: Option<PathBuf>,
    /// Handlebars engine used to template output paths.
    ///
    /// [`Self::new`] makes it strict, so an unknown placeholder is an error.
    pub handlebars: handlebars::Handlebars<'static>,
    /// Renders diagnostics produced during execution.
    pub diagnostic_printer: crate::diagnostics::Printer,
    /// Formats progress log lines.
    pub logger: Logger,
    /// Process only the first `N` translation keys of each config; `None`
    /// processes everything.
    ///
    /// A debugging aid: it lets a change (or the LLM judge) be tried against a
    /// small subset of a real corpus before paying for a full run. Truncation
    /// is warned about, never silent.
    pub max_keys: Option<usize>,
}

impl Executor {
    /// Creates an executor with default settings overrides and aligned logging.
    ///
    /// The remaining fields are public, so a caller sets what it needs with
    /// struct update syntax: `Executor { max_keys: Some(25), ..Executor::new(…) }`.
    #[must_use]
    pub fn new<F>(
        configs: &config::Configs<F>,
        diagnostic_printer: crate::diagnostics::Printer,
    ) -> Self {
        let logger = Logger::new(configs);
        let mut handlebars = handlebars::Handlebars::default();
        handlebars.set_strict_mode(true);
        Self {
            overrides: SettingsLayer::default(),
            global_base_dir_for_display: None,
            handlebars,
            diagnostic_printer,
            logger,
            max_keys: None,
        }
    }

    /// The lint-time `strict` value.
    ///
    /// Lint reports warnings by default regardless of a config's `strict`
    /// (which governs generation); only an explicit override escalates.
    fn lint_strict(&self) -> bool {
        self.overrides.strict.unwrap_or(false)
    }

    /// Emits every diagnostic and counts what was emitted.
    async fn emit_all(&self, diagnostics: &[Diagnostic<FileId>]) -> Result<Tally, Error> {
        let mut tally = Tally::default();
        for diagnostic in diagnostics {
            tally.record(diagnostic.severity);
            self.diagnostic_printer.emit(diagnostic).await?;
        }
        Ok(tally)
    }

    /// Names a config and the file it comes from.
    async fn config_owner(
        &self,
        config_file: &config::ConfigFile<FileId>,
    ) -> Result<String, Error> {
        let name = config_file.config.name.as_ref();
        Ok(match config_file.file_id {
            Some(file_id) => {
                let source_name = self.diagnostic_printer.source_name(file_id).await?;
                format!("{name} ({source_name})")
            }
            None => name.clone(),
        })
    }

    /// Writes one output to all its files, or only announces them during a dry
    /// run.
    async fn write_output(&self, output: &Output, settings: &Settings) -> Result<(), IoError> {
        for path in &output.paths {
            let display_path = display_path(
                self.global_base_dir_for_display.as_deref(),
                path,
                settings.print_absolute_paths,
            );
            let mut line = if settings.dry_run {
                let outcome = self.logger.dry_run_would_write(&display_path);
                format!("{} {outcome}", output.log_prefix)
            } else {
                write_to_file(path, &output.contents).await?;
                format!("{} wrote {}", output.log_prefix, display_path.display())
            };
            if let Some(size) = &output.size {
                line = format!("{line} {size}");
            }
            print_line(line)?;
        }
        Ok(())
    }

    /// Reads one translation file and registers it for diagnostics.
    async fn read_source_file(
        &self,
        input: config::Input,
        path: PathBuf,
    ) -> Result<SourceFile, Error> {
        let path = tokio::fs::canonicalize(&path)
            .await
            .map_err(|source| IoError::new(path, source))?;

        tracing::debug!(path = ?path, "reading translations");

        let contents = tokio::fs::read_to_string(&path)
            .await
            .map_err(|source| IoError::new(&path, source))?;

        let source_name = self
            .global_base_dir_for_display
            .as_ref()
            .and_then(|base_dir| pathdiff::diff_paths(&path, base_dir))
            .unwrap_or(path.clone());
        let file_id = self
            .diagnostic_printer
            .add_source_file(&source_name, contents.clone())
            .await;

        Ok(SourceFile {
            input,
            path,
            file_id,
            contents,
        })
    }

    /// The files every input selects, in input order, paired with their
    /// input.
    ///
    /// An exclusion that matches nothing is not reported, unlike an input, but
    /// an invalid exclusion pattern is still an error.
    fn unique_input_paths<'a>(
        inputs: &'a [config::Input],
        base_dir: Option<&'a Path>,
        strict: bool,
        file_id: Option<FileId>,
        diagnostics: &'a mut Vec<Diagnostic<FileId>>,
    ) -> impl Iterator<Item = Result<(config::Input, PathBuf), Error>> + use<'a> {
        inputs
            .iter()
            .flat_map(move |input| {
                let included = resolve_input_paths(
                    base_dir,
                    &input.path_or_glob_pattern,
                    file_id,
                    strict,
                    diagnostics,
                );
                let (excluded, errors): (HashSet<PathBuf>, Vec<Error>) = input
                    .exclude
                    .iter()
                    .flat_map(|exclude| expand_pattern(base_dir, exclude.as_ref()).paths)
                    .partition_result();

                errors.into_iter().map(Err).chain(
                    included
                        .into_iter()
                        .filter_ok(move |path| !excluded.contains(path))
                        .map_ok(|path| (input.clone(), path)),
                )
            })
            // Preserve distinct input policies while removing exact repeats.
            .dedup_by(|a, b| match (a, b) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            })
    }

    /// Resolves, reads, and parses all translation inputs for a config.
    ///
    /// Diagnostics from input resolution are pushed onto `diagnostics`; per-file
    /// parse diagnostics travel with the returned files.
    async fn load_translations(
        &self,
        config_file: &config::ConfigFile<FileId>,
        strict: bool,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<Vec<ParsedFile>, Error> {
        let inputs: Vec<_> = Self::unique_input_paths(
            &config_file.config.inputs,
            config_file.config_dir.as_deref(),
            strict,
            config_file.file_id,
            diagnostics,
        )
        .collect();

        stream::iter(inputs)
            .map(|input| async {
                let (input, path) = input?;
                self.read_source_file(input, path).await
            })
            .buffer_unordered(16)
            .and_then(|file| async {
                // Parsing is CPU-bound, so it runs off the async runtime.
                let base_dir = config_file.config_dir.clone();
                let parsed = tokio::task::spawn_blocking(move || {
                    parse_source_file(&file, base_dir.as_deref(), strict)
                })
                .await?;
                Ok(parsed)
            })
            .try_collect::<Vec<_>>()
            .await
    }

    /// Loads one config's input files and emits their diagnostics.
    async fn load_files(
        &self,
        config_file: &config::ConfigFile<FileId>,
        strict: bool,
    ) -> Result<(Vec<ParsedFile>, Tally), Error> {
        let mut diagnostics = vec![];
        let mut files = self
            .load_translations(config_file, strict, &mut diagnostics)
            .await?;

        // Emit per-file diagnostics before catalogs are merged.
        let mut tally = self.emit_all(&diagnostics).await?;
        for file in &mut files {
            tally += self.emit_all(&file.diagnostics).await?;
            file.diagnostics.clear();
        }
        Ok((files, tally))
    }

    /// Merges parsed files into one catalog and emits the cross-file
    /// diagnostics.
    async fn assemble(
        &self,
        config_file: &config::ConfigFile<FileId>,
        files: Vec<ParsedFile>,
    ) -> Result<(Arc<model::Translations>, Tally), Error> {
        // Assemble the catalog off the async runtime.
        let max_keys = self.max_keys;
        let allow = config_file.config.allow.clone();
        let (translations, diagnostics) = tokio::task::spawn_blocking(move || {
            let mut diagnostics: Vec<Diagnostic<FileId>> = vec![];
            let translations = assemble_catalog(files, max_keys, &allow, &mut diagnostics);
            (Arc::new(translations), diagnostics)
        })
        .await?;

        let tally = self.emit_all(&diagnostics).await?;
        Ok((translations, tally))
    }

    /// Generates all outputs of one configuration without writing them.
    async fn generate_config(
        &self,
        config_file: config::ConfigFile<FileId>,
    ) -> Result<GeneratedConfig, Error> {
        tracing::debug!(name = config_file.config.name.as_ref(), "executing");
        let config_file = Arc::new(config_file);

        // Resolve settings, then load every input file, stopping on
        // file-local errors before catalogs are merged.
        let settings = Settings::resolve(&config_file.config.settings, &self.overrides);
        let (files, tally) = self.load_files(&config_file, settings.strict).await?;
        tally.fail_on_errors()?;

        // Merge the catalog, stopping on cross-file conflicts before validation.
        let (translations, tally) = self.assemble(&config_file, files).await?;
        tally.fail_on_errors()?;

        // Start validating the merged catalog before any output future is polled.
        let validate_translations = tokio::task::spawn_blocking({
            let translations = Arc::clone(&translations);
            let config_file = Arc::clone(&config_file);
            let settings = settings.clone();
            move || {
                let mut diagnostics = vec![];
                let options = ValidationOptions {
                    required_languages: &config_file.config.languages,
                    template_engine: settings.template_engine.as_ref(),
                    strict: settings.strict,
                    check_templates: settings.check_templates,
                };
                translations.validate(
                    &config_file.config.name,
                    config_file.file_id,
                    &mut diagnostics,
                    &options,
                );
                diagnostics
            }
        });

        // A language listed twice is still one output.
        let languages: Vec<model::Language> = config_file
            .config
            .languages
            .iter()
            .map(|language| *language.as_ref())
            .unique()
            .collect();

        // Assemble target futures while validation runs in the worker pool.
        let output_futures: Vec<OutputFuture<'_>> = vec![
            Box::pin(
                self.generate_json_outputs(&config_file, &translations, &settings, &languages)
                    .map_err(OutputError::from),
            ),
            #[cfg(feature = "typescript")]
            Box::pin(
                self.generate_typescript_outputs(&config_file, &translations)
                    .map_err(OutputError::from),
            ),
            #[cfg(feature = "typst")]
            Box::pin(
                self.generate_typst_outputs(&config_file, &translations, &settings, &languages)
                    .map_err(OutputError::from),
            ),
            #[cfg(feature = "rust")]
            Box::pin(
                self.generate_rust_outputs(&config_file, &translations)
                    .map_err(OutputError::from),
            ),
        ];

        // Emit validation diagnostics before generating anything.
        let tally = self.emit_all(&validate_translations.await?).await?;
        tally.fail_on_errors()?;

        // Backends without a code generator only announce what they skip.
        #[cfg(feature = "golang")]
        Self::warn_missing_golang_generator(&config_file.config);
        #[cfg(feature = "python")]
        Self::warn_missing_python_generator(&config_file.config);

        // Generate independent outputs concurrently once validation succeeds.
        let outputs = futures::future::try_join_all(output_futures).await?;

        Ok(GeneratedConfig {
            config_file,
            settings,
            outputs: outputs.into_iter().flatten().collect(),
        })
    }

    /// Executes every configuration and writes its outputs.
    ///
    /// Nothing is written unless every output of every configuration was
    /// generated and each has a file of its own.
    ///
    /// # Errors
    ///
    /// Returns an error if reading translation files, validating configurations,
    /// emitting diagnostics, or generating any of the configured outputs fails,
    /// if two outputs have the same file, or if writing one fails.
    pub async fn execute(self, configs: config::Configs<FileId>) -> Result<Self, Error> {
        tracing::trace!(num_configs = configs.len(), "executing");

        let mut generated = Vec::with_capacity(configs.len());
        for config_file in configs {
            generated.push(self.generate_config(config_file).await?);
        }

        // Of two outputs with the same file, only one would survive.
        let mut writers = HashMap::new();
        for config in &generated {
            for output in &config.outputs {
                for path in &output.paths {
                    let destination =
                        destination(path).map_err(|source| IoError::new(path, source))?;
                    if let Some((other_config, other)) =
                        writers.insert(destination, (config, output))
                    {
                        let first = self.config_owner(&other_config.config_file).await?;
                        let second = self.config_owner(&config.config_file).await?;
                        return Err(Error::SharedOutputFile {
                            path: path.clone(),
                            first: format!("`{}` of {first}", other.name),
                            second: format!("`{}` of {second}", output.name),
                        });
                    }
                }
            }
        }

        for config in &generated {
            for output in &config.outputs {
                self.write_output(output, &config.settings).await?;
            }
        }

        Ok(self)
    }

    /// Lints one configuration's translation files and emits diagnostics.
    ///
    /// Unlike [`Self::execute`], no outputs are generated, and every
    /// stage runs even after errors so that one run reports everything.
    /// Returns the tally of emitted diagnostics together with the linted
    /// catalog.
    ///
    /// Findings are reported as warnings regardless of the config file's
    /// `strict` (which governs generation); only [`overrides`](Self::overrides)
    /// escalates them to errors.
    ///
    /// # Errors
    ///
    /// Returns an error if input files cannot be read or parsed, a spawned task
    /// fails to join, or emitting a diagnostic fails.
    pub async fn lint_config(
        &self,
        config_file: Arc<config::ConfigFile<FileId>>,
        params: &LintParams,
    ) -> Result<(Tally, Arc<model::Translations>), Error> {
        tracing::debug!(name = config_file.config.name.as_ref(), "linting");

        // Lint resolves like generation except for `strict`; see
        // `Self::lint_strict` for why the config's value is not consulted.
        let settings = Settings {
            strict: self.lint_strict(),
            ..Settings::resolve(&config_file.config.settings, &self.overrides)
        };

        let (files, mut tally) = self.load_files(&config_file, settings.strict).await?;
        let (translations, assembled) = self.assemble(&config_file, files).await?;
        tally += assembled;

        let lint_diagnostics = tokio::task::spawn_blocking({
            let translations = Arc::clone(&translations);
            let config_file = Arc::clone(&config_file);
            let detect_duplicates = params.detect_duplicates;
            move || {
                let mut diagnostics = vec![];
                let options = LintOptions {
                    required_languages: &config_file.config.languages,
                    template_engine: settings.template_engine.as_ref(),
                    strict: settings.strict,
                    detect_duplicates,
                };
                translations.lint(&mut diagnostics, &options);
                diagnostics
            }
        })
        .await?;
        tally += self.emit_all(&lint_diagnostics).await?;
        tally += self
            .emit_all(
                &self
                    .undeclared_implied_arguments(&config_file, &translations, settings.strict)
                    .await?,
            )
            .await?;

        Ok((tally, translations))
    }

    /// Warns about implied arguments that no key declares, which are most likely misspelled.
    async fn undeclared_implied_arguments(
        &self,
        config_file: &config::ConfigFile<FileId>,
        translations: &model::Translations,
        strict: bool,
    ) -> Result<Vec<Diagnostic<FileId>>, Error> {
        let undeclared: Vec<&String> = config_file
            .config
            .usages
            .implied_arguments
            .iter()
            .filter(|name| {
                !translations
                    .0
                    .values()
                    .any(|translation| translation.arguments.contains_key(name.as_str()))
            })
            .collect();
        if undeclared.is_empty() {
            return Ok(Vec::new());
        }
        let owner = self.config_owner(config_file).await?;
        Ok(undeclared
            .into_iter()
            .map(|name| {
                Diagnostic::warning_or_error(strict)
                    .with_message(format!(
                        "implied argument `{name}` is not declared by any key"
                    ))
                    .with_notes(vec![
                        format!("config: {owner}"),
                        "`usages.implied_arguments` names arguments that calls may omit; check the spelling or remove it".to_owned(),
                    ])
            })
            .collect())
    }

    async fn collect_usage_diagnostics(
        &self,
        config_file: &config::ConfigFile<FileId>,
        translations: &model::Translations,
        params: &LintParams,
        excluded: &BTreeSet<PathBuf>,
        usage_diagnostics: &mut UsageDiagnostics,
        call_checks: &mut crate::dead_keys::call_checks::CallChecks,
    ) -> Result<(), Error> {
        let usages = effective_usages(config_file, params);
        if !usages.roots.is_empty() {
            let defined_keys: Vec<_> = translations
                .0
                .iter()
                .map(|(key, translation)| crate::dead_keys::DefinedKey {
                    key: key.as_ref().clone(),
                    generated_identifiers: target_identifiers(&config_file.config, key.as_ref()),
                    file_id: translation.file_id,
                    span: key.span.clone(),
                    allow: translation.allow.clone(),
                    arguments: translation.arguments.clone(),
                })
                .collect();
            let policy = usages.dynamic;
            let call_policy = usages.calls;
            let implied: BTreeSet<String> = usages.implied_arguments.iter().cloned().collect();
            let excluded = excluded.clone();
            let (scan, defined_keys) = tokio::task::spawn_blocking(move || {
                crate::dead_keys::scan_config(&defined_keys, &usages, &excluded)
                    .map(|scan| (scan, defined_keys))
            })
            .await?
            .map_err(|source| IoError::new("<usages>", source))?;
            let owner = self.config_owner(config_file).await?;
            for key in scan.unused {
                usage_diagnostics.insert(
                    crate::dead_keys::unused_diagnostic(&key, self.lint_strict()),
                    &owner,
                );
            }
            call_checks.add(
                &Arc::new(crate::dead_keys::call_checks::CallOwner {
                    name: owner.clone(),
                    policy: call_policy,
                    allow: config_file.config.allow.clone(),
                    implied,
                }),
                &defined_keys,
                scan.calls,
            );
            let suppress_dynamic = globetrotter_model::lint::is_allowed(
                &config_file.config.allow,
                globetrotter_model::lint::LintCode::DynamicUsage,
            );
            if !suppress_dynamic {
                for source in scan.dynamic {
                    let file_id = self
                        .diagnostic_printer
                        .add_source_file(&source.path, source.content)
                        .await;
                    for reference in source.references {
                        let denied = policy == crate::config::usages::DynamicUsages::Deny;
                        let diagnostic = Diagnostic::warning_or_error(denied || self.lint_strict())
                            .with_code(globetrotter_model::lint::LintCode::DynamicUsage)
                            .with_message("translation key is constructed dynamically")
                            .with_labels(vec![Label::primary(file_id, reference.span).with_message(if denied {
                                "dynamic usages are denied; inferred prefixes do not count as usages"
                            } else {
                                "review this dynamic usage; a specific literal prefix keeps matching keys alive"
                            })]);
                        usage_diagnostics.insert(diagnostic, &owner);
                    }
                }
            }
        }

        Ok(())
    }

    /// Converts the call findings of all configs into usage diagnostics.
    async fn collect_call_diagnostics(
        &self,
        call_checks: crate::dead_keys::call_checks::CallChecks,
        usage_diagnostics: &mut UsageDiagnostics,
    ) {
        for file in call_checks.finish() {
            let file_id = self
                .diagnostic_printer
                .add_source_file(&file.path, file.content)
                .await;
            for finding in file.findings {
                let mut labels =
                    vec![Label::primary(file_id, finding.span).with_message(finding.label)];
                if let Some((definition_file, definition_span)) = finding.definition {
                    labels.push(
                        Label::secondary(definition_file, definition_span)
                            .with_message("key declared here"),
                    );
                }
                let diagnostic = Diagnostic::warning_or_error(finding.deny || self.lint_strict())
                    .with_code(finding.code)
                    .with_message(finding.message)
                    .with_labels(labels);
                for owner in &finding.owners {
                    usage_diagnostics.insert(diagnostic.clone(), owner);
                }
            }
        }
    }

    /// Lints every configuration's translation files.
    ///
    /// Each config's source roots and dynamic-call policy determine its unused keys.
    /// Static calls are checked against every config that recognizes them, under each
    /// config's call policy.
    /// Caller overrides replace the corresponding config settings.
    /// Identical usage findings on shared sources are grouped with their config names.
    /// The call fails if any warnings or errors were found.
    ///
    /// # Errors
    ///
    /// Returns an error if loading or parsing fails, scanning for usages fails,
    /// or — via [`FailedWithErrors`] — if any lint issues were found.
    pub async fn lint(
        self,
        configs: config::Configs<FileId>,
        params: &LintParams,
    ) -> Result<Self, Error> {
        tracing::trace!(num_configs = configs.len(), "linting");

        let scan_usages = !params.usages.is_empty()
            || configs
                .iter()
                .any(|config| !config.config.usages.roots.is_empty());
        let excluded = if scan_usages {
            output_files(&configs)
        } else {
            BTreeSet::new()
        };

        let mut tally = Tally::default();
        let mut usage_diagnostics = UsageDiagnostics::default();
        let mut call_checks = crate::dead_keys::call_checks::CallChecks::default();
        #[cfg(not(feature = "tree-sitter"))]
        if scan_usages {
            self.diagnostic_printer.emit(&Diagnostic::note().with_message(
                "usage scanning uses text matching because this build lacks the `tree-sitter` feature"
            ).with_notes(vec!["comments, types, and unrelated templates may count as usages; enable `tree-sitter` for syntax-aware scanning".into()])).await?;
        }

        // Create the judge once up front (cheap: no request is made until keys
        // are judged), reusing its HTTP client and verdict cache across configs.
        #[cfg(feature = "llm-judge")]
        let llm_judge = match &params.llm_judge {
            Some(params) => Some(crate::llm_judge::judge(params)?),
            None => None,
        };
        #[cfg(not(feature = "llm-judge"))]
        if params.llm_judge.is_some() {
            tracing::warn!(
                "the LLM judge was requested but this build was compiled without the `llm-judge` feature; skipping"
            );
        }

        for config_file in configs {
            let config_file = Arc::new(config_file);
            let (config_tally, translations) =
                self.lint_config(Arc::clone(&config_file), params).await?;
            tally += config_tally;

            self.collect_usage_diagnostics(
                &config_file,
                &translations,
                params,
                &excluded,
                &mut usage_diagnostics,
                &mut call_checks,
            )
            .await?;

            // Judge findings are emitted as notes and deliberately not tallied:
            // they are a review aid, not a pass/fail signal. They are streamed
            // above the live progress bar as each verdict arrives.
            #[cfg(feature = "llm-judge")]
            if let Some(judge) = llm_judge.as_ref() {
                self.stream_llm_judge(judge, &translations).await?;
            }
        }

        self.collect_call_diagnostics(call_checks, &mut usage_diagnostics)
            .await;
        tally += self.emit_all(&usage_diagnostics.finish()).await?;

        if tally.has_issues() {
            return Err(FailedWithErrors(tally).into());
        }

        Ok(self)
    }
}

fn effective_usages(
    config: &config::ConfigFile<FileId>,
    params: &LintParams,
) -> crate::config::usages::UsageConfig {
    let mut usages = config.config.usages.clone();
    usages.roots = if params.usages.is_empty() {
        usages
            .roots
            .iter()
            .map(|path| resolve_path(config.config_dir.as_deref(), path))
            .collect()
    } else {
        params.usages.clone()
    };
    if let Some(policy) = params.dynamic_usages {
        usages.dynamic = policy;
    }
    if let Some(policy) = params.call_usages {
        usages.calls = policy;
    }
    if let Some(respect_ignore_files) = params.respect_ignore_files {
        usages.respect_ignore_files = respect_ignore_files;
    }
    if let Some(respect_gitignore) = params.respect_gitignore {
        usages.respect_gitignore = respect_gitignore;
    }
    usages
}

#[derive(Default)]
struct UsageDiagnostics {
    findings: BTreeMap<UsageDiagnosticIdentity, OwnedUsageDiagnostic>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct UsageDiagnosticIdentity {
    file_id: FileId,
    start: usize,
    end: usize,
    code: Option<String>,
    severity: Severity,
    message: String,
    label_message: String,
}

struct OwnedUsageDiagnostic {
    diagnostic: Diagnostic<FileId>,
    owners: BTreeSet<String>,
}

impl UsageDiagnostics {
    fn insert(&mut self, diagnostic: Diagnostic<FileId>, owner: &str) {
        let Some(label) = diagnostic.labels.first() else {
            return;
        };
        // Code, severity, and message distinguish different policies and resolved
        // keys even when their source file and span coincide.
        let identity = UsageDiagnosticIdentity {
            file_id: label.file_id,
            start: label.range.start,
            end: label.range.end,
            code: diagnostic.code.clone(),
            severity: diagnostic.severity,
            message: diagnostic.message.clone(),
            label_message: label.message.clone(),
        };
        self.findings
            .entry(identity)
            .or_insert_with(|| OwnedUsageDiagnostic {
                diagnostic,
                owners: BTreeSet::new(),
            })
            .owners
            .insert(owner.to_owned());
    }

    fn finish(self) -> Vec<Diagnostic<FileId>> {
        self.findings
            .into_values()
            .map(|mut finding| {
                finding.diagnostic.notes.push(format!(
                    "configs: {}",
                    finding.owners.into_iter().collect::<Vec<_>>().join(", ")
                ));
                finding.diagnostic
            })
            .collect()
    }
}

/// The generated identifiers for `key` across the config's typed output targets.
#[cfg(feature = "rust")]
fn target_identifiers(config: &config::Config, key: &str) -> Vec<String> {
    let mut identifiers = Vec::new();
    if config.outputs.rust.is_some() {
        identifiers.push(crate::rust::key_to_rust_enum_variant(key));
    }
    identifiers
}

#[cfg(not(feature = "rust"))]
fn target_identifiers(_config: &config::Config, _key: &str) -> Vec<String> {
    Vec::new()
}

fn insert_output_file(files: &mut BTreeSet<PathBuf>, base: Option<&Path>, path: &Path) {
    if let Ok(canonical) = resolve_path(base, path).canonicalize() {
        files.insert(canonical);
    }
}

/// Generated files are excluded without hiding handwritten consumers that share
/// their directory, including explicitly configured usage roots.
fn output_files(configs: &config::Configs<FileId>) -> BTreeSet<PathBuf> {
    let mut dirs = BTreeSet::new();
    for config_file in configs {
        let base = config_file.config_dir.as_deref();
        for output in &config_file.config.outputs.json {
            insert_output_file(&mut dirs, base, output.path.as_ref());
        }

        #[cfg(feature = "typescript")]
        if let Some(output) = &config_file.config.outputs.typescript {
            for interface in &output.interface_type {
                insert_output_file(&mut dirs, base, &interface.path);
            }
        }

        #[cfg(feature = "typst")]
        if let Some(output) = &config_file.config.outputs.typst {
            for path in &output.output_paths {
                insert_output_file(&mut dirs, base, path);
            }
        }

        #[cfg(feature = "rust")]
        if let Some(output) = &config_file.config.outputs.rust {
            for path in &output.output_paths {
                insert_output_file(&mut dirs, base, path);
            }
        }

        #[cfg(feature = "golang")]
        if let Some(output) = &config_file.config.outputs.golang {
            for path in &output.output_paths {
                insert_output_file(&mut dirs, base, path);
            }
        }

        #[cfg(feature = "python")]
        if let Some(output) = &config_file.config.outputs.python {
            for path in &output.output_paths {
                insert_output_file(&mut dirs, base, path);
            }
        }
    }
    dirs
}

/// Resolves all unique translation input paths referenced by `configs`.
///
/// Patterns that match no files push a diagnostic into `diagnostics`. The
/// returned paths are sorted and de-duplicated but not canonicalized.
///
/// # Errors
///
/// Returns an error if an input or exclude pattern is not a valid glob, or if
/// a directory it searches cannot be read.
pub fn resolve_input_files(
    configs: &[config::ConfigFile<FileId>],
    strict: bool,
    diagnostics: &mut Vec<Diagnostic<FileId>>,
) -> Result<Vec<PathBuf>, Error> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for config_file in configs {
        for resolved in Executor::unique_input_paths(
            &config_file.config.inputs,
            config_file.config_dir.as_deref(),
            strict,
            config_file.file_id,
            diagnostics,
        ) {
            let (_input, path) = resolved?;
            paths.push(path);
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use color_eyre::eyre::{self, OptionExt as _};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir(prefix: &str) -> eyre::Result<PathBuf> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);

        let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "globetrotter-{prefix}-{}-{nanos}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(path)
    }

    /// The keys of a parsed file, in order.
    fn keys(file: &ParsedFile) -> Vec<String> {
        file.translations
            .0
            .keys()
            .map(|key| key.as_ref().clone())
            .collect()
    }

    fn source_file(input: config::Input, path: &str, contents: &str) -> SourceFile {
        SourceFile {
            input,
            path: PathBuf::from(path),
            file_id: 0,
            contents: contents.to_string(),
        }
    }

    /// Filename prefixing uses the source file stem without its extension.
    #[test_util::test]
    fn prepend_filename_prefixes_with_file_stem() {
        let input = config::Input::new("translations/a.toml").with_prepend_filename(true);
        let raw_translations = indoc::indoc! {r#"
            [section]
            en = "Hello"
        "#};

        let file = source_file(input, "/base/dialogs/delete-user.toml", raw_translations);
        let parsed = parse_source_file(&file, None, true);

        assert_eq!(keys(&parsed), vec!["delete-user.section".to_string()]);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }

    /// Relative-path prefixing keeps every directory and filename segment.
    #[test_util::test]
    fn prepend_relative_path_prefixes_with_full_path_segments() {
        let input =
            config::Input::new("translations/airtype/**/*.toml").with_prepend_relative_path(true);
        let base_dir = PathBuf::from("/workspace/translations/airtype");
        let path = base_dir.join("dialogs/chat/too-many-files.toml");
        let raw_translations = indoc::indoc! {r#"
            [section]
            en = "Hello"
        "#};

        let file = source_file(input, &path.to_string_lossy(), raw_translations);
        let parsed = parse_source_file(&file, Some(&base_dir), true);

        assert_eq!(
            keys(&parsed),
            vec!["dialogs.chat.too-many-files.section".to_string()]
        );
    }

    /// An explicit prefix works without enabling relative-path prefixing.
    #[test_util::test]
    fn prepend_relative_path_disabled_preserves_existing_behavior() {
        let input = config::Input::new("translations/upload.toml").with_prefix("upload");
        let raw_translations = indoc::indoc! {r#"
            [message]
            en = "Hello"
        "#};

        let file = source_file(input, "/base/upload.toml", raw_translations);
        let parsed = parse_source_file(&file, None, true);

        assert_eq!(keys(&parsed), vec!["upload.message".to_string()]);
    }

    /// A fixed prefix comes after the part taken from the file and before the key.
    #[test_util::test]
    fn prefix_follows_the_file_name_or_relative_path() {
        let raw_translations = indoc::indoc! {r#"
            [checkout]
            en = "Check out"
        "#};
        let input = config::Input::new("shop/cart.toml").with_prefix("app");

        for (input, want) in [
            (
                input.clone().with_prepend_filename(true),
                "cart.app.checkout",
            ),
            (
                input.with_prepend_relative_path(true),
                "shop.cart.app.checkout",
            ),
        ] {
            let file = source_file(input, "/base/shop/cart.toml", raw_translations);
            let parsed = parse_source_file(&file, Some(Path::new("/base")), true);
            assert_eq!(keys(&parsed), vec![want.to_string()]);
        }
    }

    /// A file that does not parse yields its error as a diagnostic instead of
    /// stopping the run, so every file's problems are reported at once.
    #[test_util::test]
    fn parse_errors_become_diagnostics() {
        let input = config::Input::new("translations/broken.toml");
        let file = source_file(input, "/base/broken.toml", "[unterminated");
        let parsed = parse_source_file(&file, None, true);

        assert!(parsed.translations.is_empty());
        assert!(parsed.diagnostics.iter().any(DiagnosticExt::is_error));
    }

    /// A key defined in two files is reported with one label per definition,
    /// not one label per key in those files.
    #[test_util::test]
    fn duplicate_keys_label_only_their_own_definitions() {
        let parse = |file_id: FileId, raw: &str| {
            let mut diagnostics = vec![];
            let translations = model::Translations::from_str(raw, file_id, true, &mut diagnostics)?;
            Ok::<_, model::toml::Error>(ParsedFile {
                file_id,
                translations,
                diagnostics,
            })
        };
        let first = parse(
            1,
            indoc::indoc! {r#"
                [shared]
                en = "one"

                [only-here]
                en = "unique"
            "#},
        )?;
        let second = parse(
            2,
            indoc::indoc! {r#"
                [shared]
                en = "two"
            "#},
        )?;

        let mut diagnostics = vec![];
        let combined = combine_translations(vec![first, second], &mut diagnostics);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "duplicate key `shared`");
        // Both definitions of `shared` are labelled, in both files; the
        // unrelated `only-here` key is not.
        let labelled_files: Vec<FileId> = diagnostics[0]
            .labels
            .iter()
            .map(|label| label.file_id)
            .collect();
        assert_eq!(labelled_files, vec![1, 2]);
        // The merged catalog keeps the first definition with its own location.
        assert_eq!(combined.len(), 2);
        let (_, shared) = combined
            .iter()
            .find(|(key, _)| key.as_ref() == "shared")
            .ok_or_eyre("`shared` was merged")?;
        assert_eq!(shared.file_id, 1);
    }

    /// Exclusion patterns remove matched files without producing diagnostics,
    /// even when an exclusion matches nothing.
    #[test_util::test]
    fn unique_input_paths_respects_exclude_patterns() -> eyre::Result<()> {
        let dir = temp_dir("exclude-patterns")?.canonicalize()?;
        let keep = dir.join("keep.toml");
        let skip = dir.join("skip.toml");
        std::fs::write(
            &keep,
            indoc::indoc! {r#"
                [a]
                en = "Hello"
            "#},
        )?;
        std::fs::write(
            &skip,
            indoc::indoc! {r#"
                [b]
                en = "Bye"
            "#},
        )?;

        let input = config::Input::new(dir.join("*.toml").to_string_lossy().into_owned())
            .with_exclude([
                skip.to_string_lossy().into_owned(),
                dir.join("absent-*.toml").to_string_lossy().into_owned(),
            ]);
        let mut diagnostics = Vec::new();

        let mut resolved: Vec<PathBuf> =
            Executor::unique_input_paths(&[input], None, true, None, &mut diagnostics)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|(_input, path)| path)
                .collect();
        resolved.sort();

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(resolved, vec![keep]);

        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test_util::test]
    fn config_directory_is_not_part_of_the_glob() -> eyre::Result<()> {
        // The CLI passes canonical directories, which have a prefix on Windows.
        let root = temp_dir("literal-config-directory")?.canonicalize()?;
        let base = root.join("client[12]");
        std::fs::create_dir_all(base.join("config"))?;
        std::fs::write(base.join("keep.toml"), "")?;
        std::fs::write(base.join("skip.toml"), "")?;

        // The directory that `client[12]` matches as a glob.
        std::fs::create_dir(root.join("client1"))?;
        std::fs::write(root.join("client1/keep.toml"), "")?;

        let input = config::Input::new("../*.toml").with_exclude(["../skip.toml".to_string()]);
        let mut diagnostics = Vec::new();
        let resolved = Executor::unique_input_paths(
            &[input],
            Some(&base.join("config")),
            true,
            None,
            &mut diagnostics,
        )
        .map_ok(|(_input, path)| path)
        .collect::<Result<Vec<_>, _>>()?;

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(resolved, vec![base.join("keep.toml")]);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    /// An exclusion pattern that is not valid glob syntax is an error, like an
    /// invalid input pattern, rather than being silently ignored.
    #[test_util::test]
    fn invalid_exclude_pattern_is_an_error() -> eyre::Result<()> {
        let dir = temp_dir("invalid-exclude")?;
        std::fs::write(dir.join("a.toml"), "")?;

        let input = config::Input::new(dir.join("*.toml").to_string_lossy().into_owned())
            .with_exclude([dir.join("[unclosed").to_string_lossy().into_owned()]);
        let mut diagnostics = Vec::new();

        let results: Vec<_> =
            Executor::unique_input_paths(&[input], None, true, None, &mut diagnostics).collect();
        assert!(
            results
                .iter()
                .any(|result| matches!(result, Err(Error::Pattern { .. }))),
            "{results:?}"
        );

        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// Canonical config directories have a `\\?\` prefix on Windows.
    #[cfg(windows)]
    #[test_util::test]
    fn canonical_config_directories_resolve_inputs_on_windows() -> eyre::Result<()> {
        let root = temp_dir("canonical-config-directory")?;
        std::fs::write(root.join("keep.toml"), "")?;
        std::fs::write(root.join("skip.toml"), "")?;

        let on_drive = root.canonicalize()?.to_string_lossy().replace(r"\\?\", "");
        let on_share = format!(r"\\localhost\{}", on_drive.replacen(':', "$", 1));
        for directory in [on_drive, on_share].map(PathBuf::from) {
            let canonical = directory.canonicalize()?;
            // Exclusions can use either spelling, and name a drive or share alone.
            for excluded in [&directory, &canonical] {
                let prefix: PathBuf = excluded.components().take(1).collect();
                let exclude = [excluded.join("skip.toml"), prefix]
                    .map(|path| path.to_string_lossy().into_owned());
                let input = config::Input::new("*.toml").with_exclude(exclude);
                let resolved = Executor::unique_input_paths(
                    &[input],
                    Some(&canonical),
                    true,
                    None,
                    &mut vec![],
                )
                .map(|resolved| -> eyre::Result<PathBuf> {
                    let (_input, path) = resolved?;
                    Ok(path.canonicalize()?)
                })
                .collect::<eyre::Result<Vec<_>>>()?;
                assert_eq!(resolved, vec![canonical.join("keep.toml")]);
            }
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    /// A relative path and its absolute form are one file, whose directory does not
    /// have to exist.
    #[test_util::test]
    fn destination_is_absolute() -> eyre::Result<()> {
        let relative = Path::new("missing-directory").join("en.json");
        let absolute = std::env::current_dir()?.join(&relative);
        assert_eq!(
            super::destination(&relative)?,
            super::destination(&absolute)?
        );
        Ok(())
    }

    /// Every enabled backend excludes its generated file without excluding siblings.
    #[test_util::test]
    fn output_files_include_all_generated_files() -> eyre::Result<()> {
        let base = temp_dir("output-dirs")?;

        let json_dir = base.join("generated/json");
        std::fs::create_dir_all(&json_dir)?;
        std::fs::write(json_dir.join("en.json"), "{}")?;

        #[cfg(feature = "typescript")]
        let ts_dir = {
            let dir = base.join("generated/ts");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("translations.d.ts"), "")?;
            dir
        };

        #[cfg(feature = "rust")]
        let rust_dir = {
            let dir = base.join("generated/rust");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("translations.rs"), "")?;
            dir
        };

        #[cfg(feature = "golang")]
        let go_dir = {
            let dir = base.join("generated/go");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("translations.go"), "")?;
            dir
        };

        #[cfg(feature = "python")]
        let py_dir = {
            let dir = base.join("generated/python");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("translations.py"), "")?;
            dir
        };

        #[cfg(feature = "typst")]
        let typst_file = {
            let path = base.join("generated/typst/translations.typ");
            std::fs::create_dir_all(base.join("generated/typst"))?;
            std::fs::write(&path, "")?;
            path
        };

        let outputs = config::Outputs::new()
            .with_json([config::JsonOutputConfig::new("generated/json/en.json")]);

        #[cfg(feature = "typescript")]
        let outputs = outputs.with_typescript(globetrotter_typescript::OutputConfig {
            interface_type: vec![globetrotter_typescript::config::InterfaceTypeOutputConfig {
                path: PathBuf::from("generated/ts/translations.d.ts"),
            }],
        });

        #[cfg(feature = "rust")]
        let outputs = outputs.with_rust(globetrotter_rust::OutputConfig::new([PathBuf::from(
            "generated/rust/translations.rs",
        )]));

        #[cfg(feature = "golang")]
        let outputs = outputs.with_golang(globetrotter_golang::OutputConfig {
            output_paths: vec![PathBuf::from("generated/go/translations.go")],
        });

        #[cfg(feature = "python")]
        let outputs = outputs.with_python(globetrotter_python::OutputConfig {
            output_paths: vec![PathBuf::from("generated/python/translations.py")],
        });

        #[cfg(feature = "typst")]
        let outputs = outputs.with_typst(globetrotter_typst::OutputConfig::new([PathBuf::from(
            "generated/typst/translations.typ",
        )]));

        let configs = vec![config::ConfigFile {
            file_id: None,
            config_dir: Some(base.clone()),
            config: config::Config::new("demo")
                .with_input(config::Input::new("translations/*.toml"))
                .with_outputs(outputs),
        }];

        let dirs = output_files(&configs);

        assert!(dirs.contains(&json_dir.join("en.json").canonicalize()?));

        #[cfg(feature = "typescript")]
        assert!(dirs.contains(&ts_dir.join("translations.d.ts").canonicalize()?));

        #[cfg(feature = "rust")]
        assert!(dirs.contains(&rust_dir.join("translations.rs").canonicalize()?));
        #[cfg(feature = "rust")]
        assert!(!dirs.contains(&rust_dir.canonicalize()?));

        #[cfg(feature = "golang")]
        assert!(dirs.contains(&go_dir.join("translations.go").canonicalize()?));

        #[cfg(feature = "python")]
        assert!(dirs.contains(&py_dir.join("translations.py").canonicalize()?));

        #[cfg(feature = "typst")]
        assert!(dirs.contains(&typst_file.canonicalize()?));

        std::fs::remove_dir_all(base)?;
        Ok(())
    }
}
