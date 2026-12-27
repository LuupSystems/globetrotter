//! Handlebars analysis, walking the `handlebars` crate's own syntax tree.
//!
//! Names are classified by where they appear: parameters of a conditional
//! block select a wording, everything else reaches the output.

use super::{Analysis, CompileError};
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
        scopes: Vec::new(),
        locals: Vec::new(),
    };
    walk.elements(&template.elements, Role::Substituted);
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

/// What a referenced name is used for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Substituted,
    Condition,
}

/// The value a path refers to, as the names that lead to it from the arguments of the key.
/// The items of a list share the path of the list, so `price` in `{{#each items}}` is
/// `items.price`.
/// What a helper returns or passes to its block counts as the first value that the helper is
/// given, so `(sort items)` has the fields of `items`.
///
/// It is `None` for a value that is no argument or part of one, such as an index or a literal.
type Value = Option<Vec<String>>;

/// The body of a block that is rendered for a value, whose fields the names in it are.
struct Scope {
    value: Value,
    /// Whether a name that the key declares is an argument here, and no field.
    ///
    /// Handlebars renders the body of a section such as `{{#items}}` for each item of a
    /// list, but only once and with the arguments still in reach if the value is `true`.
    is_section: bool,
}

/// A block parameter (`as |x|`).
struct Local {
    name: String,
    value: Value,
}

struct Walk<'a> {
    /// The arguments that the key declares.
    declared: &'a Arguments,
    analysis: Analysis,
    /// The scopes around, innermost last, each a level that `../` leaves.
    scopes: Vec<Scope>,
    /// Block parameters in reach, innermost last, which shadow outer names.
    locals: Vec<Local>,
}

