//! Purpose: Read import attributes on JavaScript and TypeScript re-exports.
//! Invariants: Each attribute needs a key and a quoted value. The export must keep its source.
//! Verify: cargo test --locked --test parse_typescript

use super::{Change, Fill, Node};

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("with") {
        if let Some(source_end) = source(root, pos)
            && let Some(end) = attributes_end(root, code, pos + 4)
        {
            changes.push((
                pos,
                Change::Fill(Fill::ExportAttributes(source_end), end - pos),
            ));
        }
    }
}

fn source(root: Node, pos: usize) -> Option<usize> {
    let keyword = root.descendant_for_byte_range(pos, pos + 4)?;
    if keyword.kind() != "with" || keyword.parent()?.kind() == "import_attribute" {
        return None;
    }
    source_end(keyword)
}

fn source_end(keyword: Node) -> Option<usize> {
    let previous = match keyword.prev_sibling() {
        Some(prev) => prev,
        None => keyword.parent()?.prev_sibling()?,
    };
    (previous.kind() == "string" && previous.prev_sibling()?.kind() == "from")
        .then_some(previous.end_byte())
}

pub(super) fn valid(root: Node, end: usize) -> bool {
    let Some(quote) = root.descendant_for_byte_range(end - 1, end) else {
        return false;
    };
    let Some(export) = quote.parent().as_ref().and_then(Node::parent) else {
        return false;
    };
    export.kind() == "export_statement"
        && export
            .child_by_field_name("source")
            .as_ref()
            .map(Node::end_byte)
            == Some(end)
}

// Recovery can split the clause across statements. Follow its tokens in source order.
fn next<'a>(root: Node<'a>, code: &str, mut pos: usize) -> Option<Node<'a>> {
    loop {
        pos = code.len() - code[pos..].trim_start().len();
        let token = root.descendant_for_byte_range(pos, pos + 1)?;
        if token.start_byte() != pos {
            return None;
        }
        if crate::syntax::comment(token) {
            pos = token.end_byte();
        } else if matches!(token.kind(), "'" | "\"") {
            let string = token.parent()?;
            return (string.kind() == "string" && !string.has_error()).then_some(string);
        } else {
            return Some(token);
        }
    }
}

fn key(node: Node, code: &str) -> bool {
    if node.kind() == "string" {
        return true;
    }
    let mut chars = code[node.byte_range()].chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_alphabetic() && !matches!(first, '_' | '$') {
        return false;
    }
    for c in chars {
        if !c.is_alphanumeric() && !matches!(c, '_' | '$') {
            return false;
        }
    }
    true
}

fn value_end(root: Node, code: &str, name: Node) -> Option<usize> {
    let colon = next(root, code, name.end_byte())?;
    let value = next(root, code, colon.end_byte())?;
    (key(name, code) && colon.kind() == ":" && value.kind() == "string").then_some(value.end_byte())
}

fn attributes_end(root: Node, code: &str, start: usize) -> Option<usize> {
    let mut token = next(root, code, start)?;
    if token.kind() != "{" {
        return None;
    }
    loop {
        let name = next(root, code, token.end_byte())?;
        if name.kind() == "}" {
            return Some(name.end_byte());
        }
        token = next(root, code, value_end(root, code, name)?)?;
        match token.kind() {
            "}" => return Some(token.end_byte()),
            "," => {}
            _ => return None,
        }
    }
}
