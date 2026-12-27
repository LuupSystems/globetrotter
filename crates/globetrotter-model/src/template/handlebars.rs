//! Handlebars analysis, walking the `handlebars` crate's own syntax tree.
//!
//! A name is resolved the way Handlebars.js looks it up when it renders the template: in a
//! block parameter, or in the context of the block that the name is in.
//! Where the arguments or a helper of the application decide which context that is, the name
//! keeps every value that it may refer to.
//!
//! Values are classified by where they appear: parameters of a conditional
//! block select a wording, those of an expression reach the output.

use super::{Analysis, CompileError, Origin, Reference, Role, Value};
use crate::{ArgumentType, Arguments};
use handlebars::template::{BlockParam, HelperTemplate, Parameter, Template, TemplateElement};
use handlebars::{Path, PathSeg};

/// Analyzes a Handlebars `source` of a key that declares `arguments`.
///
/// The error carries only the parser's reason, not its multi-line rendering
/// with a source excerpt, since a diagnostic already shows the source.
pub(super) fn analyze(source: &str, arguments: &Arguments) -> Result<Analysis, CompileError> {
    let template = Template::compile(source).map_err(|error| CompileError {
        message: error.reason().to_string(),
    })?;
    let mut walk = Walk {
        declared: arguments,
        analysis: Analysis::default(),
        scopes: vec![Scope {
            values: origin(Origin::Arguments),
            may_keep_context: false,
        }],
        locals: Vec::new(),
    };
    walk.elements(&template.elements);
    Ok(walk.analysis)
}

/// Block helpers whose parameters select a wording instead of reaching the
/// output: `if`, `unless`, and the comparison helpers in block form.
const CONDITION_HELPERS: &[&str] = &[
    "if", "unless", "eq", "ne", "gt", "gte", "lt", "lte", "and", "or", "not",
];

/// Block helpers that render their body once per item or for one value, whose
/// fields are what a plain path in that body names.
const ITEM_HELPERS: &[&str] = &["each", "with"];

/// The body of a block, which is rendered with a context whose fields its plain names are.
struct Scope {
    /// The values that the context may be.
    values: Vec<Value>,
    /// Whether the body may be rendered with the context around it instead.
    /// The scope is then no level that `../` leaves.
    may_keep_context: bool,
}

/// A block parameter (`as |x|`).
struct Local {
    name: String,
    values: Vec<Value>,
}

struct Walk<'a> {
    /// The arguments that the key declares.
    declared: &'a Arguments,
    analysis: Analysis,
    /// The scopes around, innermost last, starting with the arguments of the key.
    scopes: Vec<Scope>,
    /// Block parameters in reach, innermost last, which shadow outer names.
    locals: Vec<Local>,
}

