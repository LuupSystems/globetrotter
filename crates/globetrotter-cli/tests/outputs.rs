//! Files are written only once every output is generated and has its own file.

use color_eyre::eyre;
use std::path::Path;
use std::process::{Command, Output};

const CATALOG: &str = indoc::indoc! {r#"
    [greeting]
    en = "Hello"
    de = "Hallo"
    pt = "Olá"
    pt-BR = "Oi"
"#};

fn generate(root: &Path, config: &str) -> eyre::Result<Output> {
    std::fs::write(root.join("globetrotter.yaml"), config)?;
    std::fs::write(root.join("catalog.toml"), CATALOG)?;
    Ok(Command::new(env!("CARGO_BIN_EXE_globetrotter"))
        .current_dir(root)
        .args(["--color", "never"])
        .output()?)
}

/// A second run leaves a file alone whose contents are the same, and writes the
/// others.
#[test_util::test]
fn unchanged_outputs_are_not_written_again() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let config = indoc::indoc! {r#"
        version: 1
        config:
          languages: [en, de]
          inputs: [catalog.toml]
          outputs: { json: "{{language}}.json" }
    "#};
    generate(directory.path(), config)?;
    let en = directory.path().join("en.json");
    let modified = en.metadata()?.modified()?;
    std::fs::write(directory.path().join("de.json"), "old")?;

    let stdout = String::from_utf8(generate(directory.path(), config)?.stdout)?;
    assert!(stdout.contains("unchanged en.json"), "{stdout}");
    assert!(stdout.contains("wrote de.json"), "{stdout}");
    assert_eq!(en.metadata()?.modified()?, modified);
    Ok(())
}

/// A language with a region has the same name in the config, the catalog and the outputs.
#[test_util::test]
fn regional_languages_name_their_outputs() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let config = indoc::indoc! {r#"
        version: 1
        config:
          languages: [pt, pt-BR]
          inputs: [catalog.toml]
          outputs: { json: "{{language}}.json" }
    "#};
    let output = generate(directory.path(), config)?;
    assert!(output.status.success(), "{output:?}");
    for (language, text) in [("pt", "Olá"), ("pt-BR", "Oi")] {
        let json = directory.path().join(format!("{language}.json"));
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(json)?)?;
        assert_eq!(json["language"], language);
        assert_eq!(json["translations"]["greeting"]["literal"], text);
    }
    Ok(())
}

