//! Purpose: Retry Go allocations with expression arguments and methods with type parameters.
//! Invariants: Each allocation takes one argument. Only a complete method type list may disappear.
//! Verify: cargo test --locked --test parse_recent

use super::{Ast, Blank, Change, Fill, LANG, Node, Source, next_token};
use std::ops::Range;

pub(super) fn collect(root: Node, code: &str) -> Vec<(usize, Change)> {
    let mut changes = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if let Some(range) = method_parameters(root, code, node)
            && complete_parameters(&code[range.clone()])
        {
            changes.push((range.start, Change::blank(Blank::GoMethod, range.len())));
        }
        for child in node.children(&mut node.walk()) {
            if child.has_error() {
                pending.push(child);
            } else if allocation(root, child, code) {
                changes.push((child.start_byte(), Change::Fill(Fill::GoNew, 3)));
            }
        }
    }
    changes
}

// Recovery can put the callee in ERROR instead of a call expression.
fn allocation(root: Node, name: Node, code: &str) -> bool {
    matches!(name.kind(), "identifier" | "type_identifier")
        && &code[name.byte_range()] == "new"
        && next_token(root, code, name.end_byte())
            .as_ref()
            .map(Node::kind)
            == Some("(")
}

pub(super) fn valid_new(name: Node, pos: usize) -> bool {
    let Some(call) = name.parent() else {
        return false;
    };
    if name.kind() != "identifier" || name.byte_range() != (pos..pos + 3) {
        return false;
    }
    call.kind() == "call_expression"
        && call.child_by_field_name("function") == Some(name)
        && call
            .child_by_field_name("arguments")
            .is_some_and(single_argument)
}

fn argument(n: &Node) -> bool {
    !crate::syntax::comment(*n)
}

fn single_argument(args: Node) -> bool {
    let mut cursor = args.walk();
    let mut values = args.named_children(&mut cursor).filter(argument);
    let Some(value) = values.next() else {
        return false;
    };
    value.kind() != "variadic_argument" && values.next().is_none()
}

// The grammar reads the receiver as a function type and the method name as its result.
fn method_start(node: Node) -> Option<(Node, Node)> {
    match node.kind() {
        "type_arguments" => Some((method_result(node)?, node.child(0)?)),
        "type_instantiation_expression" => {
            let function = node.child(0)?;
            if function.kind() != "function_type" {
                return None;
            }
            Some((function.child_by_field_name("result")?, node.child(1)?))
        }
        _ => None,
    }
}

fn method_parameters(root: Node, code: &str, node: Node) -> Option<Range<usize>> {
    let (name, open) = method_start(node)?;
    let params = next_token(root, code, node.end_byte())?;
    // A newline after the name or closing bracket would insert a semicolon.
    (open.kind() == "["
        && params.kind() == "("
        && name.end_position().row == open.start_position().row
        && node.end_position().row == params.start_position().row)
        .then_some(open.start_byte()..node.end_byte())
}

fn method_result(args: Node) -> Option<Node> {
    let result = args.parent()?;
    if result.parent()?.kind() != "function_type" {
        return None;
    }
    result.child_by_field_name("type")
}

// Ask the Go grammar to check the entire erased list as ordinary function type parameters.
fn complete_parameters(list: &str) -> bool {
    let prefix = "package p\nfunc f";
    let source = format!("{prefix}{list}() {{}}\n");
    let Ok(ast) = Ast::parse(Source::new(LANG::Go, source.as_bytes())) else {
        return false;
    };
    let root = ast.as_tree_sitter().root_node();
    let range = prefix.len()..prefix.len() + list.len();
    let Some(n) = root.descendant_for_byte_range(range.start, range.end) else {
        return false;
    };
    !root.has_error() && n.kind() == "type_parameter_list" && n.byte_range() == range
}

pub(super) fn valid_method(method: Node, range: Range<usize>) -> bool {
    let (Some(name), Some(params)) = (
        method.child_by_field_name("name"),
        method.child_by_field_name("parameters"),
    ) else {
        return false;
    };
    method.kind() == "method_declaration"
        && name.end_byte() <= range.start
        && params.start_byte() >= range.end
}
