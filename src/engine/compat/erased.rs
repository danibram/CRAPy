//! Purpose: Recover source tokens that a successful retry replaced with spaces.
//! Invariants: Tokens stay in source order. Comments contribute only to the file's TODO count.
//! Verify: cargo test --locked --test parse_recent --test parse_typescript

use super::{Change, Fill, Node, types};
use crate::syntax;
use std::collections::{BTreeMap, btree_map};
use std::iter::Peekable;
use std::ops::{Range, RangeInclusive};

#[derive(Default)]
pub(crate) struct Erased {
    tokens: BTreeMap<usize, Token>,
    pub(crate) comments: Vec<Range<usize>>,
}

pub(crate) struct Token {
    pub(crate) bytes: Range<usize>,
    pub(crate) rows: RangeInclusive<usize>,
}

fn blank_range(tree: Node, pos: usize, change: Change) -> Option<Range<usize>> {
    if !change.replacement().trim().is_empty() {
        return None;
    }
    let end = pos + change.len();
    if matches!(change, Change::Fill(Fill::ImportType, _)) {
        return Some(pos + types::IMPORT.len()..end);
    }
    let owner = tree.descendant_for_byte_range(pos, end)?;
    // A replacement inside a surviving literal or comment still has its original text.
    (owner.child_count() > 0 && !syntax::comment(owner)).then_some(pos..end)
}

impl Erased {
    pub(super) fn collect(original: Node, retry: Node, changes: &[(usize, Change)]) -> Self {
        let mut ranges = Vec::new();
        for &(pos, change) in changes {
            if let Some(range) = blank_range(retry, pos, change) {
                ranges.push((range.start, range.end));
            }
        }
        ranges.sort_unstable();
        Self::from_ranges(original, &ranges)
    }

    fn from_ranges(original: Node, mut remaining: &[(usize, usize)]) -> Self {
        let mut erased = Self::default();
        let mut stack = vec![original];
        while let Some(node) = stack.pop() {
            while let Some((_, end)) = remaining.first()
                && *end <= node.start_byte()
            {
                remaining = &remaining[1..];
            }
            let Some(&(start, end)) = remaining.first() else {
                break;
            };
            if start >= node.end_byte() {
                continue;
            }
            if syntax::comment(node) || node.child_count() == 0 {
                erased.record(node, start..end);
            } else {
                let base = stack.len();
                stack.extend(node.children(&mut node.walk()));
                stack[base..].reverse();
            }
        }
        erased
    }

    fn record(&mut self, node: Node, range: Range<usize>) {
        if node.start_byte() < range.start
            || node.end_byte() > range.end
            || node.byte_range().is_empty()
        {
            return;
        }
        if syntax::comment(node) {
            self.comments.push(node.byte_range());
        } else {
            self.tokens.insert(
                node.start_byte(),
                Token {
                    bytes: node.byte_range(),
                    rows: node.start_position().row..=node.end_position().row,
                },
            );
        }
    }

    pub(crate) fn within(&self, root: Node) -> Cursor<'_> {
        Cursor(self.tokens.range(root.byte_range()).peekable())
    }
}

pub(crate) struct Cursor<'a>(Peekable<btree_map::Range<'a, usize, Token>>);

impl<'a> Cursor<'a> {
    pub(crate) fn next_before(&mut self, pos: usize) -> Option<&'a Token> {
        if self.0.peek()?.1.bytes.end > pos {
            return None;
        }
        Some(self.0.next()?.1)
    }

    pub(crate) fn skip_to(&mut self, pos: usize) {
        while self.next_before(pos).is_some() {}
    }
}