impl Walk<'_> {
    fn elements(&mut self, elements: &[TemplateElement], role: Role) {
        for element in elements {
            match element {
                TemplateElement::Expression(helper) | TemplateElement::HtmlExpression(helper) => {
                    self.parameters(helper, role);
                }
                TemplateElement::HelperBlock(helper) => self.block(helper),
                _ => {}
            }
        }
    }

    /// Records the parameters of a block, then walks its branches.
    /// Branch contents reach the output whichever way the block was selected,
    /// so they are always substituted.
    fn block(&mut self, helper: &HelperTemplate) {
        let is_condition = is_helper(helper, CONDITION_HELPERS);
        if is_condition && branches_identical(helper) {
            self.analysis.dead_conditions.push(block_text(helper));
        }
        let role = if is_condition {
            Role::Condition
        } else {
            Role::Substituted
        };
        self.parameters(helper, role);

        let given = self.first_value(helper);
        let scope = if is_helper(helper, ITEM_HELPERS) {
            Some(Scope {
                value: given.clone(),
                is_section: false,
            })
        } else {
            self.section(helper)
        };
        let (outer_scopes, outer_locals) = (self.scopes.len(), self.locals.len());
        let (first, second) = match &helper.block_param {
            Some(BlockParam::Single(first)) => (Some(first), None),
            Some(BlockParam::Pair((first, second))) => (Some(first), Some(second)),
            _ => (None, None),
        };
        let item = scope.as_ref().map_or(given, |scope| scope.value.clone());
        // The second one is the index or key of the item.
        for (parameter, value) in [(first, item), (second, None)] {
            if let Some(Parameter::Name(name)) = parameter {
                self.locals.push(Local {
                    name: name.clone(),
                    value,
                });
            }
        }
        self.scopes.extend(scope);
        if let Some(template) = &helper.template {
            self.elements(&template.elements, Role::Substituted);
        }
        self.scopes.truncate(outer_scopes);
        self.locals.truncate(outer_locals);

        // The `{{else}}` branch is not rendered for the value.
        if let Some(template) = &helper.inverse {
            self.elements(&template.elements, Role::Substituted);
        }
    }

    /// Records the argument that a section such as `{{#items}}` is named after, and returns
    /// the scope of its body if the argument can be a list or have fields.
    /// A block that is named like no argument calls a helper of the application.
    fn section(&mut self, helper: &HelperTemplate) -> Option<Scope> {
        let Parameter::Name(name) = &helper.name else {
            return None;
        };
        let kind = *self.declared.get(name)?;
        let is_argument = self.scopes.last().is_none_or(|scope| scope.is_section);
        if !is_argument || !helper.params.is_empty() || !helper.hash.is_empty() {
            return None;
        }
        // Whether the section repeats a text or only selects one is up to the value.
        let value = Some(vec![name.clone()]);
        self.record(&value, Role::Condition);
        (kind == ArgumentType::Any).then_some(Scope {
            value,
            is_section: true,
        })
    }

    fn parameters(&mut self, helper: &HelperTemplate, role: Role) {
        let parameters = std::iter::once(&helper.name)
            .chain(&helper.params)
            .chain(helper.hash.values());
        for parameter in parameters {
            if let Parameter::Subexpression(subexpression) = parameter {
                self.elements(std::slice::from_ref(subexpression.element.as_ref()), role);
            } else {
                self.record(&self.value(parameter), role);
            }
        }
    }

    /// Records the use of a value and of those it is a part of.
    fn record(&mut self, value: &Value, role: Role) {
        let Some(names) = value else {
            return;
        };
        self.analysis.arguments.extend(names.first().cloned());
        if role == Role::Substituted {
            let parts = 1..=names.len();
            self.analysis
                .substituted
                .extend(parts.filter_map(|end| Some(names.get(..end)?.join("."))));
        }
    }

    fn first_value(&self, helper: &HelperTemplate) -> Value {
        helper.params.iter().find_map(|value| self.value(value))
    }

    fn value(&self, parameter: &Parameter) -> Value {
        let (segments, raw) = match parameter {
            Parameter::Path(Path::Relative((segments, raw))) => (segments, raw),
            Parameter::Subexpression(subexpression) => {
                return match subexpression.element.as_ref() {
                    TemplateElement::Expression(helper) => self.first_value(helper),
                    _ => None,
                };
            }
            _ => return None,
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
        let first = names.first();

        // Only a name at the very start can be a block parameter, not that in `this.name`.
        let local = first.and_then(|first| {
            let is_start = raw.trim_start_matches('[').starts_with(first.as_str());
            let mut locals = self.locals.iter().rev();
            locals.find(|local| is_start && local.name == *first)
        });
        if let Some(local) = local {
            let mut value = local.value.clone()?;
            value.extend(names.into_iter().skip(1));
            return Some(value);
        }

        let scope = if raw.starts_with("@root") {
            None
        } else {
            self.scopes.iter().rev().nth(levels)
        };
        let is_argument = scope.is_none_or(|scope| {
            scope.is_section && first.is_some_and(|name| self.declared.contains_key(name))
        });
        let mut value = match scope {
            Some(scope) if !is_argument => scope.value.clone()?,
            _ => Vec::new(),
        };
        value.extend(names);
        Some(value)
    }
}

