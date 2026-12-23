//! `RUST_LOG` sets the log filter and wins over `--log`.

use color_eyre::eyre;
use std::process::{Command, Output};

/// Runs a command that logs a `completed` event at debug level.
fn run(rust_log: &str, log_option: &str) -> eyre::Result<Output> {
    let directory = tempfile::tempdir()?;
    std::fs::write(directory.path().join("catalog.toml"), "")?;
    let output = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .env("RUST_LOG", rust_log)
        .args(["format", "--color", "never", "-i", "catalog.toml"])
        .args(["--log", log_option])
        .output()?;
    assert!(output.status.success());
    Ok(output)
}

#[test_util::test]
fn rust_log_overrides_the_log_option() -> eyre::Result<()> {
    let quiet = run("error", "debug")?;
    assert_eq!(String::from_utf8(quiet.stdout)?, "");
    assert_eq!(String::from_utf8(quiet.stderr)?, "");

    let verbose = run("globetrotter=debug", "error")?;
    assert!(String::from_utf8(verbose.stdout)?.contains("completed"));
    Ok(())
}

#[test_util::test]
fn empty_rust_log_keeps_the_log_option() -> eyre::Result<()> {
    let result = run("", "debug")?;
    assert_eq!(String::from_utf8(result.stderr)?, "");
    assert!(String::from_utf8(result.stdout)?.contains("completed"));
    Ok(())
}

#[test_util::test]
fn malformed_rust_log_is_reported_and_keeps_the_log_option() -> eyre::Result<()> {
    let result = run("globetrotter=loud", "debug")?;
    assert!(String::from_utf8(result.stderr)?.contains("invalid log filter"));
    assert!(String::from_utf8(result.stdout)?.contains("completed"));
    Ok(())
}
