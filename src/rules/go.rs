//! Purpose: Find empty Go error branches and placeholder function bodies.
//! Invariants: Only a direct nil check or an explicit placeholder qualifies.
//! Verify: cargo test --locked --test rules_languages

use super::{only_expression, stub, unparenthesized};
use big_code_analysis::tree_sitter::Node;

pub(super) fn empty_handler(node: Node, code: &str) -> bool {
    if node.kind() != "if_statement" {
        return false;
    }
    let body = node.child_by_field_name("consequence");
    let condition = node
        .child_by_field_name("condition")
        .and_then(unparenthesized);
    matches!(body, Some(block) if block.named_child_count() == 0)
        && matches!(condition, Some(test) if error_check(test, code))
}

fn error_check(condition: Node, code: &str) -> bool {
    if condition.kind() != "binary_expression" {
        return false;
    }
    let (Some(left), Some(op), Some(right)) = (
        condition.child_by_field_name("left"),
        condition.child_by_field_name("operator"),
        condition.child_by_field_name("right"),
    ) else {
        return false;
    };
    if op.kind() != "!=" || right.kind() != "nil" {
        return false;
    }
    let name = &code[left.byte_range()];
    left.kind() == "identifier" && (name == "err" || name.ends_with("Err"))
}

pub(super) fn is_stub(node: Node, code: &str) -> bool {
    if !matches!(
        node.kind(),
        "function_declaration" | "method_declaration" | "func_literal"
    ) {
        return false;
    }
    let Some(body) = node.child_by_field_name("body") else {
        return false;
    };
    stub::marked_comments_only(body, code)
        || panic_message(body, code).is_some_and(stub::placeholder_message)
}

fn panic_message<'a>(body: Node, code: &'a str) -> Option<&'a str> {
    let list = only_expression(body)?;
    let statement = only_expression(list)?;
    let call = only_expression(statement)?;
    if statement.kind() != "expression_statement" || call.kind() != "call_expression" {
        return None;
    }
    let function = call.child_by_field_name("function")?;
    if &code[function.byte_range()] != "panic" {
        return None;
    }
    let literal = only_expression(call.child_by_field_name("arguments")?)?;
    matches!(
        literal.kind(),
        "interpreted_string_literal" | "raw_string_literal"
    )
    .then_some(&code[literal.byte_range()])
}
