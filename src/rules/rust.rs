//! Purpose: Find empty Rust error branches and placeholder function bodies.
//! Invariants: Skip specific error patterns, guarded arms and trait defaults.
//! Verify: cargo test --locked --test rules_languages

use super::{only_expression, stub};
use big_code_analysis::tree_sitter::Node;

pub(super) fn empty_handler(node: Node, code: &str) -> bool {
    let pattern = match node.kind() {
        "if_expression" => if_pattern(node),
        "match_arm" => arm_pattern(node),
        _ => None,
    };
    matches!(pattern, Some(p) if any_error(p, code))
}

fn if_pattern(node: Node) -> Option<Node> {
    let condition = node.child_by_field_name("condition")?;
    let body = node.child_by_field_name("consequence")?;
    if condition.kind() != "let_condition" || body.named_child_count() != 0 {
        return None;
    }
    condition.child_by_field_name("pattern")
}

fn arm_pattern(node: Node) -> Option<Node> {
    let value = node.child_by_field_name("value")?;
    let pattern = node.child_by_field_name("pattern")?;
    if !matches!(value.kind(), "block" | "unit_expression")
        || value.named_child_count() != 0
        || pattern.child_by_field_name("condition").is_some()
    {
        return None;
    }
    only_expression(pattern)
}

fn any_error(pattern: Node, code: &str) -> bool {
    if pattern.kind() != "tuple_struct_pattern" || pattern.child_count() != 4 {
        return false;
    }
    let Some(name) = pattern.child_by_field_name("type") else {
        return false;
    };
    let Some(arg) = pattern.child(2) else {
        return false;
    };
    &code[name.byte_range()] == "Err" && catch_all(arg, code)
}

fn catch_all(arg: Node, code: &str) -> bool {
    let name = &code[arg.byte_range()];
    match arg.kind() {
        "_" => true,
        "identifier" => name.starts_with('_') || name.starts_with(char::is_lowercase),
        _ => false,
    }
}

pub(super) fn is_stub(node: Node, code: &str) -> bool {
    if node.kind() != "function_item" || trait_default(node) {
        return false;
    }
    let Some(body) = node.child_by_field_name("body") else {
        return false;
    };
    stub::marked_comments_only(body, code)
        || matches!(only_expression(body), Some(statement) if placeholder_macro(statement, code))
}

fn trait_default(node: Node) -> bool {
    let Some(list) = node.parent() else {
        return false;
    };
    list.parent().as_ref().map(Node::kind) == Some("trait_item")
}

fn placeholder_macro(statement: Node, code: &str) -> bool {
    let invocation = if statement.kind() == "expression_statement" {
        let Some(expression) = only_expression(statement) else {
            return false;
        };
        expression
    } else {
        statement
    };
    if invocation.kind() != "macro_invocation" {
        return false;
    }
    let Some(name) = invocation.child_by_field_name("macro") else {
        return false;
    };
    match &code[name.byte_range()] {
        "todo" | "unimplemented" => true,
        "panic" => {
            matches!(name.next_named_sibling(), Some(args) if placeholder_literal(args, code))
        }
        _ => false,
    }
}

fn placeholder_literal(args: Node, code: &str) -> bool {
    let Some(literal) = only_expression(args) else {
        return false;
    };
    args.kind() == "token_tree"
        && matches!(literal.kind(), "string_literal" | "raw_string_literal")
        && stub::placeholder_message(&code[literal.byte_range()])
}
