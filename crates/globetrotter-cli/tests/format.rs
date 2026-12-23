//! `format` rewrites translation files in place, except in a dry run.

use color_eyre::eyre;
use std::process::Command;

/// A dry run names the file it would format and leaves it as it was.
#[test_util::test]
fn dry_run_leaves_unformatted_files_unchanged() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let catalog = directory.path().join("catalog.toml");
    let unsorted = indoc::indoc! {r#"
        [title]
        en = "Title"

        [greeting]
        en = "Hello"
    "#};
    std::fs::write(&catalog, unsorted)?;
    let format = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .args(["format", "--color", "never", "-i", "catalog.toml"])
            .args(arguments)
            .output()
    };

    // The file is named on stdout, which no log level hides.
    let result = format(&["--dry-run", "--log", "error"])?;
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout)?;
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("would format ") && line.ends_with("catalog.toml")),
        "{stdout}"
    );
    assert_eq!(std::fs::read_to_string(&catalog)?, unsorted);

    // The same file is rewritten without the flag, so the dry run had work to skip.
    assert!(format(&[])?.status.success());
    assert_ne!(std::fs::read_to_string(&catalog)?, unsorted);
    Ok(())
}
