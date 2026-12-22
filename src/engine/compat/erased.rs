//! Purpose: Recover source tokens that a successful retry replaced with spaces.
//! Invariants: Tokens stay in source order. Comments contribute only to the file's TODO count.
//! Verify: cargo test --locked --test parse_recent --test parse_typescript

use super::{Change, Fill, Node, tags::Tag, types};
use crate::syntax;
use std::collections::{BTreeMap, btree_map};
use std::iter::Peekable;
use std::ops::{Range, RangeInclusive};

#[derive(Default)]
pub(crate) struct Erased {
    tokens: BTreeMap<usize, Token>,
    pub(crate) comments: Vec<Range<usize>>,
    pub(crate) imports: Vec<Range<usize>>,
    pub(crate) exports: bool,
}

pub(crate) struct Token {
    pub(crate) bytes: Range<usize>,
    pub(crate) rows: RangeInclusive<usize>,
}

fn blank_range(tree: Node, pos: usize, change: Change) -> Option<Range<usize>> {
    if matches!(
        change,
        Change::Fill(Fill::TaggedTemplate(Tag::Probed(_)), _)
    ) || !change.replacement().trim().is_empty()
    {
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
    pub(super) fn collect(
        mut self,
        original: Node,
        retry: Node,
        changes: &[(usize, Change)],
    ) -> Self {
        let mut ranges = Vec::new();
        let mut exports = false;
        for &(pos, change) in changes {
            exports |= change.exported_import().is_some();
            if let Some(range) = blank_range(retry, pos, change) {
                ranges.push((range, change));
            }
        }
        ranges.sort_unstable_by_key(range_key);
        self.record_ranges(original, &ranges);
        self.exports = exports;
        self
    }

    // The type tree separates closing brackets that the expression tree joins into a shift.
    pub(super) fn add_tag(
        &mut self,
        probe: super::Parsed,
        prefix: usize,
        start: usize,
        row: usize,
    ) {
        let super::Parsed {
            ast, mut erased, ..
        } = probe;
        let range = prefix..ast.source().len();
        let change = Change::Fill(Fill::TaggedTemplate(Tag::Parsed), range.len());
        erased.record_ranges(ast.as_tree_sitter().root_node(), &[(range, change)]);
        for range in erased.comments {
            self.comments.push(relocate(range, prefix, start));
        }
        for range in erased.imports {
            self.imports.push(relocate(range, prefix, start));
        }
        for mut token in erased.tokens.into_values() {
            token.bytes = relocate(token.bytes, prefix, start);
            token.rows = row + token.rows.start()..=row + token.rows.end();
            self.tokens.insert(token.bytes.start, token);
        }
    }

    fn record_ranges(&mut self, original: Node, mut remaining: &[(Range<usize>, Change)]) {
        let mut stack = vec![original];
        while let Some(node) = stack.pop() {
            while let Some((range, _)) = remaining.first()
                && range.end <= node.start_byte()
            {
                remaining = &remaining[1..];
            }
            let Some((range, change)) = remaining.first() else {
                break;
            };
            if range.start >= node.end_byte() {
                continue;
            }
            if syntax::comment(node) || node.child_count() == 0 {
                self.record(node, range);
            } else {
                self.record_import(node, range, change);
                let base = stack.len();
                stack.extend(node.children(&mut node.walk()));
                stack[base..].reverse();
            }
        }
    }

    fn record_import(&mut self, node: Node, range: &Range<usize>, change: &Change) {
        if node.end_byte() > range.end {
            return;
        }
        // Only an import type edit confirms a call the first tree read as a runtime import.
        let source = match change {
            Change::Fill(Fill::ImportType, _) if node.kind() == "string" => Some(node),
            Change::Fill(Fill::TaggedTemplate(_), _) if node.kind() == "call_expression" => {
                syntax::import_type_source(node)
            }
            _ => None,
        };
        if let Some(source) = source
            && range.contains(&source.start_byte())
        {
            self.imports.push(source.byte_range());
        }
    }

    fn record(&mut self, node: Node, range: &Range<usize>) {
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

fn relocate(range: Range<usize>, prefix: usize, start: usize) -> Range<usize> {
    start + range.start - prefix..start + range.end - prefix
}

fn range_key((range, _): &(Range<usize>, Change)) -> (usize, usize) {
    (range.start, range.end)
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