impl Walk<'_> {
    fn elements(&mut self, elements: &[TemplateElement]) {
        for element in elements {
            match element {
                TemplateElement::Expression(helper) | TemplateElement::HtmlExpression(helper) => {
                    self.record(self.values(&helper.name), Role::Interpolated);
                    self.parameters(helper, Role::Formatted);
                }
                TemplateElement::HelperBlock(helper) => self.block(helper),
                _ => {}
            }
        }
    }

    /// Records the parameters of a block, then walks its branches.
    fn block(&mut self, helper: &HelperTemplate) {
        let scope = self.scope(helper);
        let item = scope
            .as_ref()
            .map_or_else(|| origin(Origin::Unknown), |scope| scope.values.clone());
        let (first, second) = match &helper.block_param {
            Some(BlockParam::Single(first)) => (Some(first), None),
            Some(BlockParam::Pair((first, second))) => (Some(first), Some(second)),
            _ => (None, None),
        };
        let (outer_scopes, outer_locals) = (self.scopes.len(), self.locals.len());
        // The second one is the index or key of the item, which no argument holds.
        for (parameter, values) in [(first, item), (second, origin(Origin::Unknown))] {
            if let Some(Parameter::Name(name)) = parameter {
                self.locals.push(Local {
                    name: name.clone(),
                    values,
                });
            }
        }
        self.scopes.extend(scope);
        if let Some(template) = &helper.template {
            self.elements(&template.elements);
        }
        self.scopes.truncate(outer_scopes);
        self.locals.truncate(outer_locals);

        // The `{{else}}` branch is rendered with the context around the block.
        if let Some(template) = &helper.inverse {
            self.elements(&template.elements);
        }
    }

    /// Records the parameters of a block and returns the scope of its body, if the block may
    /// render it with another context than the one around it.
    fn scope(&mut self, helper: &HelperTemplate) -> Option<Scope> {
        let Parameter::Name(name) = &helper.name else {
            return None;
        };
        if CONDITION_HELPERS.contains(&name.as_str()) {
            if branches_identical(helper) {
                self.analysis.dead_conditions.push(block_text(helper));
            }
            self.parameters(helper, Role::Control);
            return None;
        }
        if ITEM_HELPERS.contains(&name.as_str()) {
            let (values, role) = match helper.params.first() {
                Some(value @ Parameter::Path(_)) => (self.values(value), Role::Control),
                // The result of a helper is unknown, but made of what the helper is given.
                _ => (origin(Origin::Unknown), Role::Passed),
            };
            self.parameters(helper, role);
            return Some(Scope {
                values,
                may_keep_context: false,
            });
        }

        // A section such as `{{#items}}` is named after an argument of the key.
        // Handlebars renders its body with the value, or with each item of a list, but with the
        // context around it if the value is `true`.
        // That is all that a boolean can be, and of the other types only `any` allows it.
        let values = self.named(name);
        if let [value] = values.as_slice()
            && let (Origin::Arguments, [argument]) = (value.origin, value.names.as_slice())
            && helper.params.is_empty()
            && helper.hash.is_empty()
        {
            // A helper that is given nothing, such as `{{#bold}}`, has no other context to render
            // the body with.
            let kind = self.declared.get(argument)?;
            self.record(values.clone(), Role::Control);
            return (*kind != ArgumentType::Boolean).then_some(Scope {
                values,
                may_keep_context: *kind == ArgumentType::Any,
            });
        }

        // Any other block calls a helper of the application, which renders the body with a
        // context of its choice.
        self.parameters(helper, Role::Passed);
        Some(Scope {
            values: origin(Origin::Unknown),
            may_keep_context: true,
        })
    }

    /// Records the values that a helper is given, those in subexpressions included.
    fn parameters(&mut self, helper: &HelperTemplate, role: Role) {
        for parameter in helper.params.iter().chain(helper.hash.values()) {
            if let Parameter::Subexpression(subexpression) = parameter
                && let TemplateElement::Expression(helper) = subexpression.element.as_ref()
            {
                self.record(self.values(&helper.name), role);
                self.parameters(helper, role);
            } else {
                self.record(self.values(parameter), role);
            }
        }
    }

    fn record(&mut self, values: Vec<Value>, role: Role) {
        if !values.is_empty() {
            self.analysis.references.insert(Reference { role, values });
        }
    }

    /// The values that a parameter may refer to.
    /// There are none for what is no value of the key, such as a literal or `@index`.
    fn values(&self, parameter: &Parameter) -> Vec<Value> {
        let (segments, raw) = match parameter {
            Parameter::Path(Path::Relative((segments, raw))) => (segments, raw),
            Parameter::Path(Path::Local((_, _, raw))) if raw == "@root" => {
                return origin(Origin::Arguments);
            }
            _ => return Vec::new(),
        };
        // The segments before the first name are `@root` or one per `../`.
        let levels = segments
            .iter()
            .take_while(|segment| matches!(segment, PathSeg::Ruled(_)))
            .count();
        let names = segments.iter().filter_map(|segment| match segment {
            PathSeg::Named(name) => Some(name.clone()),
            _ => None,
        });
        let names: Vec<String> = names.collect();

        // Only the first name of a plain path can be a block parameter, which the one in
        // `this.name` is not.
        // The segments leave `this` out, so only the text of the path tells the two apart.
        let is_field = ["this.", "this/", "./"]
            .iter()
            .any(|current| raw.starts_with(current));
        match names.split_first() {
            _ if raw.starts_with("@root") => fields(origin(Origin::Arguments), &names),
            Some((first, rest)) if levels == 0 && !is_field => fields(self.named(first), rest),
            _ => fields(self.contexts(levels), &names),
        }
    }

    /// The values that a plain name may refer to: those of a block parameter, or a field of the
    /// context.
    fn named(&self, name: &str) -> Vec<Value> {
        let local = self.locals.iter().rev().find(|local| local.name == name);
        local.map_or_else(
            || fields(self.contexts(0), &[name.to_string()]),
            |local| local.values.clone(),
        )
    }

    /// The values that may be the context `levels` above the innermost one.
    fn contexts(&self, levels: usize) -> Vec<Value> {
        let mut values = Vec::new();
        // How many levels the scopes further in are, at least and at most.
        let (mut least, mut most) = (0, 0);
        for scope in self.scopes.iter().rev() {
            if (least..=most).contains(&levels) {
                values.extend(scope.values.iter().cloned());
            }
            least += usize::from(!scope.may_keep_context);
            most += 1;
        }
        values
    }
}

