//! Purpose: Find empty error handlers during the file's syntax walk.
//! Invariants: Only accepted files contribute diagnostics. Rules never affect scoring.
//! Verify: cargo test --locked --test rules && cargo test --locked --lib rules

use crate::{Policy, Summary, engine::Index, syntax};
use big_code_analysis::tree_sitter::Node;
use serde::{Deserialize, Deserializer, Serialize, de::IntoDeserializer};
use std::collections::BTreeMap;

const SWALLOWED_ERROR: &str = "swallowed_error";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleLevel {
    #[default]
    Off,
    Warn,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub swallowed_error: RuleLevel,
}

// Serde also accepts positional arrays for structs and nested tables for enum variants.
pub(crate) fn deserialize_table<'de, D: Deserializer<'de>>(input: D) -> Result<Rules, D::Error> {
    let table = BTreeMap::<String, String>::deserialize(input)?;
    Rules::deserialize(table.into_deserializer())
}

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub rule: &'static str,
    pub file: String,
    pub function: Option<String>,
    pub line: usize,
    pub message: &'static str,
}

#[derive(Debug, Serialize)]
pub struct UnavailableRule {
    pub rule: &'static str,
    pub language: String,
}

fn supports_swallowed_error(language: &str) -> bool {
    matches!(language, "javascript" | "typescript" | "tsx" | "mozjs")
}

impl Rules {
    pub(crate) fn disabled(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn unavailable(&self, summary: &Summary) -> Vec<UnavailableRule> {
        let mut missing = Vec::new();
        for language in summary.languages.keys() {
            if self.swallowed_error == RuleLevel::Warn && !supports_swallowed_error(language) {
                missing.push(UnavailableRule {
                    rule: SWALLOWED_ERROR,
                    language: language.clone(),
                });
            }
        }
        missing
    }
}

pub(crate) struct Checks<'tree> {
    swallowed_error: bool,
    handlers: Vec<Node<'tree>>,
}

impl<'tree> Checks<'tree> {
    pub(crate) fn new(policy: Option<&Policy>, language: &str) -> Self {
        Self {
            swallowed_error: matches!(policy, Some(p) if p.rules.swallowed_error == RuleLevel::Warn)
                && supports_swallowed_error(language),
            handlers: Vec::new(),
        }
    }

    pub(crate) fn observe(&mut self, node: Node<'tree>, code: &str) {
        if self.swallowed_error && empty_handler(node, code) {
            self.handlers.push(node);
        }
    }

    pub(crate) fn finish(self, file: &str, index: &Index) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::with_capacity(self.handlers.len());
        for site in self.handlers {
            diagnostics.push(Diagnostic {
                rule: SWALLOWED_ERROR,
                file: file.into(),
                function: index.enclosing_function(site).map(str::to_owned),
                line: site.start_position().row + 1,
                message: "Handle the error, rethrow it, or add a comment explaining why it can be ignored.",
            });
        }
        diagnostics
    }
}

fn empty_handler(node: Node, code: &str) -> bool {
    let handler = match node.kind() {
        "catch_clause" => Some(node),
        "property_identifier" if code.get(node.byte_range()) == Some("catch") => {
            catch_callback(node)
        }
        _ => None,
    };
    handler.is_some_and(empty_body)
}

fn empty_body(handler: Node) -> bool {
    let Some(body) = handler.child_by_field_name("body") else {
        return false;
    };
    body.kind() == "statement_block" && body.named_child_count() == 0
}

fn first_expression(node: Node) -> Option<Node> {
    let mut child = node.named_child(0)?;
    while syntax::comment(child) {
        child = child.next_named_sibling()?;
    }
    Some(child)
}

fn first_argument(call: Node) -> Option<Node> {
    let mut first = first_expression(call.child_by_field_name("arguments")?)?;
    while first.kind() == "parenthesized_expression" {
        first = first_expression(first)?;
    }
    Some(first)
}

fn catch_callback(property: Node) -> Option<Node> {
    let member = property.parent()?;
    let call = member.parent()?;
    if member.kind() != "member_expression"
        || call.kind() != "call_expression"
        || call.child_by_field_name("function")? != member
    {
        return None;
    }
    let first = first_argument(call)?;
    matches!(
        first.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    )
    .then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Source, scan};

    #[test]
    fn rules_require_a_table_of_string_levels() {
        for config in [
            "rules = []",
            "rules = ['warn']",
            "[rules.swallowed_error.warn]",
            "[rules]\nswallowed_error = { warn = {} }",
        ] {
            assert!(toml::from_str::<Policy>(config).is_err(), "{config}");
        }
    }

    fn diagnostics(path: &str, code: &str) -> Vec<Diagnostic> {
        let mut policy = Policy::default();
        policy.rules.swallowed_error = RuleLevel::Warn;
        let source = Source {
            path,
            policy: Some(&policy),
        };
        scan(&source, code).unwrap().diagnostics
    }

    #[test]
    fn ownership_follows_the_catch_site_even_on_a_shared_line() {
        let code = "p.catch(function ignore() {});\n\
            function outer() { const inner = () => { try {} catch {} }; p.catch(() => {}); }";
        for path in ["a.js", "a.jsm", "a.ts", "a.tsx"] {
            let hits = diagnostics(path, code);
            assert_eq!(hits.len(), 3, "{path}");
            assert_eq!(hits[0].function, None);
            assert_eq!(hits[1].function.as_deref(), Some("inner"));
            assert_eq!(hits[2].function.as_deref(), Some("outer"));
        }
    }

    #[test]
    fn only_the_first_argument_counts_and_chains_keep_source_order() {
        let code = "p.catch(/* before */ (function () {}))
            .catch(log, () => {})
            .catch(() => { /* Optional write. */ })
            .catch(() => ({}))
            .catch(async () => {}, log);";
        let hits = diagnostics("a.ts", code);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, 1);
        assert_eq!(hits[1].line, 5);
    }
}
