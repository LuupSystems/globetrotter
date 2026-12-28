//! Regression tests distinguish runtime references from non-runtime source text.

use super::*;
use crate::target::Target;

mod calls;
mod lexical;
mod literals;

#[test_util::test]
fn argument_wrappers_and_alternate_literals_are_static() {
    for (name, source) in [
        ("app.ts", "t(<string>\"app.live\");"),
        ("app.py", "t(key=\"app.live\")"),
        ("app.kt", "fun main() { t(key = \"app.live\") }"),
        (
            "App.cs",
            "class App { void Run() { t(key: \"app.live\"); } }",
        ),
        ("app.lua", "t([[app.live]])"),
        ("app.rb", "t(%q{app.live})"),
        ("app.py", "t(\"app.\" \"live\")"),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert_eq!(
            references.literals,
            ["app.live".to_owned()].into(),
            "{name}"
        );
        assert!(references.dynamic.is_empty(), "{name}");
    }
}

/// A default in a slot binding is valid Vue, and the calls next to it and in it count.
#[test_util::test]
fn slot_defaults_are_read() {
    for source in [
        r#"<template><List v-slot="{ item, size = 1 }">{{ t("app.live") }}</List></template>"#,
        r#"<template><List><template #row="{ label = t('app.live') }">{{ label }}</template></List></template>"#,
        r#"<template><List><template v-slot:row="props">{{ t("app.live", props) }}</template></List></template>"#,
    ] {
        let references = scan(Path::new("List.vue"), source, &["t".into()])?;
        assert_eq!(
            references.literals,
            ["app.live".to_owned()].into(),
            "{source}"
        );
        assert_eq!(references.syntax_error, None, "{source}");
    }
}