/// Two outputs with one file are an error that names both, and neither is
/// written.
#[test_util::test]
fn outputs_cannot_share_a_file() -> eyre::Result<()> {
    for (config, first, second) in [
        // Every language needs its own JSON file.
        (
            indoc::indoc! {r"
                version: 1
                config:
                  languages: [en, de]
                  inputs: [catalog.toml]
                  outputs: { json: out/all.json }
            "},
            "`en` of config",
            "`de` of config",
        ),
        // A language and a target.
        #[cfg(feature = "rust")]
        (
            indoc::indoc! {r"
                version: 1
                config:
                  languages: [en]
                  inputs: [catalog.toml]
                  outputs: { json: out/translations, rust: ./out/translations }
            "},
            "`en` of config",
            "`rust` of config",
        ),
        // Different configs, during a dry run too.
        (
            indoc::indoc! {r#"
                version: 1
                configs:
                  web:
                    languages: [en]
                    dry_run: true
                    inputs: [catalog.toml]
                    outputs: { json: "out/{{language}}.json" }
                  api:
                    languages: [en]
                    dry_run: true
                    inputs: [catalog.toml]
                    outputs: { json: out/en.json }
            "#},
            "`en` of web",
            "`en` of api",
        ),
    ] {
        let directory = tempfile::tempdir()?;
        let result = generate(directory.path(), config)?;
        let stderr = String::from_utf8(result.stderr)?;
        assert!(!result.status.success(), "{config}");
        assert!(stderr.contains("is the output file of both"), "{stderr}");
        assert!(stderr.contains(first), "{stderr}");
        assert!(stderr.contains(second), "{stderr}");
        assert!(!directory.path().join("out").exists(), "{config}");
    }
    Ok(())
}

/// A symlinked directory does not hide that two outputs have the same file.
#[cfg(unix)]
#[test_util::test]
fn symlinked_directories_are_the_same_file() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path();
    std::fs::create_dir(root.join("shared"))?;
    std::os::unix::fs::symlink(root.join("shared"), root.join("link"))?;

    let result = generate(
        root,
        indoc::indoc! {r"
            version: 1
            config:
              languages: [en]
              inputs: [catalog.toml]
              outputs: { json: [shared/new/en.json, link/new/en.json] }
        "},
    )?;
    let stderr = String::from_utf8(result.stderr)?;
    assert!(!result.status.success());
    assert!(stderr.contains("is the output file of both"), "{stderr}");
    Ok(())
}

/// A placeholder that does not exist is an error rather than an empty name.
#[test_util::test]
fn unknown_path_placeholders_are_errors() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let result = generate(
        directory.path(),
        indoc::indoc! {r#"
            version: 1
            config:
              languages: [en]
              inputs: [catalog.toml]
              outputs: { json: "out/{{lang}}.json" }
        "#},
    )?;
    let stderr = String::from_utf8(result.stderr)?;
    assert!(!result.status.success());
    assert!(stderr.contains("out/{{lang}}.json"), "{stderr}");
    assert!(!directory.path().join("out").exists());
    Ok(())
}

/// One output that cannot be generated keeps every other one from being
/// written, in its own config and in the ones before it.
#[cfg(feature = "rust")]
#[test_util::test]
fn nothing_is_written_unless_everything_is_generated() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path();
    let existing = root.join("out").join("web_en.json");
    std::fs::create_dir(root.join("out"))?;
    std::fs::write(&existing, "previous")?;
    // Both keys have the Rust variant name `SignIn`.
    std::fs::write(
        root.join("ambiguous.toml"),
        indoc::indoc! {r#"
            [sign.in]
            en = "Sign in"

            [sign-in]
            en = "Sign in"
        "#},
    )?;
    let result = generate(
        root,
        indoc::indoc! {r#"
            version: 1
            configs:
              web:
                languages: [en]
                inputs: [catalog.toml]
                outputs: { json: "out/web_{{language}}.json" }
              api:
                languages: [en]
                inputs: [ambiguous.toml]
                outputs: { json: "out/api_{{language}}.json", rust: out/api.rs }
        "#},
    )?;
    let stderr = String::from_utf8(result.stderr)?;
    assert!(!result.status.success());
    assert!(stderr.contains("SignIn"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&existing)?, "previous");
    assert_eq!(std::fs::read_dir(root.join("out"))?.count(), 1);
    Ok(())
}

/// A language that is listed twice is generated once.
#[test_util::test]
fn repeated_languages_are_one_output() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = directory.path();
    let result = generate(
        root,
        indoc::indoc! {r#"
            version: 1
            config:
              languages: [en, de, en]
              inputs: [catalog.toml]
              outputs: { json: "out/{{language}}.json", typst: out/t.typ }
        "#},
    )?;
    let stdout = String::from_utf8(result.stdout)?;
    assert!(result.status.success(), "{stdout}");
    let english = Path::new("out").join("en.json").display().to_string();
    assert_eq!(stdout.matches(&english).count(), 1, "{stdout}");
    let typst = std::fs::read_to_string(root.join("out/t.typ"))?;
    assert!(
        typst.contains(r#"#let languages = ("en", "de")"#),
        "{typst}"
    );
    assert_eq!(typst.matches(r#""en": ("#).count(), 1, "{typst}");
    Ok(())
}

/// Keys keep the order of the inputs, however long each file takes to read.
#[test_util::test]
fn keys_keep_the_order_of_the_inputs() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;

    // The first file is far larger, so it is read last.
    let text = "slow ".repeat(1_000_000);
    std::fs::write(
        directory.path().join("large.toml"),
        format!("[large]\nen = \"{text}\"\n"),
    )?;
    let result = generate(
        directory.path(),
        indoc::indoc! {r"
            version: 1
            config:
              languages: [en]
              inputs: [large.toml, catalog.toml]
              outputs: { json: out.json }
        "},
    )?;
    assert!(result.status.success(), "{result:?}");

    let output = std::fs::read_to_string(directory.path().join("out.json"))?;
    let keys: Vec<_> = output
        .lines()
        .filter_map(|line| line.strip_suffix(": {"))
        .map(str::trim)
        .collect();
    assert_eq!(keys, [r#""translations""#, r#""large""#, r#""greeting""#]);
    Ok(())
}

/// Generating nothing is not a success: without a config, with a file that only
/// `lint` and `format` take, or when the exclusions leave no input.
#[test_util::test]
fn generating_from_nothing_is_an_error() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_globetrotter"))
            .current_dir(directory.path())
            .args(["--color", "never"])
            .args(arguments)
            .output()
    };

    let result = run(&[])?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(
        stderr.contains(".globetrotter.yaml or globetrotter.yaml"),
        "{stderr}"
    );

    let result = run(&["-i", "catalog.toml"])?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(stderr.contains("unexpected argument '-i'"), "{stderr}");

    let result = generate(
        directory.path(),
        indoc::indoc! {r"
            version: 1
            config:
              languages: [en]
              inputs: [{ path: catalog.toml, exclude: '*.toml' }]
              outputs: { json: out.json }
        "},
    )?;
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr)?;
    assert!(stderr.contains("`exclude` removes every file"), "{stderr}");
    assert!(!directory.path().join("out.json").exists());
    Ok(())
}
