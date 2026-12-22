//! Purpose: Find reads that must see a repeated var initializer.
//! Invariants: The initializer can read the previous value. A branch can skip the write.
//! Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr081_var.py

use super::{Binding, field, intersects};
use big_code_analysis::tree_sitter::Node;
use std::ops::Range;

fn initialized_range(declarator: Node) -> Option<Range<usize>> {
    if declarator.kind() == "for_in_statement" {
        let iterable = declarator.child_by_field_name("right")?;
        return Some(iterable.end_byte()..declarator.end_byte());
    }
    declarator.child_by_field_name("value")?;
    let mut statement = declarator.parent()?;
    // A for initializer runs even when the loop body never runs.
    if field(statement, "initializer") {
        statement = statement.parent()?;
    }
    let end = match statement.parent() {
        Some(parent) if parent.kind() == "statement_block" => parent.end_byte(),
        _ => statement.end_byte(),
    };
    Some(declarator.end_byte()..end)
}

impl Binding<'_> {
    pub(super) fn bind(&mut self, at: usize, var: Option<Node>) {
        let repeated = self.declaration.is_some();
        self.declaration.get_or_insert(at);
        if let Some(node) = var {
            self.hoisted = true;
            let Some(range) = initialized_range(node) else {
                if repeated {
                    self.bare_redeclarations.push(at);
                }
                return;
            };
            self.initializers.push(range);
        }
        self.writes.push(at);
    }

    pub(super) fn restarts(&self, block: Range<usize>) -> bool {
        // A hoisted function can read the binding before its position in the source.
        if !self.captured_reads.is_empty() {
            return false;
        }
        // A read in a gap between initialized ranges can still see the incoming value.
        let mut covered = block.start;
        for range in &self.initializers {
            if !block.contains(&range.start) {
                continue;
            }
            if intersects(&self.reads, covered..range.start) {
                return false;
            }
            covered = covered.max(range.end);
        }
        covered > block.start && !intersects(&self.reads, covered..block.end)
    }

    pub(super) fn reads_on_next_iteration(&self, owner: Node, block: Node) -> bool {
        if !self.hoisted {
            return intersects(&self.reads, owner.byte_range());
        }
        let body = owner.child_by_field_name("body").unwrap_or(block);
        if repeats_before(&self.reads, owner, body) {
            return true;
        }
        let start = match owner.child_by_field_name("right") {
            Some(iterable) => iterable.end_byte(),
            None => body.start_byte(),
        };
        let pass = start..block.end_byte();
        intersects(&self.reads, pass.clone()) && !self.restarts(pass)
    }
}

pub(super) fn repeats_before(positions: &[usize], owner: Node, block: Node) -> bool {
    // The loop evaluates its iterable once, but destructuring defaults run on every pass.
    let once = match owner.kind() {
        "for_statement" => owner
            .child_by_field_name("initializer")
            .or(owner.child_by_field_name("right")),
        "for_in_statement" => owner.child_by_field_name("right"),
        _ => None,
    };
    let prefix = owner.start_byte()..block.start_byte();
    match once {
        Some(node) => {
            intersects(positions, prefix.start..node.start_byte())
                || intersects(positions, node.end_byte()..prefix.end)
        }
        None => intersects(positions, prefix),
    }
}
