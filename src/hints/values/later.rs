//! Purpose: Reject extractions that need an uninitialized JavaScript or TypeScript binding.
//! Invariants: Only a declaration in an enclosing scope can prevent extraction.
//! Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr081_later.py

use super::{Locals, events, intersects};
use crate::{engine::Index, hints::blocks::nested};
use big_code_analysis::tree_sitter::Node;

fn later_sibling(mut child: Node) -> bool {
    while let Some(next) = child.next_named_sibling() {
        if matches!(
            next.kind(),
            "lexical_declaration" | "class_declaration" | "abstract_class_declaration"
        ) {
            return true;
        }
        child = next;
    }
    false
}

fn enclosing_scope<'a>(mut child: Node<'a>, index: &Index) -> Option<Node<'a>> {
    let mut outermost = None;
    while let Some(parent) = child.parent() {
        if nested(parent, index) {
            break;
        }
        if parent.kind() == "switch_body"
            || parent.kind() == "statement_block" && later_sibling(child)
        {
            outermost = Some(parent);
        }
        child = parent;
    }
    outermost
}

pub(in crate::hints) fn needs_later_declaration(block: Node, code: &str, index: &Index) -> bool {
    let Some(root) = enclosing_scope(block, index) else {
        return false;
    };
    // Lexical names shadow outer bindings from scope entry. Stop before a later
    // var initializer can turn an earlier use into a local declaration.
    let mut locals = Locals::default();
    for event in events::collect(root, code, index, false) {
        if event.at >= block.end_byte() {
            break;
        }
        locals.observe(event, root);
    }
    for binding in locals.bindings {
        if matches!(binding.declaration, Some(pos) if pos >= block.end_byte())
            && (intersects(&binding.reads, block.byte_range())
                || intersects(&binding.writes, block.byte_range()))
        {
            return true;
        }
    }
    false
}
