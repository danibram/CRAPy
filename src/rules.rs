//! Purpose: Find empty error handlers, stubs, casts to any and redundant wrappers during the syntax walk.
//! Invariants: Only accepted files contribute diagnostics. Rules never affect scoring.
//! Verify: cargo test --locked --test rules && cargo test --locked --lib rules

use crate::{Policy, Summary, engine::Index, syntax};
use big_code_analysis::tree_sitter::{Node, Point};
use serde::{Deserialize, Deserializer, Serialize, de::IntoDeserializer};
use std::collections::BTreeMap;

mod go;
mod python;
mod rust;
mod stub;
mod wrapper;

#[derive(Clone, Copy)]
enum Matcher {
    Handler(fn(Node, &str) -> bool),
    Local(fn(Node, &str) -> bool),
    RedundantWrapper,
}

struct Rule {
    id: &'static str,
    message: &'static str,
    matcher: fn(&str) -> Option<Matcher>,
}

const SWALLOWED_ERROR: Rule = Rule {
    id: "swallowed_error",
    message: "Handle the error, rethrow it, or add a comment explaining why it can be ignored.",
    matcher: handler_matcher,
};

const STUB: Rule = Rule {
    id: "stub",
    message: "Implement the function or remove the unused placeholder.",
    matcher: stub_matcher,
};

const UNSAFE_CAST: Rule = Rule {
    id: "unsafe_cast",
    message: "Check the value's type before using it instead of casting it to any.",
    matcher: cast_matcher,
};

const REDUNDANT_WRAPPER: Rule = Rule {
    id: "redundant_wrapper",
    message: "Call the forwarded function directly at the only call site and remove the wrapper.",
    matcher: wrapper_matcher,
};

fn handler_matcher(language: &str) -> Option<Matcher> {
    match language {
        "python" => Some(Matcher::Handler(python::empty_handler)),
        "go" => Some(Matcher::Handler(go::empty_handler)),
        "rust" => Some(Matcher::Handler(rust::empty_handler)),
        _ => javascript_family(language).then_some(Matcher::Local(empty_handler)),
    }
}

fn stub_matcher(language: &str) -> Option<Matcher> {
    match language {
        "python" => Some(Matcher::Local(python::is_stub)),
        "go" => Some(Matcher::Local(go::is_stub)),
        "rust" => Some(Matcher::Local(rust::is_stub)),
        _ => javascript_family(language).then_some(Matcher::Local(stub::is_stub)),
    }
}

fn cast_matcher(language: &str) -> Option<Matcher> {
    typescript(language).then_some(Matcher::Local(cast_to_any))
}