/// The values of a context that can only be the value that the names of an `origin` start at.
fn origin(origin: Origin) -> Vec<Value> {
    vec![Value {
        origin,
        names: Vec::new(),
    }]
}

/// The values that `names` lead to from each of `values`.
fn fields(mut values: Vec<Value>, names: &[String]) -> Vec<Value> {
    for value in &mut values {
        for name in names {
            // An index leads to an item of a list, which shares the names of the list.
            // One language can loop over the items that another one writes out.
            let is_item = !value.names.is_empty() && name.parse::<usize>().is_ok();
            if !is_item {
                value.names.push(name.clone());
            }
        }
    }
    values
}

/// Compares the branches by their elements only, since a template's line and
/// column mapping differs between them even when the text is the same.
fn branches_identical(helper: &HelperTemplate) -> bool {
    branch_elements(helper.template.as_ref()) == branch_elements(helper.inverse.as_ref())
}

fn branch_elements(template: Option<&Template>) -> &[TemplateElement] {
    template.map_or(&[], |template| template.elements.as_slice())
}

/// The block's opening tag as written, e.g. `{{#if my_condition}}`.
fn block_text(helper: &HelperTemplate) -> String {
    format!("{{{{#{}}}}}", helper_text(helper))
}

fn helper_text(helper: &HelperTemplate) -> String {
    let mut parts = vec![parameter_text(&helper.name)];
    parts.extend(helper.params.iter().map(parameter_text));
    // Hash entries have no stable order in the AST, so sort them for display.
    let mut hash: Vec<String> = helper
        .hash
        .iter()
        .map(|(key, value)| format!("{key}={}", parameter_text(value)))
        .collect();
    hash.sort_unstable();
    parts.extend(hash);
    parts.join(" ")
}

