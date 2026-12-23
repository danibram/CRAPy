//! Purpose: Measure control flow, expressions and local variables in each function.
//! Invariants: An unsupported path or overflow leaves NPath unavailable.
//! Verify: cargo test --locked --test experimental

mod paths;
mod variables;

use crate::{
    engine::Index,
    syntax::{comment, fingerprint_tree, is_control, logical},
};
use big_code_analysis::tree_sitter::Node;
use serde::Serialize;
use std::collections::BTreeSet;
use variables::Variables;

#[derive(Default, Debug, Serialize)]
#[non_exhaustive]
pub struct Experimental {
    pub cognitive_density: Option<f64>,
    pub nesting_area: usize,
    pub boolean_operators: usize,
    pub max_expression_operators: usize,
    pub local_duplicate_statements: usize,
    pub control_kind_entropy_bits: f64,
    pub npath: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub npath_unavailable: Option<&'static str>,
    pub tracked_variables: usize,
    pub local_dependency_edges: usize,
    pub simple_statements: usize,
    pub local_reads: usize,
    pub local_reassignments: usize,
    pub max_variable_lifetime_tokens: usize,
    pub max_variable_span_tokens: usize,
    pub max_live_variables: usize,
}

fn expression(n: Node) -> bool {
    matches!(
        n.kind(),
        "binary_expression"
            | "binary_operator"
            | "boolean_operator"
            | "comparison_operator"
            | "unary_expression"
            | "unary_operator"
            | "not_operator"
            | "parenthesized_expression"
            | "conditional_expression"
            | "ternary_expression"
            | "prefix_unary_expression"
            | "postfix_unary_expression"
            | "update_expression"
    )
}

fn operators(root: Node) -> usize {
    let mut pending = vec![root];
    let mut count = 0;
    while let Some(n) = pending.pop() {
        count += match n.kind() {
            "parenthesized_expression" => 0,
            "comparison_operator" => n
                .children_by_field_name("operators", &mut n.walk())
                .count()
                .max(1),
            _ => 1,
        };
        pending.extend(n.named_children(&mut n.walk()).filter(|c| expression(*c)));
    }
    count
}

fn entropy(counts: [usize; 5]) -> f64 {
    let total = counts.iter().sum::<usize>() as f64;
    if total == 0.0 {
        return 0.0;
    }
    counts
        .into_iter()
        .filter(|n| *n > 0)
        .map(|n| {
            let p = n as f64 / total;
            -p * p.log2()
        })
        .sum()
}

fn simple_statement(node: Node) -> bool {
    matches!(
        node.kind(),
        "return_statement"
            | "throw_statement"
            | "raise_statement"
            | "expression_statement"
            | "assignment_statement"
            | "local_variable_declaration"
            | "local_declaration_statement"
            | "declaration"
            | "lexical_declaration"
            | "let_declaration"
            | "short_var_declaration"
            | "augmented_assignment_statement"
    )
}

fn contains_function(n: Node, index: &Index) -> bool {
    let mut stack = vec![n];
    while let Some(child) = stack.pop() {
        if index.boundaries.contains(&child.id()) {
            return true;
        }
        stack.extend(child.named_children(&mut child.walk()));
    }
    false
}

pub(crate) struct Probe<'a> {
    metrics: Experimental,
    kinds: [usize; 5],
    statements: BTreeSet<String>,
    variables: Variables<'a>,
    python: bool,
    code: &'a str,
}

impl<'a> Probe<'a> {
    pub fn new(
        language: &str,
        root: Node,
        body: Node,
        code: &'a str,
        index: &Index,
    ) -> Option<Self> {
        if !matches!(
            language,
            "python"
                | "javascript"
                | "typescript"
                | "tsx"
                | "java"
                | "csharp"
                | "go"
                | "rust"
                | "c"
                | "cpp"
        ) {
            return None;
        }
        let paths = paths::count(body, root, index);
        Some(Self {
            metrics: Experimental {
                npath: paths.ok(),
                npath_unavailable: paths.err(),
                ..Experimental::default()
            },
            kinds: [0; 5],
            statements: BTreeSet::new(),
            variables: Variables::new(root, code),
            python: language == "python",
            code,
        })
    }

    pub fn record_token_depth(&mut self, depth: usize) {
        self.metrics.nesting_area += depth;
    }

    pub fn observe(&mut self, n: Node, depth: usize, token: usize, index: &Index) {
        if n.child_count() == 0 && n.end_byte() > n.start_byte() {
            self.record_token_depth(depth);
            self.variables.observe(n, self.code, token, self.python);
        }
        if logical(n) {
            self.metrics.boolean_operators += 1;
            self.kinds[4] += 1;
        }
        if is_control(n) {
            let category = match n.kind() {
                "catch_clause" | "except_clause" => 3,
                k if k.contains("switch") || k.contains("match") || k == "select_statement" => 2,
                k if k.starts_with("for")
                    || k.starts_with("while")
                    || matches!(
                        k,
                        "do_statement" | "loop_expression" | "enhanced_for_statement"
                    ) =>
                {
                    1
                }
                _ => 0,
            };
            self.kinds[category] += 1;
        }
        if expression(n) && !n.parent().is_some_and(expression) {
            self.metrics.max_expression_operators =
                self.metrics.max_expression_operators.max(operators(n));
        }
        if simple_statement(n) {
            self.metrics.simple_statements += 1;
        }
        if simple_statement(n)
            && n.named_children(&mut n.walk()).any(|child| !comment(child))
            && !contains_function(n, index)
            && !self
                .statements
                .insert(fingerprint_tree(n, self.code, None, &index.erased))
        {
            self.metrics.local_duplicate_statements += 1;
        }
    }

    pub fn finish(mut self, cognitive: usize, lines: usize) -> Experimental {
        self.metrics.cognitive_density = (lines > 0).then(|| cognitive as f64 / lines as f64);
        self.metrics.control_kind_entropy_bits = entropy(self.kinds);
        self.variables.finish(&mut self.metrics);
        self.metrics
    }
}
