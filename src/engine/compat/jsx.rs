//! Purpose: Read bare ampersands in JSX text and quoted attributes.
//! Invariants: Preserve entities, operators and intersections. Check each replacement in the retry.
//! Verify: cargo test --locked --test parse_typescript

use super::{Change, Fill, Node};

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    let mut text_end = 0;
    for (pos, _) in code.match_indices('&') {
        if pos >= text_end {
            let Some(token) = root.descendant_for_byte_range(pos, pos + 1) else {
                continue;
            };
            let Some(end) = run_end(root, token, code) else {
                continue;
            };
            text_end = end;
        }
        if !entity(&code[pos + 1..]) {
            changes.push((pos, Change::Fill(Fill::JsxAmpersand, 1)));
        }
    }
}

// Recovery can split one run of text into several binary expressions.
fn run_end(root: Node, token: Node, code: &str) -> Option<usize> {
    if !matches!(token.kind(), "&" | "&&") {
        return None;
    }
    let pos = token.start_byte();
    let before = root.descendant_for_byte_range(pos.saturating_sub(1), pos);
    if before.as_ref().map(Node::kind) == Some("jsx_text") {
        let text = before?;
        if assertion_text(text, code) {
            return None;
        }
        let start = token.end_byte();
        let offset = code[start..].find(['<', '{', '}'])?;
        return Some(start + offset);
    }
    rejected(token, code).then_some(token.end_byte())
}

// An unmatched <any> can make the rest of a statement look like JSX text.
fn assertion_text(text: Node, code: &str) -> bool {
    let Some(tag) = text.prev_sibling() else {
        return false;
    };
    tag.kind() == "jsx_opening_element"
        && &code[tag.byte_range()] == "<any>"
        && tag.parent().as_ref().is_some_and(Node::is_error)
}

fn entity(tail: &str) -> bool {
    let mut bytes = tail.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if first != b'#' && !first.is_ascii_alphabetic() {
        return false;
    }
    for byte in bytes {
        if !byte.is_ascii_alphanumeric() {
            return byte == b';';
        }
    }
    false
}

// Recovery can read text after a JSX expression as && with a missing left operand.
fn rejected(token: Node, code: &str) -> bool {
    let Some(parent) = token.parent() else {
        return false;
    };
    let owner = parent.parent();
    if parent.is_error()
        && matches!(
            owner.as_ref().map(Node::kind),
            Some("jsx_element" | "string")
        )
    {
        return true;
    }
    let missing_left = token.prev_sibling().as_ref().is_some_and(Node::is_missing);
    (parent.is_error() || missing_left) && code[..token.start_byte()].trim_end().ends_with('}')
}

pub(super) fn valid(node: Node) -> bool {
    if node.kind() == "jsx_text" {
        return true;
    }
    let Some(string) = node.parent() else {
        return false;
    };
    node.kind() == "string_fragment"
        && string.kind() == "string"
        && string.parent().as_ref().map(Node::kind) == Some("jsx_attribute")
}

#[cfg(test)]
mod tests {
    use super::super::{apply, collect, parse};
    use big_code_analysis::{Ast, LANG, Source};

    #[test]
    fn discards_false_jsx_after_an_angle_assertion() {
        for expr in ["a & b", "a && b", "(a & b) && c"] {
            let code = format!("const a = <any>x; const y = {expr}; const b = <p>R&D</p>;");
            let (tree, labels) = parse("f.tsx", &code, LANG::Tsx).unwrap();
            assert_eq!(labels, ["tsx_angle_assertion", "jsx_ampersand"], "{code}");
            assert_eq!(tree.source(), code.as_bytes());
        }
    }

    #[test]
    fn keeps_operators_intersections_and_entities_in_mixed_jsx() {
        let code = "type T = A & B;\nfunction f(a: T, b: T) {\n  return a && b ? <p title='x&y=1'>R&D & friends &amp; {a & b}</p> : null;\n}";
        let lang = LANG::Tsx;
        let ast = Ast::parse(Source::new(lang, code.as_bytes())).unwrap();
        let edits = collect(ast.as_tree_sitter().root_node(), code, lang);
        let (adjusted, _) = apply(code, &edits);
        assert_eq!(
            adjusted,
            code.replace("x&y", "x+y").replace("R&D &", "R+D +")
        );
        let (tree, labels) = parse("f.tsx", code, lang).unwrap();
        assert_eq!(labels, ["jsx_ampersand"]);
        assert_eq!(tree.source(), code.as_bytes());
    }
}
