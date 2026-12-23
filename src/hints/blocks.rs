//! Purpose: Find complete statements and check where their control transfers go.
//! Invariants: Traversal stops at nested functions. Equal lengths keep source order.
//! Verify: cargo test --locked --test hints

use super::values;
use crate::{engine::Index, syntax};
use big_code_analysis::tree_sitter::{Node, TreeCursor};
use std::cmp::Reverse;
use std::collections::BTreeSet;

pub(super) fn nested(node: Node, index: &Index) -> bool {
    index.boundaries.contains(&node.id())
        || matches!(
            node.kind(),
            "arrow_function"
                | "function_expression"
                | "generator_function"
                | "lambda"
                | "lambda_expression"
                | "closure_expression"
                | "func_literal"
                | "anonymous_method_expression"
        )
}

pub(super) fn is_loop(node: Node) -> bool {
    matches!(
        node.kind(),
        "for_statement"
            | "for_in_statement"
            | "for_expression"
            | "for_range_loop"
            | "enhanced_for_statement"
            | "foreach_statement"
            | "for_each_statement"
            | "while_statement"
            | "while_expression"
            | "loop_expression"
            | "do_statement"
    )
}

pub(super) fn sequence(node: Node) -> bool {
    matches!(
        node.kind(),
        "block"
            | "statement_block"
            | "compound_statement"
            | "statement_list"
            | "constructor_body"
            | "switch_section"
            | "switch_case"
            | "switch_default"
            | "switch_block_statement_group"
            | "case_statement"
    )
}

fn statement(node: Node, parent: Node) -> bool {
    if sequence(parent) {
        return !matches!(
            node.kind(),
            "statement_list" | "case_statement" | "switch_section"
        );
    }
    node.kind().ends_with("_statement")
        && (is_loop(parent)
            || matches!(
                parent.kind(),
                "if_statement" | "else_clause" | "labeled_statement"
            ))
}

fn consider<'a>(node: Node<'a>, parent: Node, out: &mut Vec<Node<'a>>) {
    if node.end_position().row < node.start_position().row + 2 || !statement(node, parent) {
        return;
    }
    const LIMIT: usize = 20;
    let key = longest_first(&node);
    let mut at = out.len();
    while at > 0 && longest_first(&out[at - 1]) > key {
        at -= 1;
    }
    if at < LIMIT {
        out.insert(at, node);
        out.truncate(LIMIT);
    }
}

pub(super) fn candidates<'a>(body: Node<'a>, index: &Index) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut cursor = body.walk();
    if !cursor.goto_first_child() {
        return out;
    }
    let mut parents = vec![(body, false)];
    loop {
        let node = cursor.node();
        let visit = node.is_named() && !nested(node, index);
        let control = visit && (syntax::is_control(node) || is_loop(node));
        if visit && cursor.goto_first_child() {
            parents.push((node, control));
            continue;
        }
        if !advance(&mut cursor, &mut parents, control, &mut out) {
            return out;
        }
    }
}

// Finish each subtree before passing its control flow up to its parent.
fn advance<'a>(
    cursor: &mut TreeCursor<'a>,
    parents: &mut Vec<(Node<'a>, bool)>,
    mut control: bool,
    out: &mut Vec<Node<'a>>,
) -> bool {
    while let Some((parent, contains_control)) = parents.last_mut() {
        if control {
            consider(cursor.node(), *parent, out);
            *contains_control = true;
        }
        if cursor.goto_next_sibling() {
            return true;
        }
        control = *contains_control;
        parents.pop();
        cursor.goto_parent();
    }
    false
}

pub(super) fn starts_on_else_if(mut block: Node) -> bool {
    // C and C++ can also propose the compound statement on the same line as the branch.
    let row = block.start_position().row;
    while block.start_position().row == row {
        if syntax::is_else_if(block) {
            return true;
        }
        let Some(parent) = block.parent() else {
            break;
        };
        block = parent;
    }
    false
}

fn longest_first(node: &Node) -> (Reverse<usize>, usize) {
    (
        Reverse(node.end_position().row - node.start_position().row),
        node.start_byte(),
    )
}

fn label<'a>(node: Node, code: &'a str) -> Option<&'a str> {
    let id = node.named_child(0)?;
    let rust = is_loop(node) || node.kind().ends_with("_expression");
    if rust && id.kind() != "label" {
        return None;
    }
    match id.kind() {
        "label" | "label_name" | "statement_identifier" | "identifier" => {
            Some(&code[id.byte_range()])
        }
        _ => None,
    }
}

fn jump_target(jump: Node, owner: Node, code: &str) -> bool {
    if jump.kind() == "try_expression" {
        return owner.kind() == "try_block";
    }
    if jump.kind() == "yield_statement" {
        return owner.kind() == "switch_expression";
    }
    if let Some(target) = label(jump, code) {
        return (owner.kind() == "labeled_statement" || is_loop(owner))
            && label(owner, code) == Some(target);
    }
    is_loop(owner)
        || jump.kind().starts_with("break")
            && matches!(
                owner.kind(),
                "switch_statement"
                    | "switch_expression"
                    | "expression_switch_statement"
                    | "type_switch_statement"
                    | "select_statement"
            )
}

fn stays_inside(node: Node, block: Node, code: &str) -> bool {
    let mut child = node;
    while child != block {
        let Some(owner) = child.parent() else {
            return false;
        };
        if jump_target(node, owner, code) {
            return true;
        }
        child = owner;
    }
    false
}

fn escapes(node: Node, block: Node, code: &str) -> bool {
    match node.kind() {
        "yield" | "yield_expression" => true,
        "yield_statement"
        | "break_statement"
        | "break_expression"
        | "continue_statement"
        | "continue_expression" => !stays_inside(node, block, code),
        _ => false,
    }
}

fn early_return(node: Node, block: Node, code: &str) -> bool {
    match node.kind() {
        "return_statement" | "return_expression" => true,
        "try_expression" => !stays_inside(node, block, code),
        _ => false,
    }
}

pub(super) fn returns(block: Node, code: &str, index: &Index) -> Option<bool> {
    let returns = control_flow(block, code, index)?;
    (!values::needs_later_declaration(block, code, index)).then_some(returns)
}

fn control_flow(block: Node, code: &str, index: &Index) -> Option<bool> {
    let mut returns = false;
    let mut jumps = BTreeSet::new();
    let mut labels = BTreeSet::new();
    let mut stack = vec![block];
    while let Some(node) = stack.pop() {
        if nested(node, index) {
            continue;
        }
        match node.kind() {
            "async_block" | "gen_block" => continue,
            "labeled_statement" => {
                labels.insert(label(node, code)?);
            }
            "goto_statement" => {
                jumps.insert(label(node, code)?);
            }
            _ if escapes(node, block, code) => return None,
            _ => returns |= early_return(node, block, code),
        }
        stack.extend(node.named_children(&mut node.walk()));
    }
    jumps.is_subset(&labels).then_some(returns)
}
