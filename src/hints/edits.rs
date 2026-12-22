//! Purpose: Measure a statement alone and the function left after its removal.
//! Invariants: Blanking preserves byte offsets and line breaks. Both edits must parse.
//! Verify: cargo test --locked --test hints

use super::{Hint, Measures};
use crate::engine::measure_edit;
use big_code_analysis::tree_sitter::{Node, Point};
use std::borrow::Cow;
use std::ops::Range;

// Twenty candidates can require forty parses, even when compaction saves few bytes.
const MAX_EDIT_BYTES: usize = 16 * 1024;

fn blank(bytes: &mut [u8]) {
    for byte in bytes {
        if !matches!(*byte, b'\n' | b'\r') {
            *byte = b' ';
        }
    }
}

fn container(n: Node) -> bool {
    matches!(
        n.kind(),
        "program"
            | "source_file"
            | "module"
            | "translation_unit"
            | "compilation_unit"
            | "class_body"
            | "declaration_list"
            | "field_declaration_list"
            | "block"
            | "statement_block"
            | "compound_statement"
            | "statement_list"
            | "constructor_body"
    )
}

fn delimited(node: Node, left: &str, right: &str) -> Option<Range<usize>> {
    let open = node.child(0)?;
    let close = node.child(node.child_count() as u32 - 1)?;
    (open.kind() == left && close.kind() == right).then_some(open.end_byte()..close.start_byte())
}

fn list_siblings(parent: Node, child: Node, ranges: &mut Vec<(usize, usize)>) {
    let interior = match parent.kind() {
        "array" => delimited(parent, "[", "]"),
        "object" => delimited(parent, "{", "}"),
        "arguments" => delimited(parent, "(", ")"),
        _ => None,
    };
    let Some(list) = interior else {
        return;
    };
    // Keep the entire entry, including its key, and cut the commas on both sides.
    if list.start < child.start_byte() {
        ranges.push((list.start, child.start_byte()));
    }
    if child.end_byte() < list.end {
        ranges.push((child.end_byte(), list.end));
    }
}

fn siblings(root: Node) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut child = root;
    while let Some(parent) = child.parent() {
        if container(parent) {
            for sibling in parent.named_children(&mut parent.walk()) {
                if sibling != child && sibling.kind() != "package_clause" {
                    ranges.push((sibling.start_byte(), sibling.end_byte()));
                }
            }
        } else {
            list_siblings(parent, child, &mut ranges);
        }
        child = parent;
    }
    ranges.sort_unstable();
    ranges
}

pub(super) struct Isolated<'a> {
    code: Cow<'a, str>,
    start: Point,
    removed_before: usize,
}

impl Isolated<'_> {
    fn local(&self, range: Range<usize>) -> Range<usize> {
        range.start - self.removed_before..range.end - self.removed_before
    }
}

fn compact<'a>(root: Node, code: &'a str) -> Option<Isolated<'a>> {
    let ranges = siblings(root);
    if ranges.is_empty() {
        return None;
    }
    let mut trimmed = String::new();
    let mut cursor = 0;
    let mut removed_before = 0;
    for (start, end) in ranges {
        trimmed.push_str(&code[cursor..start]);
        // Rust doc comments include the newline before the next declaration.
        cursor = end - usize::from(code[start..end].ends_with('\n'));
        if end <= root.start_byte() {
            removed_before += cursor - start;
        }
    }
    trimmed.push_str(&code[cursor..]);
    let prefix = &trimmed[..root.start_byte() - removed_before];
    let row = prefix.matches('\n').count();
    let column = prefix.rsplit('\n').next().unwrap_or_default().len();
    Some(Isolated {
        code: Cow::Owned(trimmed),
        start: Point::new(row, column),
        removed_before,
    })
}

pub(super) fn isolate<'a>(hint: &Hint, root: Node, code: &'a str) -> Option<Isolated<'a>> {
    if let Some(source) = compact(root, code)
        && source.code.len() <= MAX_EDIT_BYTES
        && measure_edit(hint, source.start, &source.code) == Some(hint.measures)
    {
        return Some(source);
    }
    (code.len() <= MAX_EDIT_BYTES).then_some(Isolated {
        code: Cow::Borrowed(code),
        start: root.start_position(),
        removed_before: 0,
    })
}

fn interior(body: Node, python: bool) -> Option<Range<usize>> {
    if python {
        return Some(body.byte_range());
    }
    delimited(body, "{", "}")
}

pub(super) fn measure(
    hint: &Hint,
    source: &Isolated,
    body: Node,
    block: Node,
    python: bool,
) -> Option<(Measures, Measures)> {
    let range = source.local(interior(body, python)?);
    let block = source.local(block.byte_range());
    let mut bytes = source.code.as_bytes().to_vec();
    let statement = &mut bytes[block.clone()];
    blank(statement);
    let placeholder = if python { b"pass".as_slice() } else { b";" };
    statement
        .get_mut(..placeholder.len())?
        .copy_from_slice(placeholder);
    let remaining = measure_edit(hint, source.start, str::from_utf8(&bytes).ok()?)?;

    bytes[block.clone()].copy_from_slice(&source.code.as_bytes()[block.clone()]);
    blank(&mut bytes[range.start..block.start]);
    blank(&mut bytes[block.end..range.end]);
    let extracted = measure_edit(hint, source.start, str::from_utf8(&bytes).ok()?)?;
    Some((remaining, extracted))
}

#[test]
fn compact_preserves_the_newline_in_a_rust_doc_comment() {
    use big_code_analysis::{Ast, LANG, Source};

    let code = "fn prior() {\n}\n    /// Café\nfn f() {}\n";
    let ast = Ast::parse(Source::new(LANG::Rust, code.as_bytes())).unwrap();
    let root = ast.as_tree_sitter().root_node();
    let function = root.named_child(2).unwrap();
    let source = compact(function, code).unwrap();
    assert_eq!(source.code, "\n    \nfn f() {}\n");
    assert_eq!(source.start, Point::new(2, 0));
    assert_eq!(
        &source.code[source.local(function.byte_range())],
        "fn f() {}"
    );
}
