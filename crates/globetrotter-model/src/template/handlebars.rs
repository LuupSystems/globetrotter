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
        locals: Vec::new(),
        items: Vec::new(),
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

/// What a block does with its body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// Renders it or not, depending on a value.
    Condition,
    /// Renders it for one or more items.
    Item(Item),
    /// Passes it to a helper of the application, which is taken to keep the names in it.
    Helper,
}

/// What a plain path names in a body that is rendered for an item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    /// A field of the item.
    Field,
    /// An argument if the key declares one of that name, or else a field.
    ///
    /// This is the body of a section over a value of any type.
    /// Handlebars renders it for each item of a list, but only once and with the
    /// arguments still in reach if the value is `true`.
    ArgumentOrField,
}

/// What a referenced name is used for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Substituted,
    Condition,
}

/// A block parameter (`as |x|`).
struct Local {
    name: String,
    /// Whether it stands for the item, and not for an index, a key or the value of a helper.
    is_item: bool,
}

struct Walk<'a> {
    /// The arguments that the key declares.
    declared: &'a Arguments,
    analysis: Analysis,
    /// Block parameters in scope, innermost last, which shadow outer names.
    locals: Vec<Local>,
    /// The items around, innermost last, each a level that `../` leaves.
    items: Vec<Item>,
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
        let block = self.classify(helper);
        let role = if block == Block::Condition {
            Role::Condition
        } else {
            Role::Substituted
        };
        if role == Role::Condition && branches_identical(helper) {
            self.analysis.dead_conditions.push(block_text(helper));
        }
        if let Some((name, _)) = self.section(helper) {
            self.name(name, 0, role);
        }
        self.parameters(helper, role);

        let outer_locals = self.locals.len();
        let outer_items = self.items.len();
        if let Block::Item(item) = block {
            self.items.push(item);
        }
        let (first, second) = match &helper.block_param {
            Some(BlockParam::Single(first)) => (Some(first), None),
            Some(BlockParam::Pair((first, second))) => (Some(first), Some(second)),
            _ => (None, None),
        };
        for (parameter, is_item) in [(first, matches!(block, Block::Item(_))), (second, false)] {
            if let Some(Parameter::Name(name)) = parameter {
                self.locals.push(Local {
                    name: name.clone(),
                    is_item,
                });
            }
        }
        if let Some(template) = &helper.template {
            self.elements(&template.elements, Role::Substituted);
        }
        self.locals.truncate(outer_locals);
        self.items.truncate(outer_items);

        // The `{{else}}` branch has no item.
        if let Some(template) = &helper.inverse {
            self.elements(&template.elements, Role::Substituted);
        }
    }

    fn classify(&self, helper: &HelperTemplate) -> Block {
        if is_helper(helper, CONDITION_HELPERS) {
            Block::Condition
        } else if is_helper(helper, ITEM_HELPERS) {
            Block::Item(Item::Field)
        } else if let Some((_, kind)) = self.section(helper) {
            // Only a value of any type can be a list or have fields.
            if kind == ArgumentType::Any {
                Block::Item(Item::ArgumentOrField)
            } else {
                Block::Condition
            }
        } else {
            Block::Helper
        }
    }

    /// Returns the argument that a section such as `{{#items}}` is named after.
    /// A block that is named like no argument calls a helper of the application.
    fn section<'h>(&self, helper: &'h HelperTemplate) -> Option<(&'h str, ArgumentType)> {
        let Parameter::Name(name) = &helper.name else {
            return None;
        };
        let kind = self.declared.get(name)?;
        (helper.params.is_empty() && self.is_argument(name, 0)).then_some((name.as_str(), *kind))
    }

    fn parameters(&mut self, helper: &HelperTemplate, role: Role) {
        self.parameter(&helper.name, role);
        for parameter in helper.params.iter().chain(helper.hash.values()) {
            self.parameter(parameter, role);
        }
    }

    fn parameter(&mut self, parameter: &Parameter, role: Role) {
        match parameter {
            Parameter::Path(Path::Relative((segments, raw))) => {
                // The segments before the first name are `@root` or one per `../`.
                let levels = segments
                    .iter()
                    .take_while(|segment| matches!(segment, PathSeg::Ruled(_)))
                    .count();
                let mut names = segments
                    .iter()
                    .skip(levels)
                    .filter_map(|segment| match segment {
                        PathSeg::Named(name) => Some(name.as_str()),
                        _ => None,
                    });
                let Some(first) = names.next() else {
                    return;
                };
                let local = self
                    .locals
                    .iter()
                    .rfind(|local| levels == 0 && local.name == first);
                match local {
                    Some(local) if !local.is_item => return,
                    Some(_) => {}
                    None if raw.starts_with("@root") => self.name(first, self.items.len(), role),
                    None => self.name(first, levels, role),
                }
                // The fields count by their names alone, so that it does not matter whether a
                // language reaches one through a path, an item or a block parameter.
                if role == Role::Substituted {
                    self.analysis
                        .substituted
                        .extend(names.map(ToString::to_string));
                }
            }
            Parameter::Subexpression(subexpression) => {
                self.elements(std::slice::from_ref(subexpression.element.as_ref()), role);
            }
            _ => {}
        }
    }

    /// Records the use of a name that is `levels` steps of `../` away.
    fn name(&mut self, name: &str, levels: usize, role: Role) {
        if self.is_argument(name, levels) {
            self.analysis.arguments.insert(name.to_string());
        }
        if role == Role::Substituted {
            self.analysis.substituted.insert(name.to_string());
        }
    }

    fn is_argument(&self, name: &str, levels: usize) -> bool {
        match self.items.iter().rev().nth(levels) {
            None => true,
            Some(Item::Field) => false,
            Some(Item::ArgumentOrField) => self.declared.contains_key(name),
        }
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
            want: names(&["first", "items", "label", "user"])
        );
        sim_assert_eq!(have: analysis.arguments, want: names(&["items", "user"]));

        Ok(())
    }

    /// A field is substituted under its own name, whichever way the template reaches it.
    #[test_util::test]
    fn fields_are_named_alike_through_block_parameters() -> eyre::Result<()> {
        for template in [
            "{{#each items}}{{price}}{{/each}}",
            "{{#each items}}{{this.price}}{{/each}}",
            "{{#each items as |item|}}{{price}}{{/each}}",
            "{{#each items as |item|}}{{item.price}}{{/each}}",
            "{{#each items as |item index|}}{{index}}{{item.price}}{{/each}}",
        ] {
            let analysis = handlebars(template)?;
            sim_assert_eq!(
                have: analysis.substituted,
                want: names(&["items", "price"]),
                "{template}"
            );
            sim_assert_eq!(have: analysis.arguments, want: names(&["items"]), "{template}");
        }

        // A field of an outer item
        for template in [
            "{{#each groups as |group|}}{{#each items}}{{../label}}{{/each}}{{/each}}",
            "{{#each groups as |group|}}{{#each items}}{{group.label}}{{/each}}{{/each}}",
            "{{#each groups as |group|}}{{#each group.items}}{{group.label}}{{/each}}{{/each}}",
        ] {
            let analysis = handlebars(template)?;
            sim_assert_eq!(
                have: analysis.substituted,
                want: names(&["groups", "items", "label"]),
                "{template}"
            );
            sim_assert_eq!(have: analysis.arguments, want: names(&["groups"]), "{template}");
        }

        // A field of an argument
        for template in [
            "{{user.name}}",
            "{{#with user}}{{name}}{{/with}}",
            "{{#with user as |u|}}{{u.name}}{{/with}}",
        ] {
            let analysis = handlebars(template)?;
            sim_assert_eq!(
                have: analysis.substituted,
                want: names(&["name", "user"]),
                "{template}"
            );
            sim_assert_eq!(have: analysis.arguments, want: names(&["user"]), "{template}");
        }

        // The innermost of two block parameters with one name counts, and a field that only
        // selects a wording is not substituted.
        let analysis = handlebars(
            "{{#each a as |x|}}{{#each b as |y x|}}{{x.no}}{{#if y.late}}!{{/if}}{{/each}}{{/each}}",
        )?;
        sim_assert_eq!(have: analysis.substituted, want: names(&["a", "b"]));

        // What a helper of the application passes to its block is unknown.
        let analysis = handlebars("{{#let user as |u|}}{{u.name}}{{/let}}")?;
        sim_assert_eq!(have: analysis.substituted, want: names(&["user"]));
        Ok(())
    }

    /// A section is named after the argument it renders its body for.
    #[test_util::test]
    fn sections_use_their_argument() -> eyre::Result<()> {
        let declared = Arguments::from_iter([
            ("items".to_string(), ArgumentType::Any),
            ("name".to_string(), ArgumentType::String),
            ("premium".to_string(), ArgumentType::Boolean),
        ]);
        for (template, arguments, substituted) in [
            // A value of any type can be a list, whose items have fields, or `true`.
            (
                "{{#items}}{{price}}{{/items}}",
                &["items"][..],
                &["items", "price"][..],
            ),
            (
                "{{#items as |item|}}{{item.price}}{{/items}}",
                &["items"],
                &["items", "price"],
            ),
            (
                "{{#items}}{{name}}{{../title}}{{/items}}",
                &["items", "name", "title"],
                &["items", "name", "title"],
            ),
            // A value without fields selects a wording, like `{{#if}}`.
            (
                "{{#premium}}{{name}}{{title}}{{/premium}}",
                &["name", "premium", "title"],
                &["name", "title"],
            ),
            // The else branch has no item.
            (
                "{{#items}}{{price}}{{else}}{{title}}{{/items}}",
                &["items", "title"],
                &["items", "price", "title"],
            ),
            // Any other name is a helper of the application or a field.
            ("{{#bold}}{{title}}{{/bold}}", &["title"], &["title"]),
            (
                "{{#each items}}{{#premium}}{{price}}{{/premium}}{{/each}}",
                &["items"],
                &["items", "price"],
            ),
        ] {
            let analysis = analyze(template, &declared)?;
            sim_assert_eq!(have: analysis.arguments, want: names(arguments), "{template}");
            sim_assert_eq!(have: analysis.substituted, want: names(substituted), "{template}");
        }

        let analysis = analyze("{{#premium}}{{/premium}}{{#items}}{{/items}}", &declared)?;
        sim_assert_eq!(
            have: analysis.dead_conditions,
            want: vec!["{{#premium}}".to_string()]
        );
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