fn wrapper_matcher(language: &str) -> Option<Matcher> {
    (language == "python" || javascript_family(language)).then_some(Matcher::RedundantWrapper)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleLevel {
    #[default]
    Off,
    Warn,
}

impl RuleLevel {
    fn off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    #[serde(skip_serializing_if = "RuleLevel::off")]
    pub swallowed_error: RuleLevel,
    #[serde(skip_serializing_if = "RuleLevel::off")]
    pub stub: RuleLevel,
    #[serde(skip_serializing_if = "RuleLevel::off")]
    pub unsafe_cast: RuleLevel,
    #[serde(skip_serializing_if = "RuleLevel::off")]
    pub redundant_wrapper: RuleLevel,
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
    #[serde(skip)]
    owner: Option<Point>,
}

impl crate::Report {
    pub fn diagnostics_for(
        &self,
        file: &crate::FileReport,
        function: &crate::Function,
    ) -> Vec<&Diagnostic> {
        let mut owned = Vec::new();
        let Some((column, _)) = function.span_columns else {
            return owned;
        };
        let start = Point::new(function.line - 1, column);
        for diagnostic in self.diagnostics.iter().flatten() {
            if diagnostic.file == file.path && diagnostic.owner == Some(start) {
                owned.push(diagnostic);
            }
        }
        owned
    }
}

#[derive(Debug, Serialize)]
pub struct UnavailableRule {
    pub rule: &'static str,
    pub language: String,
}

fn javascript_family(language: &str) -> bool {
    matches!(language, "javascript" | "mozjs") || typescript(language)
}

fn typescript(language: &str) -> bool {
    matches!(language, "typescript" | "tsx")
}

impl Rules {
    fn configured(&self) -> [(RuleLevel, &'static Rule); 4] {
        [
            (self.swallowed_error, &SWALLOWED_ERROR),
            (self.stub, &STUB),
            (self.unsafe_cast, &UNSAFE_CAST),
            (self.redundant_wrapper, &REDUNDANT_WRAPPER),
        ]
    }

    pub(crate) fn disabled(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn unavailable(&self, summary: &Summary) -> Vec<UnavailableRule> {
        let mut missing = Vec::new();
        for language in summary.languages.keys() {
            for (level, rule) in self.configured() {
                if level == RuleLevel::Warn && (rule.matcher)(language).is_none() {
                    missing.push(UnavailableRule {
                        rule: rule.id,
                        language: language.clone(),
                    });
                }
            }
        }
        missing
    }
}

#[derive(Clone, Copy)]
struct Check {
    rule: &'static Rule,
    matcher: Matcher,
}

pub(crate) struct Checks<'tree> {
    active: Vec<Check>,
    sites: Vec<(Check, Node<'tree>)>,
    comments: BTreeMap<usize, usize>,
    wrappers: wrapper::References<'tree>,
}

impl<'tree> Checks<'tree> {
    pub(crate) fn new(policy: Option<&Policy>, language: &str) -> Self {
        let mut active = Vec::new();
        if let Some(policy) = policy {
            for (level, rule) in policy.rules.configured() {
                if level == RuleLevel::Warn
                    && let Some(matcher) = (rule.matcher)(language)
                {
                    active.push(Check { rule, matcher });
                }
            }
        }
        Self {
            active,
            sites: Vec::new(),
            comments: BTreeMap::new(),
            wrappers: wrapper::References::default(),
        }
    }

    pub(crate) fn observe(&mut self, node: Node<'tree>, code: &'tree str) {
        for &check in &self.active {
            let candidate = match check.matcher {
                Matcher::Handler(_) if syntax::comment(node) => {
                    self.comments
                        .insert(node.start_position().row, node.end_position().row);
                    false
                }
                Matcher::Handler(matches) | Matcher::Local(matches) => matches(node, code),
                Matcher::RedundantWrapper => self.wrappers.observe(node, code),
            };
            if candidate {
                self.sites.push((check, node));
            }
        }
    }

    // A trailing comment can be a sibling of the handler or its last statement.
    fn commented(&self, site: Node) -> bool {
        let body = site.child_by_field_name("consequence").unwrap_or(site);
        let last = self.comments.range(..=body.end_position().row).next_back();
        matches!(last, Some((_, end)) if *end >= site.start_position().row)
    }

    pub(crate) fn finish(self, file: &str, index: &Index) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::with_capacity(self.sites.len());
        for &(check, site) in &self.sites {
            let (function, owner) = index.enclosing_function(site).unzip();
            let confirmed = match check.matcher {
                Matcher::Handler(_) => !self.commented(site),
                Matcher::RedundantWrapper => self.wrappers.confirmed(site, function, index),
                Matcher::Local(_) => true,
            };
            if !confirmed {
                continue;
            }
            let rule = check.rule;
            diagnostics.push(Diagnostic {
                rule: rule.id,
                file: file.into(),
                function: function.map(str::to_owned),
                owner,
                line: site.start_position().row + 1,
                message: rule.message,
            });
        }
        diagnostics
    }
}

fn non_comment(node: &Node) -> bool {
    !syntax::comment(*node)
}

fn cast_to_any(node: Node, code: &str) -> bool {
    let target = match node.kind() {
        "as_expression" => node
            .named_children(&mut node.walk())
            .filter(non_comment)
            .nth(1),
        "type_assertion" => first_expression(node).and_then(only_expression),
        "unary_expression" => return code[node.byte_range()].starts_with("<any>"),
        _ => return false,
    };
    matches!(target, Some(ty) if ty.kind() == "predefined_type" && &code[ty.byte_range()] == "any")
}

fn only_expression(node: Node) -> Option<Node> {
    let mut cursor = node.walk();
    let mut children = node.named_children(&mut cursor).filter(non_comment);
    match (children.next(), children.next()) {
        (Some(child), None) => Some(child),
        _ => None,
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
    node.named_children(&mut node.walk()).find(non_comment)
}

fn first_argument(call: Node) -> Option<Node> {
    unparenthesized(first_expression(call.child_by_field_name("arguments")?)?)
}

fn unparenthesized(mut node: Node) -> Option<Node> {
    while node.kind() == "parenthesized_expression" {
        node = first_expression(node)?;
    }
    Some(node)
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
        policy.rules.stub = RuleLevel::Warn;
        policy.rules.unsafe_cast = RuleLevel::Warn;
        policy.rules.redundant_wrapper = RuleLevel::Warn;
        let source = Source {
            path,
            policy: Some(&policy),
        };
        scan(&source, code).unwrap().diagnostics
    }

    #[test]
    fn only_comments_on_the_handler_lines_protect_empty_branches() {
        for (path, code) in [
            (
                "a.go",
                "package a\nfunc save() {\n if err != nil {} // optional\n if err != nil {}\n}",
            ),
            (
                "a.rs",
                "fn save() {\n if let Err(_) = write() {} // optional\n if let Err(e) = write() {}\n}",
            ),
            (
                "a.rs",
                "fn save() { match write() {\n Err(e) => (), // optional\n Err(other) => {},\n Ok(_) => () } }",
            ),
        ] {
            let hits = diagnostics(path, code);
            assert_eq!(hits.len(), 1, "{code}");
            assert_eq!(hits[0].line, code.lines().count() - 1, "{code}");
        }
    }

    #[test]
    fn specific_patterns_and_computed_messages_stay_silent() {
        for (path, code) in [
            (
                "a.rs",
                "fn save() { match write() { Err(e) if retry(e) => (), Err(MISSING) => {}, _ => () } }",
            ),
            ("a.rs", r#"fn pay() { panic!("TODO: {}", card) }"#),
            (
                "a.go",
                "package a\nfunc Pay() { panic(\"TODO\" + reason) }\n",
            ),
            ("a.py", "def pay(): raise Exception(f'TODO {reason}')\n"),
            ("a.py", "@cache\ndef pay(): raise NotImplementedError\n"),
            (
                "a.py",
                "def _total(x): return sum(x)  # vendor adapter\nbill = _total(items)\n",
            ),
        ] {
            assert!(diagnostics(path, code).is_empty(), "{code}");
        }
    }

    #[test]
    fn wrappers_keep_their_own_line_when_the_call_comes_first() {
        let code = "module.exports = total(1);\nfunction total(x) { return sum(x); }";
        for path in ["a.js", "a.jsm", "a.ts", "a.tsx"] {
            let hits = diagnostics(path, code);
            assert_eq!(hits.len(), 1, "{path}");
            assert_eq!(hits[0].rule, "redundant_wrapper");
            assert_eq!(hits[0].function.as_deref(), Some("total"));
            assert_eq!(hits[0].line, 2);
        }
    }

    #[test]
    fn ambiguous_bindings_and_changes_to_the_call_prevent_wrapper_warnings() {
        for code in [
            "const total = x => sum(x); export const api = { total }; total(1);",
            "function f() { const total = x => sum(x); } function g() { total(1); }",
            "export function f() { const total = x => sum?.(x); return total(1); }",
            "const total = (...x: number[]) => sum(x); export const a = total(1);",
            "const total = (x: number = 1) => sum(x); export const a = total(1);",
            "const total: (x: unknown) => x is number = x => test(x); export const a = total(1);",
            "const total: <T>(x: T) => T = x => sum(x); export const a = total(1);",
            "const total = (x: number) => sum(/* amount */ x); export const a = total(1);",
            "const total = (x: number) => sum<number>(x); export const a = total(1);",
            "const total = x => sum(x); log('module.exports', obj.require(), total(1));",
        ] {
            assert!(diagnostics("a.ts", code).is_empty(), "{code}");
        }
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

    #[test]
    fn only_a_literal_error_message_can_mark_a_throw_as_a_stub() {
        let code = "class A {
            pay() { throw (Error(/* reason */ ('Not implemented'))); }
            log() { throw new Error(`TODO: ${reason}`); }
            save() { throw new Error('TODO' + reason); }
            check() { throw new Error(reason, 'TODO'); }
            fail() { throw new Error('Nothing to do'); }
            read() { throw new Error('TODO'); retry(); }
            write() { /* TODOS */ }
        }";
        let hits = diagnostics("a.ts", code);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].function.as_deref(), Some("pay"));
    }

    #[test]
    fn casts_require_the_whole_target_and_keep_the_expression_line() {
        let code = "function f(x: unknown) {
            const a = x as any[], b = x as Array<any>, c = x as string | any;
            const y = x as /* type */ any as any;
            return (x
                as unknown) as any;
        }";
        for path in ["a.ts", "a.tsx"] {
            let hits = diagnostics(path, code);
            assert_eq!(hits.len(), 3, "{hits:?}");
            assert_eq!(hits[0].line, 3);
            assert_eq!(hits[1].line, 3);
            assert_eq!(hits[2].line, 4);
        }
        let hits = diagnostics(
            "a.ts",
            "const a = <any[]>x, b = <Array<any>>x, c = </*type*/ any>x;",
        );
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn tsx_distinguishes_angle_assertions_from_jsx_tags() {
        let code = "const element = <any>text</any>;
            const f = (x: unknown) => <div>{<any>x}</div>;";
        let hits = diagnostics("a.tsx", code);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rule, "unsafe_cast");
        assert_eq!(hits[0].function.as_deref(), Some("f"));
        assert_eq!(hits[0].line, 2);

        let hits = diagnostics(
            "a.tsx",
            "const value = <any>x; // <any>x\nconst text = '<any>x';",
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].function, None);
    }
}
