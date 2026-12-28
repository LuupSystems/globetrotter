//! How the command line tool reports an error.

use color_eyre::eyre;
use std::process::Command;

/// An error is its message and causes, and `RUST_BACKTRACE` adds where it comes from.
#[test_util::test]
fn errors_show_the_source_location_only_on_request() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_globetrotter"));
    command
        .current_dir(directory.path())
        .env_remove("RUST_BACKTRACE")
        .args(["--color", "never", "-c", "missing.yaml"]);

    let output = command.output()?;
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr)?;
    let lines: Vec<_> = stderr.lines().map(str::trim).collect();
    let [title, message, _cause] = lines.as_slice() else {
        eyre::bail!("expected the message and its cause: {stderr}");
    };
    assert_eq!(*title, "Error:");
    assert_eq!(*message, r#"0: failed to open: "missing.yaml""#);

    let output = command.env("RUST_BACKTRACE", "1").output()?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("main.rs"), "{stderr}");
    Ok(())
}