fn is_helper(helper: &HelperTemplate, names: &[&str]) -> bool {
    matches!(&helper.name, Parameter::Name(name) if names.contains(&name.as_str()))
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
    use super::{Analysis, analyze};
    use crate::{ArgumentType, Arguments};
    use color_eyre::eyre::{self, OptionExt};
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::BTreeSet;

    fn handlebars(source: &str) -> eyre::Result<Analysis> {
        Ok(analyze(source, &Arguments::default())?)
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(ToString::to_string).collect()
    }

    /// Interpolations and helper arguments reach the output.
    #[test_util::test]
    fn interpolations_are_substituted() -> eyre::Result<()> {
        sim_assert_eq!(have: handlebars("{{name}}")?.substituted, want: names(&["name"]));
        sim_assert_eq!(have: handlebars("{{uppercase name}}")?.substituted, want: names(&["name"]));
        sim_assert_eq!(
            have: handlebars("Hello {{name}}, you are {{age}} years old.")?.substituted,
            want: names(&["age", "name"])
        );
        sim_assert_eq!(have: handlebars("just text")?, want: Analysis::default());
        Ok(())
    }

    /// Block parameters, `this`, and `@`-variables are not template arguments.
    #[test_util::test]
    fn excludes_block_locals_and_this() -> eyre::Result<()> {
        sim_assert_eq!(
            have: handlebars("{{#each items}}{{this}} {{@index}}{{/each}}")?.substituted,
            want: names(&["items"])
        );
        sim_assert_eq!(
            have: handlebars("{{#each rows as |row|}}{{row}}{{/each}}")?.substituted,
            want: names(&["rows"])
        );
        Ok(())
    }

    /// A name that only selects a wording is a condition, not a substitution,
    /// even through a comparison subexpression; a name used both ways counts
    /// as substituted too.
    #[test_util::test]
    fn conditions_are_kept_apart_from_substitutions() -> eyre::Result<()> {
        let analysis = handlebars("{{#if my_condition}}one{{else}}other{{/if}} {{name}}")?;
        sim_assert_eq!(have: analysis.substituted, want: names(&["name"]));
        sim_assert_eq!(have: analysis.arguments, want: names(&["my_condition", "name"]));

        let analysis = handlebars(r#"{{#unless (eq status "open")}}closed{{/unless}}"#)?;
        sim_assert_eq!(have: analysis.arguments, want: names(&["status"]));
        assert!(analysis.substituted.is_empty());

        let analysis = handlebars("{{#if name}}Hi {{name}}{{/if}}")?;
        sim_assert_eq!(have: analysis.arguments, want: names(&["name"]));
        sim_assert_eq!(have: analysis.substituted, want: names(&["name"]));
        Ok(())
    }

    /// `each` and `with` put their value in the output, so their parameter is
    /// substituted rather than a condition.
    #[test_util::test]
    fn iteration_is_substitution() -> eyre::Result<()> {
        let analysis =
            handlebars("{{#each items}}{{label}}{{/each}}{{#with user}}{{first}}{{/with}}")?;
        sim_assert_eq!(
            have: analysis.substituted,
            want: names(&["items", "items.label", "user", "user.first"])
        );
        sim_assert_eq!(have: analysis.arguments, want: names(&["items", "user"]));
        Ok(())
    }

    /// A value has one name, whichever way a template reaches it.
    #[test_util::test]
    fn values_are_named_by_their_path() -> eyre::Result<()> {
        for (want, templates) in [
            (
                &["items", "items.price"][..],
                &[
                    "{{#each items}}{{price}}{{/each}}",
                    // The block parameter does not hide the field of the same name.
                    "{{#each items as |price|}}{{this.price}}{{/each}}",
                    "{{#each items as |item index|}}{{index}}{{item.price}}{{/each}}",
                    "{{#each (sort items) as |item|}}{{item.price}}{{/each}}",
                    "{{#list items as |item|}}{{item.price}}{{/list}}",
                ][..],
            ),
            (
                &["user", "user.name"],
                &[
                    "{{user.name}}",
                    "{{#with user}}{{name}}{{/with}}",
                    "{{#with user as |u|}}{{u.name}}{{/with}}",
                    "{{#with user}}{{#if vip}}{{@root.user.name}}{{/if}}{{/with}}",
                ],
            ),
            (
                &["groups", "groups.items", "groups.label"],
                &[
                    "{{#each groups}}{{#each items}}{{../label}}{{/each}}{{/each}}",
                    "{{#each groups as |g|}}{{#each g.items}}{{g.label}}{{/each}}{{/each}}",
                ],
            ),
            // An argument is not the field of the same name.
            (
                &["item", "item.price", "price"],
                &["{{price}} {{item.price}}"],
            ),
            // The innermost of two block parameters with one name counts.
            (
                &["a", "b"],
                &["{{#each a as |x|}}{{#each @root.b as |y x|}}{{x}}{{/each}}{{/each}}"],
            ),
        ] {
            for template in templates {
                let analysis = handlebars(template)?;
                sim_assert_eq!(have: analysis.substituted, want: names(want), "{template}");
            }
        }
        Ok(())
    }

    /// A section uses the argument it is named after, whose fields its body can name.
    #[test_util::test]
    fn sections_use_their_argument() -> eyre::Result<()> {
        let declared = Arguments::from_iter([
            ("items".to_string(), ArgumentType::Any),
            ("name".to_string(), ArgumentType::String),
            ("premium".to_string(), ArgumentType::Boolean),
        ]);
        for (template, arguments, substituted) in [
            (
                "{{#items}}{{price}}{{/items}}",
                &["items"][..],
                &["items", "items.price"][..],
            ),
            (
                "{{#items as |item|}}{{item.price}}{{/items}}",
                &["items"],
                &["items", "items.price"],
            ),
            // If the value is `true`, the arguments are still in reach.
            (
                "{{#items}}{{name}}{{#each rows}}{{../title}}{{../name}}{{/each}}{{/items}}",
                &["items", "name"],
                &["items", "items.rows", "items.title", "name"],
            ),
            // A section may only select a wording, and a value without fields always does.
            ("{{#items}}a{{else}}b{{/items}}", &["items"], &[]),
            (
                "{{#premium}}{{name}}{{title}}{{/premium}}",
                &["name", "premium", "title"],
                &["name", "title"],
            ),
            // The else branch is not rendered for an item.
            (
                "{{#items}}{{price}}{{else}}{{title}}{{/items}}",
                &["items", "title"],
                &["items", "items.price", "title"],
            ),
            // Any other block calls a helper of the application.
            ("{{#bold}}{{title}}{{/bold}}", &["title"], &["title"]),
            (
                "{{#premium text=title}}a{{/premium}}",
                &["title"],
                &["title"],
            ),
            (
                "{{#each items}}{{#premium}}{{price}}{{/premium}}{{/each}}",
                &["items"],
                &["items", "items.price"],
            ),
        ] {
            let analysis = analyze(template, &declared)?;
            sim_assert_eq!(have: analysis.arguments, want: names(arguments), "{template}");
            sim_assert_eq!(have: analysis.substituted, want: names(substituted), "{template}");
            assert!(analysis.dead_conditions.is_empty(), "{template}");
        }
        Ok(())
    }

    /// In the body of `each` and `with`, a path names a field of the item unless
    /// it leaves every item around it.
    #[test_util::test]
    fn item_fields_are_not_arguments() -> eyre::Result<()> {
        for (template, want) in [
            (
                "{{#each items}}{{label}} {{this.label}} {{./label}}{{/each}}",
                &["items"][..],
            ),
            (
                "{{#each items}}{{#if label}}{{label}}{{/if}}{{/each}}",
                &["items"],
            ),
            (
                "{{#each items}}{{../name}} {{@root.title}}{{/each}}",
                &["items", "name", "title"],
            ),
            (
                "{{#each items}}{{#with ../user}}{{../label}} {{../../name}}{{/with}}{{/each}}",
                &["items", "name", "user"],
            ),
            // The item of a block parameter shadows no argument outside.
            (
                "{{#each rows as |row|}}{{row.label}} {{../row}}{{/each}}",
                &["row", "rows"],
            ),
            // The else branch and what follows the block have no item.
            (
                "{{#each items}}{{label}}{{else}}{{name}}{{/each}}{{title}}",
                &["items", "name", "title"],
            ),
        ] {
            sim_assert_eq!(have: handlebars(template)?.arguments, want: names(want), "{template}");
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