fn parameter_text(parameter: &Parameter) -> String {
    match parameter {
        Parameter::Name(name) => name.clone(),
        Parameter::Path(Path::Relative((_, raw)) | Path::Local((_, _, raw))) => raw.clone(),
        Parameter::Literal(json) => json.to_string(),
        Parameter::Subexpression(subexpression) => match subexpression.element.as_ref() {
            TemplateElement::Expression(helper)
            | TemplateElement::HtmlExpression(helper)
            | TemplateElement::HelperBlock(helper) => format!("({})", helper_text(helper)),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Analysis, Origin, analyze};
    use crate::{ArgumentType, Arguments};
    use color_eyre::eyre::{self, OptionExt};
    use similar_asserts::assert_eq as sim_assert_eq;

    fn handlebars(source: &str) -> eyre::Result<Analysis> {
        Ok(analyze(source, &Arguments::default())?)
    }

    /// The references of a template whose key declares `items` and `premium`.
    ///
    /// Each one is written as its role and its values, where `this` stands for all arguments
    /// and `?` for a value that the template does not determine.
    fn references(template: &str) -> eyre::Result<Vec<String>> {
        let declared = Arguments::from_iter([
            ("items".to_string(), ArgumentType::Any),
            ("premium".to_string(), ArgumentType::Boolean),
        ]);
        let references = analyze(template, &declared)?.references;
        let references = references.iter().map(|reference| {
            let values = reference.values.iter().map(|value| {
                let start = match value.origin {
                    Origin::Unknown => Some("?"),
                    Origin::Arguments if value.names.is_empty() => Some("this"),
                    Origin::Arguments => None,
                };
                let names = value.names.iter().map(String::as_str);
                start.into_iter().chain(names).collect::<Vec<_>>().join(".")
            });
            let values: Vec<String> = values.collect();
            format!("{:?} {}", reference.role, values.join(" | "))
        });
        Ok(references.collect())
    }

    /// A name refers to the value that Handlebars.js looks it up as, and has the role of the
    /// place it is in.
    #[test_util::test]
    fn names_are_resolved_to_values() -> eyre::Result<()> {
        for (template, want) in [
            (
                "Hello {{name}}, {{uppercase title}}",
                &["Interpolated name", "Formatted title"][..],
            ),
            (
                r#"{{#if formal}}a{{else}}b{{/if}}{{#unless (eq status "open")}}c{{/unless}}"#,
                &["Control formal", "Control status"],
            ),
            (
                "{{#if (account.is_trial)}}Trial{{/if}}",
                &["Control account.is_trial"],
            ),
            // The body of `each` and `with` is rendered with the item.
            (
                "{{#each items}}{{price}} {{this}} {{@index}}{{/each}}",
                &[
                    "Interpolated items",
                    "Interpolated items.price",
                    "Control items",
                ],
            ),
            (
                "{{#each items}}{{this.price}}{{/each}}",
                &["Interpolated items.price", "Control items"],
            ),
            (
                "{{#each items limit=count}}{{./price}}{{/each}}",
                &["Interpolated items.price", "Control count", "Control items"],
            ),
            // All arguments at once
            (
                "{{#with user}}{{signature @root}}{{/with}}",
                &["Formatted this", "Control user"],
            ),
            (
                "{{#each groups}}{{#with ../user}}{{../label}} {{../../name}} {{@root.title}}{{/with}}{{/each}}",
                &[
                    "Interpolated groups.label",
                    "Interpolated name",
                    "Interpolated title",
                    "Control groups",
                    "Control user",
                ],
            ),
            (
                "{{#each items}}{{label}}{{else}}{{name}}{{/each}}",
                &[
                    "Interpolated items.label",
                    "Interpolated name",
                    "Control items",
                ],
            ),
            // A block parameter is the item, hides the name outside and is no field.
            (
                "{{#each items as |price index|}}{{price}} {{index}} {{this.price}}{{/each}}",
                &[
                    "Interpolated items",
                    "Interpolated items.price",
                    "Interpolated ?",
                    "Control items",
                ],
            ),
            (
                "{{#each rows as |row|}}{{row.label}} {{../row}}{{/each}}",
                &[
                    "Interpolated row",
                    "Interpolated rows.label",
                    "Control rows",
                ],
            ),
            (
                "{{#each a as |x|}}{{#each @root.b as |x|}}{{x}}{{/each}}{{/each}}",
                &["Interpolated b", "Control a", "Control b"],
            ),
        ] {
            sim_assert_eq!(have: references(template)?, want: want, "{template}");
        }
        Ok(())
    }

    /// A name keeps every value that it may refer to where the arguments or a helper of the
    /// application decide.
    #[test_util::test]
    fn sections_and_helpers_leave_values_open() -> eyre::Result<()> {
        for (template, want) in [
            // The body of a section is rendered with the item or with the context around.
            (
                "{{#items}}{{price}}{{#each rows}}{{../title}}{{/each}}{{/items}}",
                &[
                    "Interpolated items.price | price",
                    "Interpolated items.title | title",
                    "Control items",
                    "Control items.rows | rows",
                ][..],
            ),
            (
                "{{#items as |item|}}{{item.price}}{{/items}}",
                &["Interpolated items.price", "Control items"],
            ),
            (
                "{{#premium}}{{name}}{{/premium}}",
                &["Interpolated name", "Control premium"],
            ),
            // A block parameter is what a section with its name is about.
            (
                "{{#with items as |row|}}{{#each cells}}{{#row}}{{name}}{{/row}}{{/each}}{{/with}}",
                &[
                    "Interpolated items.name | items.cells.name",
                    "Control items",
                    "Control items.cells",
                ],
            ),
            // What a helper returns or renders its block with is unknown.
            (
                "{{#each (sort items)}}{{price}} {{../title}}{{/each}}",
                &["Interpolated title", "Interpolated ?.price", "Passed items"],
            ),
            (
                "{{#list items as |item|}}{{item.price}} {{title}}{{/list}}",
                &[
                    "Interpolated ?.price",
                    "Interpolated ?.title | title",
                    "Passed items",
                ],
            ),
            ("{{#premium text=title}}a{{/premium}}", &["Passed title"]),
            ("{{#bold}}{{name}}{{/bold}}", &["Interpolated name"]),
            // A block named like a field is a section over it or a helper.
            (
                "{{#each items}}{{#premium}}{{price}}{{/premium}}{{/each}}",
                &["Interpolated ?.price | items.price", "Control items"],
            ),
        ] {
            sim_assert_eq!(have: references(template)?, want: want, "{template}");
        }
        Ok(())
    }

    /// A condition with identical branches, both empty included, is dead;
    /// differing branches are not, and nested blocks are inspected too.
    #[test_util::test]
    fn dead_conditions_have_identical_branches() -> eyre::Result<()> {
        sim_assert_eq!(
            have: handlebars("{{#if my_condition}}{{/if}}Hello")?.dead_conditions,
            want: vec!["{{#if my_condition}}".to_string()]
        );
        sim_assert_eq!(
            have: handlebars("{{#unless a}}same{{else}}same{{/unless}}")?.dead_conditions,
            want: vec!["{{#unless a}}".to_string()]
        );
        sim_assert_eq!(
            have: handlebars(r#"{{#if (eq status "open")}}{{/if}}"#)?.dead_conditions,
            want: vec![r#"{{#if (eq status "open")}}"#.to_string()]
        );
        sim_assert_eq!(
            have: handlebars("{{#each items}}{{#if flag}}{{/if}}{{/each}}")?.dead_conditions,
            want: vec!["{{#if flag}}".to_string()]
        );
        assert_eq!(
            handlebars("{{#if a}}yes{{else}}no{{/if}}")?.dead_conditions,
            Vec::<String>::new()
        );
        assert_eq!(
            handlebars("{{#if a}}yes{{/if}}")?.dead_conditions,
            Vec::<String>::new()
        );
        // An empty loop body is not a condition and is left alone.
        assert_eq!(
            handlebars("{{#each items}}{{/each}}")?.dead_conditions,
            Vec::<String>::new()
        );
        Ok(())
    }

    /// A rejected template reports the parser's one-line reason.
    #[test_util::test]
    fn invalid_template_reports_the_reason() {
        let error = analyze("{{unclosed", &Arguments::default())
            .err()
            .ok_or_eyre("template compiled")?;
        assert!(
            error.message.starts_with("invalid handlebars syntax"),
            "{error}"
        );
        assert!(!error.message.contains('\n'), "{error}");
        assert!(handlebars("{{#each}}").is_err());
    }
}
