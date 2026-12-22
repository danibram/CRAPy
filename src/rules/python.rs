//! Purpose: Check Python handlers, placeholder bodies and private forwarders.
//! Invariants: Ignore concrete exceptions, decorated functions and documented adapters.
//! Verify: cargo test --locked --test rules_languages

use super::{
    first_argument, first_expression, non_comment, only_expression, stub, unparenthesized,
};
use crate::syntax;
use big_code_analysis::tree_sitter::Node;

pub(super) fn empty_handler(node: Node, code: &str) -> bool {
    if node.kind() != "except_clause" {
        return false;
    }
    for child in node.children(&mut node.walk()) {
        match child.kind() {
            "except" | ":" => {}
            "block" => return only_expression(child).is_some_and(no_op),
            _ if !broad(child, code) => return false,
            _ => {}
        }
    }
    false
}

fn broad(value: Node, code: &str) -> bool {
    let exception = if value.kind() == "as_pattern" {
        first_expression(value)
    } else {
        Some(value)
    };
    matches!(exception, Some(n) if n.kind() == "identifier"
        && matches!(&code[n.byte_range()], "Exception" | "BaseException"))
}

fn no_op(statement: Node) -> bool {
    statement.kind() == "pass_statement"
        || statement.kind() == "expression_statement"
            && only_expression(statement).as_ref().map(Node::kind) == Some("ellipsis")
}

fn plain_function(node: Node) -> bool {
    node.kind() == "function_definition"
        && node.parent().as_ref().map(Node::kind) != Some("decorated_definition")
}

fn enclosing_scope(mut node: Node) -> Option<Node> {
    while let Some(parent) = node.parent() {
        if matches!(
            parent.kind(),
            "class_definition" | "function_definition" | "module"
        ) {
            return Some(parent);
        }
        node = parent;
    }
    None
}

pub(super) fn is_stub(node: Node, code: &str) -> bool {
    if !plain_function(node) {
        return false;
    }
    let Some(body) = node.child_by_field_name("body") else {
        return false;
    };
    let Some(statement) = implementation(body, code) else {
        return false;
    };
    if no_op(statement) {
        return stub::has_marker(body, code) || stub::has_marker(node, code);
    }
    if statement.kind() != "raise_statement" {
        return false;
    }
    let error = only_expression(statement).and_then(unparenthesized);
    matches!(error, Some(value) if placeholder_error(node, value, code))
}

fn implementation<'tree>(body: Node<'tree>, code: &str) -> Option<Node<'tree>> {
    let mut cursor = body.walk();
    let mut statements = body.named_children(&mut cursor).filter(non_comment);
    let mut statement = statements.next()?;
    if syntax::is_docstring(statement, "python", code) {
        statement = statements.next()?;
    }
    statements.next().is_none().then_some(statement)
}

fn placeholder_error(function: Node, error: Node, code: &str) -> bool {
    let name = match error.kind() {
        "identifier" => error,
        "call" => {
            if matches!(first_argument(error), Some(message) if placeholder_literal(message, code))
            {
                return true;
            }
            let Some(name) = error.child_by_field_name("function") else {
                return false;
            };
            name
        }
        _ => return false,
    };
    &code[name.byte_range()] == "NotImplementedError"
        && matches!(enclosing_scope(function), Some(scope) if scope.kind() != "class_definition")
}

fn placeholder_literal(message: Node, code: &str) -> bool {
    if message.kind() != "string" {
        return false;
    }
    let text = &code[message.byte_range()];
    text.trim_start_matches(['r', 'R', 'u', 'U'])
        .starts_with(['\'', '"'])
        && stub::placeholder_message(text)
}

pub(super) fn wrapper_scope<'tree>(function: Node<'tree>, name: &str) -> Option<Node<'tree>> {
    if !plain_function(function) || function.child_by_field_name("type_parameters").is_some() {
        return None;
    }
    let scope = enclosing_scope(function)?;
    match scope.kind() {
        "module" if name.starts_with('_') && function.parent() == Some(scope) => Some(scope),
        "function_definition" => scope.child_by_field_name("body"),
        _ => None,
    }
}

pub(super) fn property_name(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "attribute" => parent.child_by_field_name("attribute") == Some(node),
        "keyword_argument" => parent.child_by_field_name("name") == Some(node),
        _ => false,
    }
}
