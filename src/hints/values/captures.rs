//! Purpose: Reject extractions that would freeze a value read by a closure.
//! Invariants: Only writes to the same binding outside the candidate can invalidate a capture.
//! Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr088_captures.py

use super::{Binding, intersects, is_loop, repeated::repeats_before};
use big_code_analysis::tree_sitter::Node;

impl Binding<'_> {
    pub(super) fn capture_can_change(&self, block: Node, language: &str) -> bool {
        matches!(language, "javascript" | "typescript" | "tsx" | "python")
            && intersects(&self.captured_reads, block.byte_range())
            && self.changes_after(block, language == "python")
    }

    fn changes_after(&self, block: Node, python: bool) -> bool {
        let Some(&last) = self.writes.last() else {
            return false;
        };
        last >= block.end_byte()
            || matches!(self.first_captured_write, Some(pos) if pos < block.start_byte())
            || self.written_on_next_iteration(block, python)
    }

    fn written_on_next_iteration(&self, block: Node, python: bool) -> bool {
        let mut child = block;
        while let Some(owner) = child.parent() {
            // JavaScript gives loop-scoped bindings a fresh value on each pass.
            if owner.kind() == "function_definition"
                || owner.end_byte() > self.end
                || (!python && owner.end_byte() == self.end)
            {
                break;
            }
            // The caller can repeat a write before the next call to the helper.
            if is_loop(owner)
                && child.kind() != "else_clause"
                && repeats_before(&self.writes, owner, block)
            {
                return true;
            }
            child = owner;
        }
        false
    }
}