/// The scan reads on behind syntax that a grammar does not know, in every kind of source,
/// and says where the first such syntax is.
#[test_util::test]
fn syntax_errors_do_not_end_the_scan() {
    for (name, before, error, after) in [
        // Valid re-exports
        (
            "index.ts",
            "",
            r#"export * from "app" with { type: "json" };"#,
            r#"t("app.live");"#,
        ),
        (
            "index.js",
            "",
            r#"export { a } from "app" with { type: "json" };"#,
            r#"t("app.live");"#,
        ),
        (
            "index.ts",
            "export ",
            r#"type * from "app";"#,
            r#"t("app.live");"#,
        ),
        // Broken code
        ("app.py", "a = 1\n", "b = = 2\n", "t('app.live')\n"),
        ("doc.typ", "", "#let a = (1 2)\n", r#"#t("app.live")"#),
        // Embedded code
        (
            "component.vue",
            r#"<template><p :title=""#,
            "a b",
            r#"">{{ t("app.live") }}</p></template>"#,
        ),
        (
            "component.svelte",
            "<p title={",
            "a b",
            "}>{t('app.live')}</p>",
        ),
        ("page.astro", "<p>{", "a b", "}{t('app.live')}</p>"),
        // A script in a language without a parser
        (
            "component.vue",
            "<template>{{ t('app.live') }}</template>",
            r#"<script lang="coffee">a = 1</script>"#,
            "",
        ),
        ("app.html", "<p>", "{{ a + }}", " {{ t('app.live') }}</p>"),
        ("app.html", "<p>{{ t('app.live') }} ", "{{", "</p>"),
        (
            "app.html",
            "<p>",
            "{{ name",
            "</p><p>{{ t('app.live') }}</p>",
        ),
        ("app.html", "@if (", "a b", ") { {{ t('app.live') }} }"),
    ] {
        let source = format!("{before}{error}{after}");
        let references = scan(Path::new(name), &source, &["t".into()])?;
        assert!(
            references.literals.contains("app.live"),
            "{source}: {:?}",
            references.literals
        );
        let expected = before.len()..=before.len() + error.len();
        assert!(
            references
                .syntax_error
                .is_some_and(|offset| expected.contains(&offset)),
            "{source}: {:?} is not in {expected:?}",
            references.syntax_error
        );
    }
}

/// A file is not read completely when it has an error anywhere, also in what the walk skips.
/// The parser reads both sides of a merge conflict as the type arguments of an assertion,
/// so their keys are lost.
#[test_util::test]
fn an_error_in_skipped_code_leaves_a_file_incomplete() {
    let source = indoc::indoc! {r#"
        <<<<<<< HEAD
        t("app.ours");
        =======
        t("app.theirs");
        >>>>>>> topic
        t("app.after");
    "#};
    let references = scan(Path::new("app.ts"), source, &["t".into()])?;
    assert!(references.syntax_error.is_some());
}

/// A call is intact when the walk reads no error in it.
/// The grammar does not know the type of `x`, which changes nothing about the call around it,
/// while an error in the key does.
#[test_util::test]
fn an_error_in_skipped_code_leaves_a_call_intact() {
    for (source, prefixes) in [
        (
            r#"t(`status.${kind}`, { render: (x: import("./x").Config["channels"]) => x })"#,
            vec![Some("status.")],
        ),
        ("t(`status.${}`)", Vec::new()),
    ] {
        let references = scan(Path::new("app.ts"), source, &["t".into()])?;
        let found = references.dynamic.iter();
        let found: Vec<_> = found.map(|dynamic| dynamic.prefix.as_deref()).collect();
        assert_eq!(found, prefixes, "{source}");
    }
}

/// A module path is no key, wherever the parser puts it.
#[test_util::test]
fn module_paths_are_not_literals() {
    for source in [
        r#"import "app";"#,
        r#"import /* for its effects */ "app";"#,
        r#"import { a } from "app";"#,
        r#"export { a } from /* the browser's */ "app";"#,
        r#"export * from "app" with { a: b };"#,
    ] {
        for name in ["index.ts", "index.js"] {
            let references = scan(Path::new(name), source, &[])?;
            assert!(references.literals.is_empty(), "{name}: {source}");
        }
    }
}

/// The parts of a component are read one after the other, but its first error is named.
#[test_util::test]
fn the_first_syntax_error_of_a_file_is_reported() {
    let source = indoc::indoc! {r#"
        <script>
        export * from "./data.json" with { type: "json" };
        </script>
        <template><p
    "#};
    let references = scan(Path::new("component.vue"), source, &[])?;
    assert_eq!(references.syntax_error, source.find("export"));
}

/// A key counts in a call that is broken, but nothing is claimed about the call.
#[test_util::test]
fn calls_with_syntax_errors_are_not_checked() {
    for (name, source) in [
        ("app.ts", r#"t("app.live""#),
        ("app.ts", r#"t("app.live", { name: });"#),
        ("app.ts", r#"t("app." + "app.live" +);"#),
        ("doc.typ", r#"#t("app.live", count: )"#),
        (
            "component.vue",
            r#"<template><p :title="t('app.live', { name: })" /></template>"#,
        ),
        ("app.html", "<p>{{ 'app.live' | t: (x + ) }}</p>"),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(references.literals.contains("app.live"), "{source}");
        assert_eq!(references.calls, Vec::new(), "{source}");
        assert!(references.dynamic.is_empty(), "{source}");
        assert!(references.syntax_error.is_some(), "{source}");
    }
}

#[test_util::test]
fn documentation_and_exports_do_not_hide_live_expression_children() {
    for (name, source) in [
        (
            "app.ts",
            "export type { Key } from 'app.dead'; export const value = t('app.live');",
        ),
        (
            "app.py",
            indoc::indoc! {r#"
            "app.dead" " docs"
            f"{t('app.live')}""#},
        ),
        (
            "app.rs",
            indoc::indoc! {r#"
                #[doc = "app.dead"]
                #[strum(serialize = "app.live")]
                struct Key;"#},
        ),
        (
            "app.ex",
            indoc::indoc! {r#"
            @doc "app.dead"
            t("app.live")"#},
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert_eq!(
            references.literals,
            ["app.live".to_owned()].into(),
            "{name}"
        );
    }
}

#[test_util::test]
fn named_dynamic_arguments_cover_the_entire_computation() {
    let source = "fun main() { t(key = \"app.live\" + suffix) }";
    let references = scan(Path::new("app.kt"), source, &["t".into()])?;
    assert!(references.literals.contains("app.live"));
    assert_eq!(references.dynamic.len(), 1);
    assert_eq!(
        source.get(references.dynamic[0].span.clone()),
        Some("\"app.live\" + suffix")
    );
}

#[test_util::test]
fn concatenation_operators_follow_the_source_language() {
    for (source, prefix) in [
        ("<?php t(\"app.\" . $key);", Some("app.")),
        ("<?php t(\"app.\" <> $key);", None),
    ] {
        let references = scan(Path::new("app.php"), source, &["t".into()])?;
        assert!(references.literals.contains("app."));
        assert_eq!(references.dynamic.len(), usize::from(prefix.is_some()));
        if let Some(reference) = references.dynamic.first() {
            assert_eq!(reference.prefix.as_deref(), prefix);
        }
    }
}

#[test_util::test]
fn framework_expressions_decode_entities_and_use_their_own_grammar() {
    for (name, source, dynamic_text) in [
        (
            "component.vue",
            r#"<template><div v-for="item of items" :title="t(&quot;app.live&quot;)">{{ t(`app.${kind}`) }}</div></template>"#,
            "`app.${kind}`",
        ),
        (
            "component.vue",
            r#"<div :title="t(&#96;app.${kind}&#96;)" :aria-label="t('app.&#108;ive')"/>"#,
            "&#96;app.${kind}&#96;",
        ),
        (
            "component.html",
            r"<div>{{ 'app.live' | translate: params }} {{ `app.${kind}` | translate: { count: 1 } }}</div>",
            "`app.${kind}`",
        ),
        (
            "component.html",
            r#"<div [title]="t(&quot;app.live&quot;)">{{ `app.${kind}` | translate }}</div>"#,
            "`app.${kind}`",
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into(), "translate".into()])?;
        assert_eq!(
            references.literals,
            ["app.live".to_owned()].into(),
            "{name}"
        );
        assert_eq!(references.dynamic.len(), 1, "{name}");
        assert_eq!(
            source.get(references.dynamic[0].span.clone()),
            Some(dynamic_text),
            "{name}"
        );
    }
}

#[test_util::test]
fn exact_literals_count_independently_of_visible_string_construction() {
    let source = indoc::indoc! {r#"
        t("app.fragment" + suffix);
        t(`app.${kind}`);
        t("app.outer" + t("app.nested"));
        t(/* A note about the call. */ "app.literal");
        i18n.t?.("app.optional");
        (t)("app.parenthesized");
        t("app.\u0065scaped");
        t("app.\x68ex");
    "#};
    let references = scan(Path::new("app.ts"), source, &["t".into()])?;
    assert_eq!(references.dynamic.len(), 3);
    assert_eq!(
        references.literals,
        [
            "app.fragment",
            "app.outer",
            "app.nested",
            "app.literal",
            "app.optional",
            "app.parenthesized",
            "app.escaped",
            "app.hex"
        ]
        .map(str::to_owned)
        .into()
    );
}

#[test_util::test]
fn types_and_unrelated_templates_produce_no_references() {
    let source = indoc::indoc! {r#"
        // t("app.comment");
        type Key = `app.${string}`;
        type Literal = "app.type";
        interface Props { label: "app.interface"; }
        const unrelated = `app.${kind}`;
        expect(`app.${kind}`).toBe(result);
        const regex = /app.regex/;
    "#};
    let references = scan(Path::new("app.ts"), source, &["t".into()])?;
    assert!(references.literals.is_empty());
    assert!(references.dynamic.is_empty());
}

#[test_util::test]
fn injected_regions_exclude_data_scripts_css_and_vue_preformatted_content() {
    let source = indoc::indoc! {r#"
        <script type="application/ld+json">{"label": "app.data"}</script>
        <script setup lang="ts">
        type Key = `app.${string}`;
        const value = t("app.script");
        </script>
        <template>
          <div v-pre>{{ t("app.example") }}</div>
          <div :title="t('app.attribute')">{{ t("app.expression") }}</div>
        </template>
        <style lang="scss">.label { content: "app.style"; }</style>
    "#};
    let references = scan(Path::new("component.vue"), source, &["t".into()])?;
    assert_eq!(
        references.literals,
        ["app.script", "app.attribute", "app.expression"]
            .map(str::to_owned)
            .into()
    );
    assert!(references.dynamic.is_empty());
}

#[test_util::test]
fn angular_interpolations_with_surrounding_text_and_pipes_keep_original_spans() {
    let source =
        r"<p>Hello {{ 'app.literal' | translate }} and {{ `app.${kind}` | translate }}!</p>";
    let references = scan(Path::new("component.html"), source, &["translate".into()])?;
    assert!(references.literals.contains("app.literal"));
    assert_eq!(references.dynamic.len(), 1);
    assert_eq!(
        source.get(references.dynamic[0].span.clone()),
        Some("`app.${kind}`")
    );
}

#[test_util::test]
fn configured_callees_control_dynamic_recognition() {
    let source = "i18n.lookup(`app.${kind}`); unrelated.lookup(`app.${kind}`);";
    let references = scan(Path::new("app.ts"), source, &["i18n.lookup".into()])?;
    assert_eq!(references.dynamic.len(), 1);
    assert_eq!(references.dynamic[0].prefix.as_deref(), Some("app."));
}

/// A configured name with type arguments is the last member of a callee like any other name.
#[test_util::test]
fn configured_callees_can_have_type_arguments() {
    for (name, source) in [
        (
            "App.cs",
            r#"class App { void Run() { texts.t<Domain>("app.live"); } }"#,
        ),
        ("app.cpp", r#"auto text = texts->t<Domain>("app.live");"#),
    ] {
        let references = scan(Path::new(name), source, &["t<Domain>".into()])?;
        assert_eq!(references.calls.len(), 1, "{source}");
    }
}

#[test_util::test]
fn backend_interpolated_keys_are_dynamic() {
    for (name, source) in [
        ("app.py", "t(f\"app.{kind}\")"),
        ("app.rb", "t(\"app.#{kind}\")"),
        ("app.php", "<?php t(\"app.$kind\");"),
        ("app.kt", "fun main() { t(\"app.${kind}\") }"),
        ("app.swift", "let value = t(\"app.\\(kind)\")"),
        ("app.dart", "void main() { t(\"app.${kind}\"); }"),
        ("app.ex", "t(\"app.#{kind}\")"),
        ("App.cs", "class App { void Run() { t($\"app.{kind}\"); } }"),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert_eq!(references.dynamic.len(), 1, "{name}");
        assert_eq!(
            references.dynamic[0].prefix.as_deref(),
            Some("app."),
            "{name}"
        );
        assert!(
            references.literals.is_empty(),
            "{name}: {:?}",
            references.literals
        );
    }
}

const SOURCE_FIXTURES: &[(&str, &str)] = &[
    (
        "app.ts",
        include_str!("../../../../../../test-data/usages/app.ts"),
    ),
    (
        "react.tsx",
        include_str!("../../../../../../test-data/usages/react.tsx"),
    ),
    (
        "app.js",
        include_str!("../../../../../../test-data/usages/app.js"),
    ),
    (
        "app.rs",
        include_str!("../../../../../../test-data/usages/app.rs"),
    ),
    (
        "app.go",
        include_str!("../../../../../../test-data/usages/app.go"),
    ),
    (
        "app.py",
        include_str!("../../../../../../test-data/usages/app.py"),
    ),
    (
        "app.rb",
        include_str!("../../../../../../test-data/usages/app.rb"),
    ),
    (
        "app.php",
        include_str!("../../../../../../test-data/usages/app.php"),
    ),
    (
        "App.java",
        include_str!("../../../../../../test-data/usages/App.java"),
    ),
    (
        "app.kt",
        include_str!("../../../../../../test-data/usages/app.kt"),
    ),
    (
        "app.swift",
        include_str!("../../../../../../test-data/usages/app.swift"),
    ),
    (
        "app.dart",
        include_str!("../../../../../../test-data/usages/app.dart"),
    ),
    (
        "app.ex",
        include_str!("../../../../../../test-data/usages/app.ex"),
    ),
    (
        "app.lua",
        include_str!("../../../../../../test-data/usages/app.lua"),
    ),
    (
        "app.zig",
        include_str!("../../../../../../test-data/usages/app.zig"),
    ),
    (
        "App.cs",
        include_str!("../../../../../../test-data/usages/App.cs"),
    ),
    (
        "app.cpp",
        include_str!("../../../../../../test-data/usages/app.cpp"),
    ),
    (
        "app.typ",
        include_str!("../../../../../../test-data/usages/app.typ"),
    ),
    (
        "component.vue",
        include_str!("../../../../../../test-data/usages/component.vue"),
    ),
    (
        "component.svelte",
        include_str!("../../../../../../test-data/usages/component.svelte"),
    ),
    (
        "component.astro",
        include_str!("../../../../../../test-data/usages/component.astro"),
    ),
    (
        "angular.html",
        include_str!("../../../../../../test-data/usages/angular.html"),
    ),
    (
        "page.html",
        include_str!("../../../../../../test-data/usages/page.html"),
    ),
];

#[test_util::test]
fn source_fixtures_keep_runtime_references_and_exclude_comments() {
    for &(name, source) in SOURCE_FIXTURES {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(
            references.literals.contains("app.live"),
            "{name}: {:?}",
            references.literals
        );
        for excluded in ["app.comment", "app.type", "app.style", "app.regex"] {
            assert!(
                !references.literals.contains(excluded),
                "{name}: {excluded}"
            );
        }
        if matches!(
            name,
            "component.vue" | "component.svelte" | "component.astro" | "angular.html"
        ) {
            assert!(
                references.literals.contains("app.attribute"),
                "{name}: {:?}",
                references.literals
            );
            if name != "angular.html" {
                assert!(
                    references.literals.contains("app.template"),
                    "{name}: {:?}",
                    references.literals
                );
            }
        }
        if matches!(
            name,
            "app.ts"
                | "app.js"
                | "react.tsx"
                | "component.vue"
                | "component.svelte"
                | "component.astro"
                | "angular.html"
                | "page.html"
        ) {
            assert_eq!(references.dynamic.len(), 1, "{name}");
            assert_eq!(
                references.dynamic[0].prefix.as_deref(),
                Some("app."),
                "{name}"
            );
            assert_eq!(
                source.get(references.dynamic[0].span.clone()),
                Some("`app.${kind}`"),
                "{name}"
            );
        }
        if matches!(
            name,
            "app.rs"
                | "app.go"
                | "app.py"
                | "app.rb"
                | "app.php"
                | "App.java"
                | "app.kt"
                | "app.swift"
                | "app.dart"
                | "app.ex"
                | "app.lua"
                | "app.zig"
                | "App.cs"
                | "app.cpp"
                | "app.typ"
        ) {
            assert!(
                references.dynamic.is_empty(),
                "{name}: a literal call was classified as dynamic"
            );
            let dynamic_source = source.replace("t(\"app.live\")", "t(key)");
            let dynamic = scan(Path::new(name), &dynamic_source, &["t".into()])?;
            assert!(dynamic.dynamic.is_empty(), "{name}");
        }
        if name == "app.rs" {
            assert!(references.names.contains(&GeneratedName {
                target: Target::Rust,
                name: "AppVariant".to_owned(),
            }));
            assert!(references.literals.contains("app.literal"));
        }
    }
}

/// A call counts by the name of its function, qualified or not, and only for the
/// bindings of its own language.
#[test_util::test]
fn collects_the_called_functions() {
    for (file, source, target, name) in [
        (
            "main.go",
            "package main\nfunc main() { show(translations.InboxTitle()) }\n",
            Target::Golang,
            "InboxTitle",
        ),
        (
            "main.py",
            "show(translations.inbox_title())\n",
            Target::Python,
            "inbox_title",
        ),
        (
            "main.py",
            "message = inbox_title()\n",
            Target::Python,
            "inbox_title",
        ),
        // Java and Kotlin call each other.
        (
            "Main.java",
            "class Main { Object title = Translations.INSTANCE.inboxTitle(); }",
            Target::Kotlin,
            "inboxTitle",
        ),
        (
            "main.kt",
            "val title = Translations.inboxTitle()\n",
            Target::Java,
            "inboxTitle",
        ),
        (
            "Main.cs",
            "var title = Translations.InboxTitle();",
            Target::Csharp,
            "InboxTitle",
        ),
        (
            "main.cpp",
            "int main() { show(translations::inbox_title()); }",
            Target::Cpp,
            "inbox_title",
        ),
        (
            "main.cpp",
            r#"int main() { show(translations::inbox_string("Ada")); }"#,
            Target::Cpp,
            "inbox_string",
        ),
        // C++ functions are also passed on, and used in macros.
        (
            "main.cc",
            "auto title = &translations::inbox_title;",
            Target::Cpp,
            "inbox_title",
        ),
        (
            "main.h",
            "#define TITLE show(translations::inbox_title())\n",
            Target::Cpp,
            "inbox_title",
        ),
        // This looks like the declaration of a function to the parser.
        (
            "main.cpp",
            "int main() { Text title(inbox_title()); }",
            Target::Cpp,
            "inbox_title",
        ),
    ] {
        let names = scan(Path::new(file), source, &[])?.names;
        let called = GeneratedName {
            target,
            name: name.to_owned(),
        };
        assert!(names.contains(&called), "{source}: {names:?}");
    }

    // JavaScript has no generated functions.
    assert!(
        scan(Path::new("main.js"), "inbox_title();", &[])?
            .names
            .is_empty()
    );
}

/// An Angular expression can hold what is markup to HTML, and what follows it is still read.
#[test_util::test]
fn angular_expressions_are_read_before_the_html() {
    for source in [
        "<p>{{ count > 0 ? t('app.live') : '' }}</p>",
        "<p>{{ count < 1 ? t('app.live') : '' }}</p>",
        "<p>{{ user && t('app.live') }}</p>",
        "<p>{{ /[)]/.test(t('app.live')) }}</p>",
        "<p data-example=\"<script>\">{{ t('app.live') }}</p><script></script>",
        r#"<p data-path="C:\">{{ t('app.live') }}</p><i title="> 10"></i>"#,
        "@let label = a < b ? t('app.live') : '';",
        "@if (a<b && t('app.live'); as text) { <p>}</p> }",
        "@if (a) { } @else  if (t('app.live')) { }",
        "@switch (t('app.live')) { @default { } }",
        "@switch (kind) { @case (t('app.live')) { } }",
        "@for (label of [t('app.live')]; track label; let i = $index) { }",
    ] {
        let source = format!("<div>{source}</div><b>{{{{ t('app.after') }}}}</b>");
        let references = scan(Path::new("app.html"), &source, &["t".into()])?;
        let calls = references.calls.iter();
        let calls: Vec<_> = calls
            .map(|call| (call.key.as_str(), source.get(call.span.clone())))
            .collect();
        assert_eq!(
            calls,
            [
                ("app.live", Some("'app.live'")),
                ("app.after", Some("'app.after'"))
            ],
            "{source}"
        );
        assert_eq!(references.syntax_error, None, "{source}");
    }
}

#[test_util::test]
fn text_that_looks_like_angular_holds_no_keys() {
    for source in [
        "<p>Mail me@if.example (t('app.text')) { now }</p>",
        "<p>@if (t('app.text')) is a block</p>",
        "<!-- @if (t('app.text')) { {{ t('app.text') }} } -->",
        r#"<style>a { content: "@if (t('app.text')) {}"; }</style>"#,
        "<SCRIPT\ntype=\"text/x-template\">{{ t('app.text') }}</script >",
    ] {
        let references = scan(Path::new("page.html"), source, &["t".into()])?;
        assert!(references.literals.is_empty(), "{source}");
        assert!(references.calls.is_empty(), "{source}");
        assert_eq!(references.syntax_error, None, "{source}");
    }
}

#[test_util::test]
fn angular_pipes_classify_the_complete_input() {
    for (input, prefix) in [
        ("'app.live' + kind", Some("app.live")),
        ("'app.' + kind", Some("app.")),
        ("'app.live' | uppercase", None),
    ] {
        let source = format!("<p>{{{{ {input} | translate }}}}</p>");
        let references = scan(Path::new("app.html"), &source, &["translate".into()])?;
        assert_eq!(
            references.dynamic.len(),
            usize::from(prefix.is_some()),
            "{input}"
        );
        if let Some(reference) = references.dynamic.first() {
            assert_eq!(reference.prefix.as_deref(), prefix, "{input}");
            assert_eq!(source.get(reference.span.clone()), Some(input));
        }
    }
}

/// An attribute is a string argument to a component, but text in an HTML element.
#[test_util::test]
fn attributes_of_components_are_literals() {
    for (name, source) in [
        (
            "app.vue",
            r#"<template><Button label-key="app.live" /></template>"#,
        ),
        (
            "app.vue",
            r#"<template><i18n-t keypath="app.live">x</i18n-t></template>"#,
        ),
        (
            "app.vue",
            r#"<template><component :is="button" label="app.live" /></template>"#,
        ),
        (
            "app.vue",
            r#"<template><ui.Button label-key="app&#46;live" /></template>"#,
        ),
        (
            "app.vue",
            r#"<template><cartButton label-key="app.live" /></template>"#,
        ),
        ("app.svelte", r#"<Button labelKey="app.live" />"#),
        ("app.svelte", r#"<svelte:self labelKey="app.live" />"#),
        ("app.svelte", r"<ui.Button labelKey=app.live>x</ui.Button>"),
        ("app.astro", r#"<Button labelKey="app.live" />"#),
        (
            "app.html",
            r#"<app-button labelKey="app.live"></app-button>"#,
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(references.literals.contains("app.live"), "{source}");
    }
    for (name, source) in [
        (
            "app.vue",
            r#"<template><h1 title="app.text">x</h1></template>"#,
        ),
        // The value is an expression, which reads the property `text` of `app`.
        (
            "app.vue",
            r#"<template><Button :label="app.text" /></template>"#,
        ),
        ("app.svelte", r#"<h1 title="app.text">x</h1>"#),
        ("app.astro", r#"<h1 title="app.text">x</h1>"#),
        ("app.html", r#"<h1 title="app.text">x</h1>"#),
        (
            "app.html",
            r#"<app-button [label]="app.text"></app-button>"#,
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(!references.literals.contains("app.text"), "{source}");
    }
}

#[test_util::test]
fn framework_attribute_contexts_keep_executable_expressions() {
    for (name, source) in [
        (
            "app.html",
            r#"<p *ngFor="let item of items">{{ t('app.live') }}</p>"#,
        ),
        (
            "app.html",
            r#"<p *ngIf="items$ | async as items">{{ t('app.live') }}</p>"#,
        ),
        (
            "app.html",
            r#"<p (click)="doSomething(); t('app.live')"></p>"#,
        ),
        (
            "app.html",
            r#"<p title="{{ a > b ? t('app.live') : '' }}"></p>"#,
        ),
        ("app.html", r#"<p [title]="t(&quot;app.live&quot;)"></p>"#),
        (
            "component.astro",
            r#"<style define:vars={{ label: t("app.live") }}>.x {color: red}</style>"#,
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(
            references.literals.contains("app.live"),
            "{source}: {:?}",
            references.literals
        );
        assert!(references.dynamic.is_empty(), "{source}");
    }
}

#[test_util::test]
fn framework_expression_contexts_cover_objects_blocks_and_nested_markup() {
    for (name, source) in [
        (
            "component.vue",
            r#"<div :class="{ active, 'is-disabled': disabled }">{{ t('app.live') }}</div>"#,
        ),
        (
            "component.svelte",
            "{#await promise then value}<p>{t('app.live')}</p>{/await}",
        ),
        (
            "component.svelte",
            "{#each rows as { id, name }, i}<p>{t('app.live')}</p>{/each}",
        ),
        (
            "component.svelte",
            "<Comp {...props} label={t('app.live')} />",
        ),
        (
            "component.svelte",
            "<p class={{ cool, lame: !cool }}>{t('app.live')}</p>",
        ),
        (
            "component.astro",
            "{items.map((item) => <li>{t('app.live')}</li>)}",
        ),
        (
            "component.astro",
            "<Comp {...props} label={t('app.live')} />",
        ),
        (
            "component.astro",
            "<script>const el = document.querySelector('#x') as HTMLElement; t('app.live');</script>",
        ),
        ("component.astro", "<p title=`${t('app.live')}`></p>"),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])
            .map_err(|error| std::io::Error::other(format!("{source}: {error}")))?;
        assert!(
            references.literals.contains("app.live"),
            "{source}: {:?}",
            references.literals
        );
        assert!(references.dynamic.is_empty(), "{source}");
    }
}

#[test_util::test]
fn complete_key_alternatives_remain_static() {
    for (name, source, dynamic) in [
        ("app.ts", "t(open ? 'app.live' : 'app.other');", false),
        ("app.ts", "t(['app.live', 'app.other']);", false),
        (
            "app.ts",
            "t(key ?? 'app.live'); t(key || 'app.other');",
            false,
        ),
        (
            "app.rs",
            "fn main() { t(if open { \"app.live\" } else { \"app.other\" }); }",
            false,
        ),
        (
            "app.rs",
            "fn main() { t(match open { true => \"app.live\", false => \"app.other\" }); }",
            false,
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert!(references.literals.contains("app.live"), "{source}");
        assert!(references.literals.contains("app.other"), "{source}");
        assert_eq!(!references.dynamic.is_empty(), dynamic, "{source}");
    }
}

#[test_util::test]
fn php_static_and_nullsafe_calls_apply_dynamic_policy() {
    let source = r#"<?php Lang::get("app.$kind"); $translator?->translate("app.$kind");"#;
    let references = scan(
        Path::new("app.php"),
        source,
        &["get".into(), "translate".into()],
    )?;
    assert_eq!(references.dynamic.len(), 2);
    assert!(
        references
            .dynamic
            .iter()
            .all(|reference| reference.prefix.as_deref() == Some("app."))
    );
}

#[test_util::test]
fn framework_statement_and_binding_contexts_remain_valid() {
    for (name, source) in [
        (
            "component.vue",
            r#"<button @click="doSomething(); t('app.live')" />"#,
        ),
        (
            "component.svelte",
            "{@const label = t('app.live')}<p>{label}</p>",
        ),
        (
            "component.svelte",
            "{#snippet label(value)}<p>{t('app.live')}</p>{/snippet}",
        ),
        (
            "component.svelte",
            "{#await promise}<p>{t('app.live')}</p>{:then value}{value}{:catch error}{error}{/await}",
        ),
        (
            "app.html",
            "@let label = 'app.live' | translate;<p>{{ label }}</p>",
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into(), "translate".into()])
            .map_err(|error| std::io::Error::other(format!("{source}: {error}")))?;
        assert!(
            references.literals.contains("app.live"),
            "{source}: {:?}",
            references.literals
        );
    }
}

#[test_util::test]
fn svelte_each_keys_and_destructuring_defaults_are_runtime_expressions() {
    for source in [
        "{#each rows as row (t('app.live'))}<p>{row}</p>{/each}",
        "{#each rows as {label = t('app.live')}}<p>{label}</p>{/each}",
    ] {
        let references = scan(Path::new("component.svelte"), source, &["t".into()])?;
        assert!(references.literals.contains("app.live"), "{source}");
    }
}

#[test_util::test]
fn backend_conditional_literals_are_finite_choices() {
    for (name, source) in [
        ("app.py", "t('app.live' if open else 'app.other')"),
        (
            "app.kt",
            r#"fun main() { t(if (open) "app.live" else "app.other") }"#,
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        assert_eq!(
            references.literals,
            ["app.live".into(), "app.other".into()].into(),
            "{source}"
        );
        assert!(references.dynamic.is_empty(), "{source}");
    }
}

#[test_util::test]
fn vue_style_bindings_are_scanned_through_the_template_entry_point() {
    let source = indoc::indoc! {r#"
        <style scoped>
        /* content: v-bind('t("app.comment")'); */
        .label {
            content: v-bind('t("app.live")');
            color: "app.style";
        }
        </style>
    "#};
    let references = scan(Path::new("component.vue"), source, &["t".into()])?;
    assert_eq!(references.literals, ["app.live".into()].into());
    assert!(references.dynamic.is_empty());
}

#[test_util::test]
fn angular_pipes_and_member_calls_share_the_usage_policy() {
    for source in [
        "<p>{{ (open ? 'app.live' : 'app.other') | translate }}</p>",
        "<p>{{ (key ?? 'app.live') | translate }}{{ t('app.other') }}</p>",
    ] {
        let references = scan(
            Path::new("app.html"),
            source,
            &["t".into(), "translate".into()],
        )?;
        assert_eq!(
            references.literals,
            ["app.live".into(), "app.other".into()].into(),
            "{source}"
        );
        assert!(references.dynamic.is_empty(), "{source}");
    }
    let source = r#"<p [title]="translate.instant('app.' + kind)">{{ translate.instant('app.' + kind) }}</p>"#;
    let references = scan(Path::new("app.html"), source, &["translate.instant".into()])?;
    assert_eq!(references.dynamic.len(), 2);
    assert!(
        references
            .dynamic
            .iter()
            .all(|reference| reference.prefix.as_deref() == Some("app."))
    );
}

#[test_util::test]
fn astro_comment_only_and_empty_expressions_are_not_usages() {
    let source = indoc::indoc! {r"
        {/* t('app.comment') */}
        {}
        { // t('app.comment')
        }
        <p>{t('app.live')}</p>
    "};
    let references = scan(Path::new("component.astro"), source, &["t".into()])?;
    assert_eq!(references.literals, ["app.live".into()].into());
    assert!(references.dynamic.is_empty());
}

/// Typst calls count in markup and code mode, inside nested expressions and blocks.
#[test_util::test]
fn typst_calls_in_markup_and_code_are_static() {
    let source = indoc::indoc! {r#"
        = Title #t("app.heading")
        #t("app.markup") and #t("app.trailing")[body]
        #let label = t("app.let")
        #{
          let inner = t("app.block")
          if open { t("app.branch") } else { [#t("app.content")] }
        }
        #box(t("app.nested"))
        #t("app.arguments", name: user, count: 2)
        #t("app.outer", body: t("app.inner"))
        #t(count: 2, "app.named-first")
        #t(/* A note about the call. */ "app.commented")
        #i18n.t("app.member")
        #(t)("app.parenthesized")
        #t(("app.grouped"))
        #context t("app.context")
        #show heading: it => t("app.show")
        $ x = #t("app.math") $
        #t("app.\u{65}scaped")
    "#};
    let references = scan(Path::new("doc.typ"), source, &["t".into()])?;
    assert!(references.dynamic.is_empty(), "{:?}", references.literals);
    assert_eq!(
        references.literals,
        [
            "app.heading",
            "app.markup",
            "app.trailing",
            "app.let",
            "app.block",
            "app.branch",
            "app.content",
            "app.nested",
            "app.arguments",
            "app.outer",
            "app.inner",
            "app.named-first",
            "app.commented",
            "app.member",
            "app.parenthesized",
            "app.grouped",
            "app.context",
            "app.show",
            "app.math",
            "app.escaped",
        ]
        .map(str::to_owned)
        .into()
    );
}

/// Markup prose, comments, raw text, math text, and module paths are not Typst code literals.
#[test_util::test]
fn typst_text_comments_raw_and_paths_produce_no_references() {
    let source = indoc::indoc! {r#"
        #import "app.module": t
        #include "app.chapter"
        // #t("app.comment")
        /* #t("app.comment") */
        Prose quotes "app.markup" and mentions t("app.markup") without a hash.
        Inline raw `#t("app.raw")` stays verbatim.
        ```typ
        #t("app.raw")
        ```
        $ "app.math" $
        See @app.reference and <app.label>.
    "#};
    let references = scan(Path::new("doc.typ"), source, &["t".into()])?;
    assert!(references.literals.is_empty(), "{:?}", references.literals);
    assert!(references.dynamic.is_empty());
}

/// Visibly concatenated Typst keys trigger dynamic policy; opaque arguments do not.
#[test_util::test]
fn typst_concatenated_keys_are_dynamic_and_opaque_arguments_are_not() {
    let source = indoc::indoc! {r#"
        #t("app." + kind)
        #t(("app." + kind))
        #t(name: user, "app." + kind)
        #i18n.t("app." + kind, count: 1)
        #let tr(kind) = t("app." + kind)
        #t(prefix + ".title")
        #t(key)
        #t(keys.at(kind))
        #t(..args)
        #t[app.content]
        #other("app." + kind)
    "#};
    let references = scan(Path::new("doc.typ"), source, &["t".into()])?;

    // Five calls construct a key with a known prefix, and one has no literal prefix.
    let spans: Vec<_> = references
        .dynamic
        .iter()
        .map(|reference| {
            (
                source.get(reference.span.clone()),
                reference.prefix.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        spans,
        [
            (Some("\"app.\" + kind"), Some("app.")),
            (Some("\"app.\" + kind"), Some("app.")),
            (Some("\"app.\" + kind"), Some("app.")),
            (Some("\"app.\" + kind"), Some("app.")),
            (Some("\"app.\" + kind"), Some("app.")),
            (Some("prefix + \".title\""), None),
        ]
    );

    // Fragments still count as literal evidence, as in every other language.
    assert_eq!(references.literals, ["app.".into(), ".title".into()].into());
}

/// Dotted Typst function names match the complete member callee.
#[test_util::test]
fn typst_configured_callees_control_dynamic_recognition() {
    let source = r#"#i18n.lookup("app." + kind) #other.lookup("app." + kind)"#;
    let references = scan(Path::new("doc.typ"), source, &["i18n.lookup".into()])?;
    assert_eq!(references.dynamic.len(), 1);
    assert_eq!(references.dynamic[0].prefix.as_deref(), Some("app."));
}

/// Template literals passed to unrelated calls or stored in objects are not translation calls.
#[test_util::test]
fn unrelated_templates_in_objects_and_calls_are_not_dynamic_usages() {
    let source = indoc::indoc! {r#"
        function sourceBase(field: Field, value: string) {
          return safeCreate(CreditContactSourceBaseSchema, {
            field,
            seenBase: safeCreate(CreditSeenSourceBaseSchema, {
              bindingId: `hypofy.contact.${CreditContactSourceBaseField[field].toLowerCase()}`,
              baseToken: `token-${value}`,
            }),
          });
        }
        function echoed(column: "name" | "email", token: string) {
          return { bindingId: `fincrm.contact.${column}`, baseToken: token };
        }
        const exists = ["jpg", "svg"].some(extension =>
          existsSync(`${PUBLIC_DIR}/images/document-examples/${name}.${extension}`)
        );
        card(`submissions.new-modal.step2.purpose.${choice.purpose}`).click();
    "#};
    let references = scan(Path::new("app.vitest.tsx"), source, &["t".into()])?;
    assert!(references.dynamic.is_empty());
    assert_eq!(references.calls, Vec::new());
}

/// The template of an Angular component is read like a file, and its findings point into the
/// script.
#[test_util::test]
fn inline_templates_of_angular_components_are_templates() {
    let source = indoc::indoc! {r#"
        @Component({
          selector: "app-cart",
          template: `
            @if (t("app.block")) { ä {{ "app.pipe" | t }} }
            <p [title]="t('app.bound')">{{ t('app.' + kind) }}</p>
          `,
        })
        export class CartComponent {}
    "#};
    let calls = [
        ("app.block", r#""app.block""#),
        ("app.bound", "'app.bound'"),
        ("app.pipe", r#""app.pipe""#),
    ];
    let escaped = r"@ng.Component({ 'template': '{{ \'app.pipe\' | t }}{{ t(\'app.\' + kind) }}' }) class A {}";
    let vue = format!("<template><p>x</p></template><script lang=\"ts\">{source}</script>");
    for (name, source, calls, dynamic) in [
        ("cart.ts", source, &calls[..], "'app.' + kind"),
        ("cart.js", source, &calls[..], "'app.' + kind"),
        ("cart.vue", vue.as_str(), &calls[..], "'app.' + kind"),
        (
            "cart.ts",
            escaped,
            &[("app.pipe", r"\'app.pipe\'")][..],
            r"\'app.\' + kind",
        ),
    ] {
        let references = scan(Path::new(name), source, &["t".into()])?;
        let slice = |span: &std::ops::Range<usize>| source.get(span.clone()).unwrap_or_default();
        let mut found: Vec<_> = references
            .calls
            .iter()
            .map(|call| (call.key.as_str(), slice(&call.span)))
            .collect();
        found.sort_unstable();
        assert_eq!(found, calls, "{source}");
        let found: Vec<_> = references
            .dynamic
            .iter()
            .map(|usage| slice(&usage.span))
            .collect();
        assert_eq!(found, [dynamic], "{source}");
        assert_eq!(references.syntax_error, None, "{source}");
    }
}

/// Other strings can be anything, so only their string literals count.
#[test_util::test]
fn other_inline_templates_are_only_evidence() {
    for source in [
        // Only Vue has code in the first of these, and only Angular in the second.
        r#"defineComponent({ template: `Items: <li v-for="i in list('app.live')">{{ t("app." + i) }}</li>` })"#,
        r#"story({ template: '@if (t("app.live")) { <p>{{ t("app." + kind) }}</p> }' })"#,
        "createApp({ template: '{{ $t(\"app.live\") }}' })",
        r#"sendMail({ template: '<p>{{ t("app.live") }}</p><script lang="coffee">x</script>' })"#,
        r#"sendMail({ template: '<p>{{ t("app.live") }}</p>{{ t( }}' })"#,
        r#"@Component({ providers: [{ template: '<p>{{ t("app.live") }}</p>' }] }) class A {}"#,
        // The inserted value can be a part of a key.
        r#"@Component({ template: `{{ t("app.live") }}{{ t("app.${section}title") }}{{ t( }}` }) class A {}"#,
        // A backslash joins the lines of a string.
        "createApp({ template: '<p>{{ $t(\"app.\\\r\nlive\") }}</p>' })",
    ] {
        let references = scan(Path::new("app.ts"), source, &["t".into(), "$t".into()])?;
        assert!(references.literals.contains("app.live"), "{source}");
        assert!(!references.literals.contains("app.title"), "{source}");
        assert_eq!(references.calls, Vec::new(), "{source}");
        assert!(references.dynamic.is_empty(), "{source}");
        assert_eq!(references.syntax_error, None, "{source}");
    }
}
