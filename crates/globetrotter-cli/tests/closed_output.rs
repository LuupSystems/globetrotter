//! Commands finish their work when nothing reads their output, as in
//! `globetrotter 2>&1 | head`.

use color_eyre::eyre;
use std::process::{Command, Stdio};

/// The write end of a pipe whose reader is gone.
fn closed_pipe() -> eyre::Result<std::io::PipeWriter> {
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    Ok(writer)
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

    let globetrotter = |arguments: &[&str]| -> eyre::Result<Command> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_globetrotter"));
        command
            .current_dir(root)
            .args(arguments)
            .stdout(closed_pipe()?)
            .stderr(closed_pipe()?);
        Ok(command)
    };

    assert!(globetrotter(&[])?.status()?.success());
    assert!(root.join("en.json").exists());
    assert!(root.join("de.json").exists());

    assert!(globetrotter(&["format", "--dry-run"])?.status()?.success());

    // An aborted lint exits with 1 too, so its summary has to show that it finished.
    let lint = globetrotter(&["lint", "--log", "warn"])?
        .env_remove("RUST_LOG")
        .stdout(Stdio::piped())
        .output()?;
    assert_eq!(lint.status.code(), Some(1));
    let stdout = String::from_utf8(lint.stdout)?;
    assert!(stdout.contains("found 1 warning"), "{stdout}");
    Ok(())
}
