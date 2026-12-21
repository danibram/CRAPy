//! Purpose: Measure a statement alone and the function left after its removal.
//! Invariants: Blanking preserves byte offsets and line breaks. Both edits must parse.
//! Verify: cargo test --locked --test hints

use super::{Hint, Measures};
use crate::measure_source;
use big_code_analysis::tree_sitter::Node;
use std::borrow::Cow;
use std::ops::Range;

fn blank(bytes: &mut [u8]) {
    for byte in bytes {
        if !matches!(*byte, b'\n' | b'\r') {
            *byte = b' ';
        }
    }
}

fn read(hint: &Hint, column: usize, code: &str) -> Option<Measures> {
    let file = measure_source(&hint.file, code).ok()?;
    for f in &file.functions {
        let Some((start, _)) = f.span_columns else {
            continue;
        };
        if start == column && f.line == hint.line && f.name == hint.function {
            return Some(f.into());
        }
    }
    None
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

pub(super) fn isolate<'a>(hint: &Hint, root: Node, code: &'a str) -> Cow<'a, str> {
    let mut source = Cow::Borrowed(code.as_bytes());
    let mut child = root;
    while let Some(parent) = child.parent() {
        if container(parent) {
            for sibling in parent.named_children(&mut parent.walk()) {
                if sibling != child && sibling.kind() != "package_clause" {
                    blank(&mut source.to_mut()[sibling.byte_range()]);
                }
            }
        }
        child = parent;
    }
    if let Cow::Owned(bytes) = source
        && let Ok(trimmed) = String::from_utf8(bytes)
        && read(hint, root.start_position().column, &trimmed) == Some(hint.measures)
    {
        return Cow::Owned(trimmed);
    }
    Cow::Borrowed(code)
}

fn interior(body: Node, python: bool) -> Option<Range<usize>> {
    if python {
        return Some(body.byte_range());
    }
    let open = body.child(0)?;
    let close = body.child(body.child_count() as u32 - 1)?;
    (open.kind() == "{" && close.kind() == "}").then_some(open.end_byte()..close.start_byte())
}

pub(super) fn measure(
    hint: &Hint,
    source: &str,
    body: Node,
    block: Node,
    python: bool,
) -> Option<(Measures, Measures)> {
    let column = body.parent()?.start_position().column;
    let range = interior(body, python)?;
    let mut bytes = source.as_bytes().to_vec();
    let statement = &mut bytes[block.byte_range()];
    blank(statement);
    let placeholder = if python { b"pass".as_slice() } else { b";" };
    statement
        .get_mut(..placeholder.len())?
        .copy_from_slice(placeholder);
    let remaining = read(hint, column, str::from_utf8(&bytes).ok()?)?;

    bytes[block.byte_range()].copy_from_slice(&source.as_bytes()[block.byte_range()]);
    blank(&mut bytes[range.start..block.start_byte()]);
    blank(&mut bytes[block.end_byte()..range.end]);
    let extracted = read(hint, column, str::from_utf8(&bytes).ok()?)?;
    Some((remaining, extracted))
}
