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

/// Progress, logs, diagnostics and the final error follow one color choice.
#[test_util::test]
fn all_output_follows_the_color_choice() -> eyre::Result<()> {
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
    let run = |catalog: &str, arguments: &[&str]| -> eyre::Result<Output> {
        std::fs::write(directory.path().join("catalog.toml"), catalog)?;
        Ok(Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .env_remove("CLICOLOR_FORCE")
            .args(["--log", "debug"])
            .args(arguments)
            .output()?)
    };
    let is_colored = |output: &[u8], text: &str| -> eyre::Result<bool> {
        let output = std::str::from_utf8(output)?;
        let line = output
            .lines()
            .find(|line| line.contains(text))
            .ok_or_else(|| eyre::eyre!("no `{text}` in {output}"))?;
        Ok(line.contains('\x1b'))
    };

    // The output is piped, so only an explicit choice turns colors on.
    for (arguments, want) in [
        (&["--color", "always"][..], true),
        (&["--color", "never"], false),
        (&["--color", "auto"], false),
        (&[], false),
    ] {
        let success = run("greeting.en = 'Hello'", arguments)?;
        let failure = run("greeting.en = 1", arguments)?;
        for (output, text) in [
            (&success.stdout, "wrote"),
            (&success.stdout, "DEBUG"),
            (&failure.stderr, "error"),
            (&failure.stderr, "globetrotter failed"),
        ] {
            assert_eq!(is_colored(output, text)?, want, "{arguments:?}: {text}");
        }
    }
    Ok(())
}
