//! `RUST_LOG` sets the log filter and wins over `--log`.

use color_eyre::eyre;
use std::process::{Command, Output};

/// Formats an unsorted catalog, which logs one `formatted` event at info level.
fn format_with_rust_log(directive: &str, level: &str) -> eyre::Result<Output> {
    let directory = tempfile::tempdir()?;
    let unsorted = indoc::indoc! {r#"
        [title]
        en = "Title"

        [greeting]
        en = "Hello"
    "#};
    std::fs::write(directory.path().join("catalog.toml"), unsorted)?;
    let output = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .env("RUST_LOG", directive)
        .args(["format", "--color", "never", "-i", "catalog.toml"])
        .args(["--log", level])
        .output()?;
    Ok(output)
}

/// The filter hides or shows events whatever `--log` asks for.
#[test_util::test]
fn rust_log_overrides_the_log_option() -> eyre::Result<()> {
    let quiet = format_with_rust_log("error", "info")?;
    assert!(quiet.status.success());
    assert_eq!(String::from_utf8(quiet.stdout)?, "");
    assert_eq!(String::from_utf8(quiet.stderr)?, "");

    let verbose = format_with_rust_log("globetrotter=info", "error")?;
    assert!(verbose.status.success());
    assert!(String::from_utf8(verbose.stdout)?.contains("formatted"));
    Ok(())
}

/// An empty filter counts as unset, so `--log` still applies.
#[test_util::test]
fn empty_rust_log_keeps_the_log_option() -> eyre::Result<()> {
    let result = format_with_rust_log("", "info")?;
    assert!(result.status.success());
    assert_eq!(String::from_utf8(result.stderr)?, "");
    assert!(String::from_utf8(result.stdout)?.contains("formatted"));
    Ok(())
}

/// A malformed filter is reported, and `--log` applies instead.
#[test_util::test]
fn malformed_rust_log_falls_back_to_the_log_option() -> eyre::Result<()> {
    let result = format_with_rust_log("globetrotter=loud", "info")?;
    assert!(result.status.success());
    assert!(String::from_utf8(result.stderr)?.contains("invalid log filter"));
    assert!(String::from_utf8(result.stdout)?.contains("formatted"));
    Ok(())
}
