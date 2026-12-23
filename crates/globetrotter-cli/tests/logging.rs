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
