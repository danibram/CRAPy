//! Purpose: Retry repeated parameter attributes, struct pattern attributes and negative const arguments.
//! Invariants: Only complete attributes and signs on integer arguments may disappear.
//! Verify: cargo test --locked --test parse_recent

use super::{Ast, Blank, Change, LANG, Node, Source};

pub(super) fn collect(error: Node, text: &str, changes: &mut Vec<(usize, Change)>) {
    if let Some(kind) = rejected(error, text) {
        changes.push((error.start_byte(), Change::blank(kind, text.len())));
    } else if error.is_error() {
        patterns(error, changes);
    }
}

fn rejected(error: Node, text: &str) -> Option<Blank> {
    match error.parent()?.kind() {
        "type_arguments" if text == "-" => Some(Blank::RustNegative),
        "parameters" if text.starts_with('#') && attributes(text) => Some(Blank::RustParameter),
        _ => None,
    }
}

// Recovery sometimes reads #[b] #[c] as two slice patterns. Parse the rejected
// span on its own so a malformed attribute cannot vanish with the error.
fn attributes(text: &str) -> bool {
    let Ok(ast) = Ast::parse(Source::new(LANG::Rust, text.as_bytes())) else {
        return false;
    };
    let root = ast.as_tree_sitter().root_node();
    !root.has_error() && root.child_count() > 0 && root.children(&mut root.walk()).all(attribute)
}

fn attribute(node: Node) -> bool {
    node.kind() == "attribute_item"
}

fn following(owner: Node, pos: usize) -> Option<Node> {
    let mut child = owner.first_child_for_byte(pos)?;
    while crate::syntax::comment(child) {
        child = child.next_sibling()?;
    }
    Some(child)
}

pub(super) fn valid_negative(owner: Node, pos: usize) -> bool {
    owner.kind() == "type_arguments"
        && following(owner, pos).as_ref().map(Node::kind) == Some("integer_literal")
}

pub(super) fn valid_parameter(owner: Node, pos: usize) -> bool {
    let Some(next) = following(owner, pos) else {
        return false;
    };
    let parameter = if attribute(next) {
        following(owner, next.end_byte())
    } else if next.prev_sibling().is_some_and(attribute) {
        Some(next)
    } else {
        None
    };
    owner.kind() == "parameters"
        && matches!(
            parameter.as_ref().map(Node::kind),
            Some("parameter" | "self_parameter")
        )
}

// A broken pattern can end the ERROR at the opening brace or comma, leaving
// the attributes as siblings of the error instead of children.
fn patterns(error: Node, changes: &mut Vec<(usize, Change)>) {
    let mut field = false;
    for child in error.children(&mut error.walk()) {
        if field && pattern_attribute(child, changes) {
            continue;
        }
        field = matches!(child.kind(), "{" | ",");
    }
    if field {
        let mut next = error.next_sibling();
        while let Some(attr) = next {
            if !pattern_attribute(attr, changes) {
                break;
            }
            next = attr.next_sibling();
        }
    }
}

fn pattern_attribute(attr: Node, changes: &mut Vec<(usize, Change)>) -> bool {
    if !attribute(attr) || attr.has_error() {
        return false;
    }
    changes.push((
        attr.start_byte(),
        Change::blank(Blank::RustPattern, attr.byte_range().len()),
    ));
    true
}

pub(super) fn valid_pattern(owner: Node, pos: usize) -> bool {
    owner.kind() == "struct_pattern"
        && following(owner, pos).as_ref().map(Node::kind) == Some("field_pattern")
}
