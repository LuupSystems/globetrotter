//! Commands finish their work when nothing reads their output, as in
//! `globetrotter 2>&1 | head`.

use color_eyre::eyre;
use std::path::Path;
use std::process::{Command, ExitStatus};

/// Runs the CLI with stdout and stderr on a pipe whose reader is gone.
fn run_unread(directory: &Path, arguments: &[&str]) -> eyre::Result<ExitStatus> {
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(directory)
        .args(arguments)
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .status()?;
    Ok(status)
}

#[test_util::test]
fn commands_finish_without_a_reader() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path();
    std::fs::write(
        root.join("catalog.toml"),
        indoc::indoc! {r#"
            [greeting]
            en = "Hello"
            de = "Hallo"
        "#},
    )?;
    // The missing input makes every command print a warning to stderr.
    std::fs::write(
        root.join("globetrotter.yaml"),
        indoc::indoc! {r#"
            version: 1
            configs:
              app:
                languages: [en, de]
                strict: false
                inputs: [catalog.toml, missing.toml]
                outputs:
                  json: ["./{{language}}.json"]
        "#},
    )?;

    assert_eq!(run_unread(root, &["--dry-run"])?.code(), Some(0));
    assert_eq!(run_unread(root, &["format", "--dry-run"])?.code(), Some(0));

    // Lint still reports the warning through its exit status.
    assert_eq!(run_unread(root, &["lint"])?.code(), Some(1));

    // Generation writes the files of every language.
    assert_eq!(run_unread(root, &[])?.code(), Some(0));
    assert!(root.join("en.json").exists());
    assert!(root.join("de.json").exists());
    Ok(())
}
