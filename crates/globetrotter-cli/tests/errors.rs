//! How the command line tool reports an error.

use color_eyre::eyre;
use std::process::Command;

/// Returns the lines that a run prints for a config that does not exist.
fn error(variables: &[(&str, &str)]) -> eyre::Result<Vec<String>> {
    let directory = tempfile::tempdir()?;
    let output = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory.path())
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .envs(variables.iter().copied())
        .args(["--color", "never", "-c", "missing.yaml"])
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr)?;
    Ok(stderr.lines().map(|line| line.trim().to_owned()).collect())
}

#[test_util::test]
fn an_error_is_its_message_and_causes() -> eyre::Result<()> {
    for variables in [&[][..], &[("RUST_BACKTRACE", "0")]] {
        let lines = error(variables)?;
        let [title, message, cause] = lines.as_slice() else {
            eyre::bail!("expected the message and its cause: {lines:?}");
        };
        assert_eq!(title, "Error:");
        assert_eq!(message, r#"0: failed to open: "missing.yaml""#);
        // The text of the cause depends on the platform.
        assert!(cause.starts_with("1: "), "{cause}");
    }
    Ok(())
}

#[test_util::test]
fn a_backtrace_comes_with_the_place_of_the_error() -> eyre::Result<()> {
    for variable in ["RUST_BACKTRACE", "RUST_LIB_BACKTRACE"] {
        let lines = error(&[(variable, "1")])?;
        assert!(lines.iter().any(|line| line == "Location:"), "{lines:?}");
        assert!(
            lines.iter().any(|line| line.contains("BACKTRACE")),
            "{lines:?}"
        );
    }
    Ok(())
}
