//! The log filter and format that the environment and the options select.

use color_eyre::eyre;
use std::process::{Command, Output};

/// Runs a command that logs a `completed` event at debug level.
fn run(rust_log: &str, arguments: &[&str]) -> eyre::Result<Output> {
    let directory = tempfile::tempdir()?;
    std::fs::write(directory.path().join("catalog.toml"), "")?;
    let output = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .env("RUST_LOG", rust_log)
        .args(["format", "-i", "catalog.toml"])
        .args(arguments)
        .output()?;
    assert!(output.status.success());
    Ok(output)
}

#[test_util::test]
fn rust_log_overrides_the_log_option() -> eyre::Result<()> {
    let quiet = run("error", &["--log", "debug"])?;
    assert_eq!(String::from_utf8(quiet.stdout)?, "");
    assert_eq!(String::from_utf8(quiet.stderr)?, "");

    let verbose = run("globetrotter=debug", &["--log", "error"])?;
    assert!(String::from_utf8(verbose.stdout)?.contains("completed"));
    Ok(())
}

#[test_util::test]
fn empty_rust_log_keeps_the_log_option() -> eyre::Result<()> {
    let result = run("", &["--log", "debug"])?;
    assert_eq!(String::from_utf8(result.stderr)?, "");
    assert!(String::from_utf8(result.stdout)?.contains("completed"));
    Ok(())
}

#[test_util::test]
fn malformed_rust_log_is_reported_and_keeps_the_log_option() -> eyre::Result<()> {
    let result = run("globetrotter=loud", &["--log", "debug"])?;
    assert!(String::from_utf8(result.stderr)?.contains("invalid log filter"));
    assert!(String::from_utf8(result.stdout)?.contains("completed"));
    Ok(())
}

#[test_util::test]
fn json_events_are_objects_without_colors() -> eyre::Result<()> {
    let result = run("debug", &["--log-format", "json", "--color", "always"])?;
    let events = String::from_utf8(result.stdout)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<serde_json::Value>, _>>()?;
    assert!(
        events
            .iter()
            .any(|event| event["fields"]["message"] == "completed"),
        "{events:?}"
    );
    Ok(())
}

/// Piped progress, logs, diagnostics and errors are colored only on request.
#[test_util::test]
fn piped_output_follows_the_color_choice() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    std::fs::write(
        directory.path().join("globetrotter.yaml"),
        indoc::indoc! {"
            version: 1
            config:
              languages: [en]
              inputs: [catalog.toml]
              outputs: { json: out/en.json }
        "},
    )?;
    let run = |catalog: &str, arguments: &[&str]| -> eyre::Result<String> {
        std::fs::write(directory.path().join("catalog.toml"), catalog)?;
        let output = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .env_remove("RUST_LOG")
            .env_remove("LOG_FORMAT")
            .env_remove("GLOBETROTTER_COLOR")
            .env_remove("CLICOLOR_FORCE")
            .args(["--log", "debug"])
            .args(arguments)
            .output()?;
        Ok(String::from_utf8([output.stdout, output.stderr].concat())?)
    };

    for (arguments, colored) in [
        (&["--color", "always"][..], true),
        (&["--color", "never"], false),
        (&["--color", "auto"], false),
        (&[], false),
    ] {
        let success = run("greeting.en = 'Hello'", arguments)?;
        let failure = run("greeting.en = 1", arguments)?;
        // One line each of the progress, the logs, a diagnostic and the error.
        for (output, text) in [
            (&success, "gzipped"),
            (&success, "DEBUG"),
            (&failure, "must be a string"),
            (&failure, "globetrotter failed"),
        ] {
            let line = output
                .lines()
                .find(|line| line.contains(text))
                .ok_or_else(|| eyre::eyre!("no `{text}` in {output}"))?;
            assert_eq!(line.contains('\x1b'), colored, "{arguments:?}: {line:?}");
        }
        if !colored {
            assert!(!success.contains('\x1b'), "{success:?}");
            assert!(!failure.contains('\x1b'), "{failure:?}");
        }
    }
    Ok(())
}
