//! Purpose: Read nested type arguments on TypeScript and TSX template tags.
//! Invariants: The arguments must parse as one type list and the retry must call the adjacent tag.
//! Verify: cargo test --locked --test parse_templates

use super::{Ast, Change, Edits, Erased, Fill, LANG, Node, Parsed, Source, types};
use std::collections::BTreeMap;
use std::ops::Range;

// A nested instantiation can make the parser silently read the outer brackets as comparisons.
pub(super) fn collect(root: Node, code: &str, edits: &mut Edits) {
    let mut tags = BTreeMap::new();
    let mut openings = Vec::new();
    let mut last_open = 0;
    for (pos, _) in code.match_indices(['<', '>']) {
        let Some(token) = root.descendant_for_byte_range(pos, pos + 1) else {
            continue;
        };
        match token.kind() {
            "<" | "<<" => {
                openings.push((pos, token.start_position().row));
                last_open = pos;
            }
            ">" | ">>" | ">>>" => {
                if let Some((start, row)) = openings.pop()
                    && start < last_open
                    && let Some(template) =
                        candidate(root, code, start..pos + 1, row, &mut edits.erased)
                {
                    tags.insert(start, (pos + 1, template));
                }
            }
            _ => {}
        }
    }
    merge(edits, tags);
}

fn candidate(
    root: Node,
    code: &str,
    range: Range<usize>,
    row: usize,
    erased: &mut Erased,
) -> Option<usize> {
    let next = super::next_token(root, code, range.end)?;
    let template = types::template_at(root, next.start_byte())?;
    let start = range.start;
    let prev = root.descendant_for_byte_range(start.checked_sub(1)?, start)?;
    if prev.end_byte() != start || crate::syntax::comment(prev) {
        return None;
    }
    let probe = arguments(&code[range])?;
    erased.add_tag(probe, PREFIX.len(), start, row);
    Some(template.start_byte())
}

// The type probe already accounts for imports and comments inside the tag.
fn merge(edits: &mut Edits, ranges: BTreeMap<usize, (usize, usize)>) {
    if ranges.is_empty() {
        return;
    }
    for (pos, change) in std::mem::take(&mut edits.changes) {
        if let Some((_, (end, _))) = ranges.range(..=pos).next_back()
            && pos < *end
        {
            continue;
        }
        edits.changes.push((pos, change));
    }
    for (start, (end, template)) in ranges {
        let tag = Fill::TaggedTemplate(Tag::Probed(template));
        edits.changes.push((start, Change::Fill(tag, end - start)));
    }
}

const PREFIX: &str = "type T = Tag";

fn parse_type(text: &str) -> Result<Ast, big_code_analysis::MetricsError> {
    Ast::parse(Source::new(LANG::Typescript, text.as_bytes()))
}

fn arguments(text: &str) -> Option<Parsed> {
    let code = format!("{PREFIX}{text}");
    let ast = parse_type(&code).ok()?;
    let root = ast.as_tree_sitter().root_node();
    let mut edits = Edits::default();
    types::imports(root, &code, &mut edits.changes).ok()?;
    let probe = match super::probe(root, &code, &mut edits.changes, parse_type) {
        Some((retry, labels)) => Parsed::adapted(root, retry, &code, edits, labels).ok()?,
        None => Parsed::original(ast),
    };
    let root = probe.ast.as_tree_sitter().root_node();
    let args = root.descendant_for_byte_range(PREFIX.len(), code.len())?;
    (!root.has_error()
        && args.kind() == "type_arguments"
        && args.byte_range() == (PREFIX.len()..code.len()))
        .then_some(probe)
}

#[derive(Clone, Copy)]
pub(super) enum Tag {
    Parsed,
    Probed(usize),
}

impl Tag {
    pub(super) fn valid(self, call: Node, range: Range<usize>) -> bool {
        let (Some(tag), Some(args)) = (
            call.child_by_field_name("function"),
            call.child_by_field_name("arguments"),
        ) else {
            return false;
        };
        if call.kind() != "call_expression" || args.kind() != "template_string" {
            return false;
        }
        match self {
            Self::Parsed => tag.end_byte() <= range.start && args.start_byte() >= range.end,
            Self::Probed(template) => {
                tag.end_byte() == range.start && args.start_byte() == template
            }
        }
    }
}
