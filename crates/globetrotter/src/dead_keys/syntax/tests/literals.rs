//! Regression tests distinguish interpolation from escaped and verbatim literal text.

use super::super::scan;
use std::path::Path;

#[test_util::test]
fn kotlin_dollar_interpolation_has_a_prefix_and_source_span() {
    for argument in [
        r#""app.$kind""#,
        r#""app.${kind}""#,
        r#""app.$kind.${other}""#,
        r#""""app.$kind""""#,
    ] {
        let source = format!("fun main() {{ t({argument}) }}");
        let references = scan(Path::new("app.kt"), &source, &["t".into()])?;
        assert!(references.literals.is_empty(), "{source}");
        assert_eq!(references.dynamic.len(), 1, "{source}");
        let reference = &references.dynamic[0];
        assert_eq!(reference.prefix.as_deref(), Some("app."), "{source}");
        assert_eq!(
            source.get(reference.span.clone()),
            Some(argument),
            "{source}"
        );
    }
}

#[test_util::test]
fn kotlin_dollar_escapes_and_raw_strings_follow_their_delimiters() {
    let source = indoc::indoc! {r#"
        fun main() {
            t("app.\$kind")
            t("app.$5")
            t("app.$")
        }
    "#};
    let references = scan(Path::new("app.kt"), source, &["t".into()])?;
    assert!(references.dynamic.is_empty());
    assert_eq!(
        references.literals,
        ["app.$kind".into(), "app.$5".into(), "app.$".into()].into(),
    );

    // A raw string's backslash cannot escape the following interpolation.
    let source = r#"fun main() { t("""app.\$kind""") }"#;
    let references = scan(Path::new("app.kt"), source, &["t".into()])?;
    assert!(references.literals.is_empty());
    assert_eq!(references.dynamic.len(), 1);
    assert!(references.dynamic[0].prefix.is_none());
}

#[test_util::test]
fn php_braced_dollar_interpolation_is_dynamic_but_escaped_dollars_are_static() {
    for argument in [r#""app.${kind}""#, r#""app.$kind""#] {
        let source = format!("<?php t({argument});");
        let references = scan(Path::new("app.php"), &source, &["t".into()])?;
        assert!(references.literals.is_empty(), "{source}");
        assert_eq!(references.dynamic.len(), 1, "{source}");
        let reference = &references.dynamic[0];
        assert_eq!(reference.prefix.as_deref(), Some("app."), "{source}");
        assert_eq!(
            source.get(reference.span.clone()),
            Some(argument),
            "{source}"
        );
    }

    let source = indoc::indoc! {r#"
        <?php
        t("app.\${kind}");
        t('app.${kind}');
    "#};
    let references = scan(Path::new("app.php"), source, &["t".into()])?;
    assert!(references.dynamic.is_empty());
    assert_eq!(references.literals, ["app.${kind}".into()].into());
}

/// C++ joins adjacent strings and has raw ones.
/// The text of a macro is read as tokens, so a key counts next to a comment, on a continued
/// line and next to the operators of the preprocessor, and nothing in a comment counts.
#[test_util::test]
fn cpp_strings_and_macros_hold_keys() {
    for source in [
        r#"auto key = u8"app." "live";"#,
        r#"auto key = R"x(app.live)x";"#,
        r#"#define KEY "app.live" // The title"#,
        r#"#define KEY "app." "live""#,
        r#"#define SHOW(name) show(#name, "app.live")"#,
        r##"#define TITLE t(R"#(app.live)#")"##,
        // Neither a separator of digits nor a quote in a character begins a literal.
        r#"#define TITLE(size) show(size, 10'000, '"', "app.live")"#,
        indoc::indoc! {r#"
            #define TITLE(size) \
                show(t("app.live"), size)
        "#},
        indoc::indoc! {r#"
            #define TITLE t("app.live") /* Use t("app.legacy") in the old UI
                until the new one is out. */
        "#},
    ] {
        let references = scan(Path::new("app.hpp"), source, &["t".into()])?;
        assert_eq!(references.literals, ["app.live".into()].into(), "{source}");
        assert_eq!(references.syntax_error, None, "{source}");
    }

    // The parser cannot read a macro that goes on behind a comment, but its tokens are read.
    let source = indoc::indoc! {r#"
        #define TITLE t(/* key */ "app.live")
    "#};
    let references = scan(Path::new("app.hpp"), source, &["t".into()])?;
    assert_eq!(references.literals, ["app.live".into()].into());
}

/// A C++ call has a key if its first argument is a literal, without a macro that adds to it.
/// The text of a macro is no code, so nothing in it is a call.
#[test_util::test]
fn cpp_calls_are_recognized() {
    let functions = ["t".to_owned()];
    for source in [
        r#"auto text = t("app.live");"#,
        r#"auto text = i18n::t("app.live");"#,
        r#"auto text = texts.t("app.live");"#,
        r#"auto text = texts->t("app.live", 3);"#,
        // A test framework's macro is a syntax error to the parser, but what is in it is not.
        r#"TEST_CASE("texts") { CHECK(t("app.live") == "Live"); }"#,
    ] {
        let references = scan(Path::new("app.cpp"), source, &functions)?;
        assert_eq!(references.calls.len(), 1, "{source}");
        assert_eq!(references.calls[0].key, "app.live", "{source}");
        assert_eq!(
            source.get(references.calls[0].span.clone()),
            Some(r#""app.live""#),
            "{source}"
        );
        assert!(references.dynamic.is_empty(), "{source}");
    }

    let source = r#"auto text = t("app." + kind);"#;
    let references = scan(Path::new("app.cpp"), source, &functions)?;
    assert_eq!(references.dynamic.len(), 1);
    assert_eq!(references.dynamic[0].prefix.as_deref(), Some("app."));

    for source in [
        r#"auto text = t("app." SUFFIX);"#,
        r#"auto text = t(PREFIX "live");"#,
        "auto text = t(KEY);",
        r#"#pragma t("app.live")"#,
        r#"#define TEXT t("app.live")"#,
        // `##` makes another name of `t`.
        r#"#define TEXT(prefix) (prefix##t("app.live"))"#,
        r#"#define TEXT(kind) t("app." + kind)"#,
    ] {
        let references = scan(Path::new("app.cpp"), source, &functions)?;
        assert_eq!(references.calls, Vec::new(), "{source}");
        assert!(references.dynamic.is_empty(), "{source}");
    }
}

#[test_util::test]
fn csharp_verbatim_literals_preserve_backslashes_and_decode_doubled_quotes() {
    let source = indoc::indoc! {r#"
        class App {
            void Run() {
                t(@"app.live");
                t(@"app.\name");
                t(@"app.""quoted""");
                t(@"""app.live""");
            }
        }
    "#};
    let references = scan(Path::new("App.cs"), source, &["t".into()])?;
    assert!(references.dynamic.is_empty());
    assert_eq!(
        references.literals,
        [
            "app.live".into(),
            r"app.\name".into(),
            "app.\"quoted\"".into(),
            "\"app.live\"".into(),
        ]
        .into(),
    );
}
