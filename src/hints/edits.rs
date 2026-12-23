//! Purpose: Measure a statement alone and the function left after its removal.
//! Invariants: Blanking preserves byte offsets and line breaks. Both edits must parse.
//! Verify: cargo test --locked --test hints

use super::{Hint, Measures};
use crate::engine::measure_edit;
use big_code_analysis::tree_sitter::{Node, Point, TreeCursor};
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

struct Frame<'a> {
    node: Node<'a>,
    interior: Option<Range<usize>>,
    package: Option<Range<usize>>,
}

impl<'a> Frame<'a> {
    fn new(node: Node<'a>) -> Self {
        let interior = match node.kind() {
            "array" => delimited(node, "[", "]"),
            "object" => delimited(node, "{", "}"),
            "arguments" => delimited(node, "(", ")"),
            _ if container(node) => statements(node),
            _ => None,
        };
        let package = package_clause(node);
        Self {
            node,
            interior,
            package,
        }
    }

    fn cuts(&self, child: Node, python: bool, cuts: &mut Vec<Cut>) {
        let Some(list) = &self.interior else {
            return;
        };
        let mut start = list.start;
        if let Some(package) = &self.package {
            if start < package.start {
                cuts.push(Cut::new(start..package.start, false));
            }
            start = package.end;
        }
        // Keep the entire entry, including its key, and cut the commas on both sides.
        if start < child.start_byte() {
            cuts.push(self.prefix(start, child, python));
        }
        if child.end_byte() < list.end {
            let newline =
                container(self.node) && child.end_position().row < self.node.end_position().row;
            cuts.push(Cut::new(child.end_byte()..list.end, newline));
        }
    }

    fn prefix(&self, start: usize, child: Node, python: bool) -> Cut {
        let line = child.start_byte() - child.start_position().column;
        // Rust doc comments include the newline before the next declaration.
        let newline = container(self.node) && (line > start || self.package.is_some());
        let end = if newline && python && self.node.kind() == "block" {
            line
        } else {
            child.start_byte()
        };
        Cut::new(start..end, newline)
    }
}

fn package_clause(node: Node) -> Option<Range<usize>> {
    if node.kind() != "source_file" {
        return None;
    }
    for child in node.named_children(&mut node.walk()) {
        if !crate::syntax::comment(child) {
            return (child.kind() == "package_clause").then_some(child.byte_range());
        }
    }
    None
}

fn statements(node: Node) -> Option<Range<usize>> {
    let first = node.named_child(0)?;
    let last = node.named_child(node.named_child_count() as u32 - 1)?;
    Some(first.start_byte()..last.end_byte())
}

struct Cut {
    range: Range<usize>,
    newline: bool,
}

impl Cut {
    fn start(&self) -> usize {
        self.range.start
    }

    fn removed(&self) -> usize {
        self.range.len() - usize::from(self.newline)
    }

    fn new(range: Range<usize>, newline: bool) -> Self {
        Self { range, newline }
    }
}

// The engine visits functions in source order. Keep the cursor between functions
// so reaching a method never requires a fresh search through earlier methods.
pub(super) struct Path<'a> {
    pub(super) language: &'a str,
    cursor: TreeCursor<'a>,
    parents: Vec<Frame<'a>>,
}

impl<'a> Path<'a> {
    pub(super) fn new(mut node: Node<'a>, language: &'a str) -> Self {
        while let Some(parent) = node.parent() {
            node = parent;
        }
        Self {
            language,
            cursor: node.walk(),
            parents: Vec::new(),
        }
    }

    fn seek(&mut self, root: Node) -> Option<()> {
        while self.cursor.node() != root {
            let node = self.cursor.node();
            if node.byte_range().contains(&root.start_byte()) && self.cursor.goto_first_child() {
                self.parents.push(Frame::new(node));
                continue;
            }
            while !self.cursor.goto_next_sibling() {
                self.parents.pop()?;
                self.cursor.goto_parent();
            }
        }
        Some(())
    }

    fn sibling_cuts(&mut self, root: Node) -> Option<Vec<Cut>> {
        self.seek(root)?;
        let mut cuts = Vec::new();
        let mut child = root;
        for parent in self.parents.iter().rev() {
            parent.cuts(child, self.language == "python", &mut cuts);
            child = parent.node;
        }
        cuts.sort_unstable_by_key(Cut::start);
        Some(cuts)
    }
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

fn compact<'a>(path: &mut Path, root: Node, code: &'a str) -> Option<Isolated<'a>> {
    let ranges = path.sibling_cuts(root)?;
    if ranges.is_empty() {
        return None;
    }
    let removed: usize = ranges.iter().map(Cut::removed).sum();
    let size = code.len() - removed;
    if size > MAX_EDIT_BYTES {
        return None;
    }
    let mut trimmed = String::with_capacity(size);
    let mut cursor = 0;
    let mut removed_before = 0;
    for Cut { range, newline } in ranges {
        trimmed.push_str(&code[cursor..range.start]);
        if newline {
            trimmed.push('\n');
        }
        cursor = range.end;
        if cursor <= root.start_byte() {
            removed_before = cursor - trimmed.len();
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

pub(super) fn isolate<'a>(
    path: &mut Path,
    hint: &Hint,
    root: Node,
    code: &'a str,
) -> Option<Isolated<'a>> {
    if let Some(source) = compact(path, root, code)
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
    // Both the original and a validated compact copy have the hint's measurements.
    let extracted = if bytes == source.code.as_bytes() {
        hint.measures
    } else {
        measure_edit(hint, source.start, str::from_utf8(&bytes).ok()?)?
    };
    Some((remaining, extracted))
}

#[test]
fn compact_preserves_the_newline_in_a_rust_doc_comment() {
    use big_code_analysis::{Ast, LANG, Source};

    let code = "fn prior() {\n}\n    /// Café\nfn f() {}\n";
    let ast = Ast::parse(Source::new(LANG::Rust, code.as_bytes())).unwrap();
    let root = ast.as_tree_sitter().root_node();
    let function = root.named_child(2).unwrap();
    let source = compact(&mut Path::new(function, "rust"), function, code).unwrap();
    assert_eq!(source.code, "\nfn f() {}\n");
    assert_eq!(source.start, Point::new(1, 0));
    assert_eq!(
        &source.code[source.local(function.byte_range())],
        "fn f() {}"
    );
}
