//! `format` rewrites translation files in place.

use color_eyre::eyre;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A catalog whose sections are not in key order.
const UNSORTED: &str = indoc::indoc! {r#"
    [title]
    en = "Title"

    [greeting]
    en = "Hello"
"#};

/// A dry run names the file it would format and leaves it as it was.
#[test_util::test]
fn dry_run_leaves_unformatted_files_unchanged() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let catalog = directory.path().join("catalog.toml");
    std::fs::write(&catalog, UNSORTED)?;
    let format = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .args(["format", "--color", "never", "-i", "catalog.toml"])
            .args(arguments)
            .output()
    };

    // The file is named on stdout, which no log level hides.
    // Without a config, there is no directory to shorten the path by.
    let result = format(&["--dry-run", "--log", "error"])?;
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout)?;
    let expected = format!("would format {}", catalog.canonicalize()?.display());
    assert!(stdout.lines().any(|line| line == expected), "{stdout}");
    assert_eq!(std::fs::read_to_string(&catalog)?, UNSORTED);

    // The same file is rewritten without the flag, so the dry run had work to skip.
    assert!(format(&[])?.status.success());
    assert_ne!(std::fs::read_to_string(&catalog)?, UNSORTED);
    Ok(())
}

/// Each config entry's `dry_run` covers the files that nothing else selects, and
/// the flag overrides it.
#[test_util::test]
fn config_dry_run_covers_the_files_of_its_entry() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path();
    std::fs::write(
        root.join("globetrotter.yaml"),
        indoc::indoc! {"
            version: 1
            configs:
              app:
                languages: [en]
                inputs: [shared.toml]
              preview:
                languages: [en]
                dry_run: true
                inputs: [preview.toml, shared.toml, explicit.toml]
        "},
    )?;
    for catalog in ["preview.toml", "shared.toml", "explicit.toml"] {
        std::fs::write(root.join(catalog), UNSORTED)?;
    }
    let format = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(root)
            .args(["format", "--color", "never"])
            .args(arguments)
            .output()
    };
    let is_unchanged = |catalog: &str| -> eyre::Result<bool> {
        Ok(std::fs::read_to_string(root.join(catalog))? == UNSORTED)
    };

    let result = format(&["-i", "explicit.toml"])?;
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout)?;
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("would format ") && line.ends_with("preview.toml")),
        "{stdout}"
    );
    assert!(is_unchanged("preview.toml")?);
    assert!(!is_unchanged("shared.toml")?);
    assert!(!is_unchanged("explicit.toml")?);

    assert!(format(&["--dry-run=false"])?.status.success());
    assert!(!is_unchanged("preview.toml")?);
    Ok(())
}

/// Files are named relative to the common directory of the configs, unless the
/// flag or a config that selects them asks for absolute paths.
#[test_util::test]
fn files_are_named_like_generated_outputs() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path().canonicalize()?;
    let catalogs = root.join("catalogs");
    for directory in ["app", "absolute", "catalogs"] {
        std::fs::create_dir(root.join(directory))?;
    }
    std::fs::write(
        root.join("app/globetrotter.yaml"),
        indoc::indoc! {"
            version: 1
            config:
              languages: [en]
              inputs: [../catalogs/app.toml, ../catalogs/shared.toml]
        "},
    )?;
    std::fs::write(
        root.join("absolute/globetrotter.yaml"),
        indoc::indoc! {"
            version: 1
            config:
              languages: [en]
              print_absolute_paths: true
              inputs: [../catalogs/shared.toml]
        "},
    )?;
    for catalog in ["app.toml", "shared.toml"] {
        std::fs::write(catalogs.join(catalog), UNSORTED)?;
    }
    let named = |arguments: &[&str]| -> eyre::Result<Vec<PathBuf>> {
        let result = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(&root)
            .args(["format", "--dry-run", "--color", "never"])
            .args(arguments)
            .output()?;
        assert!(result.status.success());
        Ok(String::from_utf8(result.stdout)?
            .lines()
            .filter_map(|line| line.strip_prefix("would format "))
            .map(PathBuf::from)
            .collect())
    };

    let relative = Path::new("catalogs");
    for [first, second] in [["app", "absolute"], ["absolute", "app"]] {
        let configs = ["--config", first, "--config", second];
        assert_eq!(
            named(&configs)?,
            [relative.join("app.toml"), catalogs.join("shared.toml")]
        );
    }

    let configs = ["--config", "app", "--config", "absolute"];
    assert_eq!(
        named(&[&configs[..], &["--absolute"]].concat())?,
        [catalogs.join("app.toml"), catalogs.join("shared.toml")]
    );
    assert_eq!(
        named(&[&configs[..], &["--absolute=false"]].concat())?,
        [relative.join("app.toml"), relative.join("shared.toml")]
    );
    Ok(())
}

/// `--strict` reports the unmatched patterns of every entry, then fails before
/// any file is rewritten.
#[test_util::test]
fn strict_fails_on_unmatched_patterns() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let catalog = directory.path().join("catalog.toml");
    std::fs::write(&catalog, UNSORTED)?;
    std::fs::write(
        directory.path().join("globetrotter.yaml"),
        indoc::indoc! {r#"
            version: 1
            configs:
              first:
                languages: [en]
                inputs: [catalog.toml, absent-first.toml]
                outputs:
                  json: ["./first-{{language}}.json"]
              second:
                languages: [en]
                inputs: [absent-second.toml]
                outputs:
                  json: ["./second-{{language}}.json"]
        "#},
    )?;
    let format = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .args(["format", "--color", "never"])
            .args(arguments)
            .output()
    };

    let result = format(&["--strict"])?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(
        stderr.contains("absent-first.toml") && stderr.contains("absent-second.toml"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&catalog)?, UNSORTED);

    // Without the flag, the same patterns are warnings.
    assert!(format(&[])?.status.success());
    assert_ne!(std::fs::read_to_string(&catalog)?, UNSORTED);
    Ok(())
}

/// A file that is not valid TOML fails the run before any other is rewritten.
#[test_util::test]
fn invalid_file_fails_before_formatting() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    // Files are formatted in the order of their paths, so the valid one is first.
    let valid = directory.path().join("a.toml");
    std::fs::write(&valid, UNSORTED)?;
    std::fs::write(directory.path().join("b.toml"), "[unclosed")?;

    let result = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .args(["format", "--color", "never", "-i", "a.toml", "-i", "b.toml"])
        .output()?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(stderr.contains("b.toml"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&valid)?, UNSORTED);
    Ok(())
}

/// An invalid input pattern fails the run before any file is rewritten.
#[test_util::test]
fn invalid_input_pattern_fails_before_formatting() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let catalog = directory.path().join("catalog.toml");
    std::fs::write(&catalog, UNSORTED)?;
    std::fs::write(
        directory.path().join("globetrotter.yaml"),
        indoc::indoc! {r#"
            version: 1
            configs:
              app:
                languages: [en]
                inputs: ["catalog.toml", "broken[.toml"]
                outputs:
                  json: ["./{{language}}.json"]
        "#},
    )?;

    let result = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .args(["format", "--color", "never"])
        .output()?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(
        stderr.contains("invalid glob pattern") && stderr.contains("broken[.toml"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&catalog)?, UNSORTED);
    Ok(())
}
