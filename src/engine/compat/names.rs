//! Purpose: Read TypeScript names the grammar mistakes for keywords.
//! Invariants: Check each name in the retry. Assertions and runtime operators keep their meaning.
//! Verify: cargo test --locked --test parse_typescript_2 --test using_name

use super::{Change, Node, using_name};

#[derive(Clone, Copy)]
pub(super) enum Name {
    Using([u8; 5]),
    As,
    Unique,
    In,
}

impl Name {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Using(_) => "typescript_using_name",
            Self::As => "typescript_as_name",
            Self::Unique => "typescript_unique_name",
            Self::In => "typescript_in_property",
        }
    }

    pub(super) fn replacement(&self) -> &str {
        match self {
            Self::Using(name) => str::from_utf8(name).expect("ASCII identifier"),
            Self::As => "$s",
            Self::Unique => "$nique",
            Self::In => "$n",
        }
    }

    pub(super) fn valid(self, n: Node, pos: usize) -> bool {
        match self {
            Self::Using(_) => using_name::valid(n, pos),
            Self::As => variable(n, pos),
            Self::Unique => comparison_operand(n, pos),
            Self::In => property(n, pos),
        }
    }
}

fn previous(mut token: Node) -> Option<Node> {
    loop {
        token = token.prev_sibling()?;
        if !crate::syntax::comment(token) {
            return Some(token);
        }
    }
}

fn variable(n: Node, pos: usize) -> bool {
    if n.kind() != "identifier" || n.byte_range() != (pos..pos + 2) {
        return false;
    }
    let Some(parent) = n.parent() else {
        return false;
    };
    parent.kind() == "variable_declarator" && parent.child_by_field_name("name") == Some(n)
}

// The grammar accepts `const as` but can read `let as` as a type assertion.
pub(super) fn as_bindings(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("as") {
        let Some(n) = root.descendant_for_byte_range(pos, pos + 2) else {
            continue;
        };
        if misread_let(n, code) {
            changes.push((pos, Change::Name(Name::As)));
        }
    }
}

fn misread_let(n: Node, code: &str) -> bool {
    if n.kind() != "as" || !n.parent().as_ref().is_some_and(Node::has_error) {
        return false;
    }
    let Some(prev) = previous(n) else {
        return false;
    };
    &code[prev.byte_range()] == "let"
}

pub(super) fn unique_comparisons(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("unique") {
        if let Some(token) = root.descendant_for_byte_range(pos, pos + 6)
            && token.kind() == "unique symbol"
            && token.parent().as_ref().is_some_and(Node::is_error)
        {
            changes.push((pos, Change::Name(Name::Unique)));
        }
    }
}

fn comparison_operand(mut node: Node, pos: usize) -> bool {
    if node.kind() != "identifier" || node.byte_range() != (pos..pos + 6) {
        return false;
    }
    while let Some(parent) = node.parent() {
        if parent.start_byte() != pos {
            return parent.kind() == "binary_expression"
                && previous(node).as_ref().map(Node::kind) == Some("<");
        }
        node = parent;
    }
    false
}

pub(super) fn in_properties(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("in") {
        let tail = code[pos + 2..].trim_start();
        if !tail
            .strip_prefix('?')
            .unwrap_or(tail)
            .trim_start()
            .starts_with(':')
        {
            continue;
        }
        if let Some(n) = root.descendant_for_byte_range(pos, pos + 2)
            && n.byte_range() == (pos..pos + 2)
            && matches!(n.kind(), "identifier" | "statement_identifier" | "in")
        {
            changes.push((pos, Change::Name(Name::In)));
        }
    }
}

fn property(n: Node, pos: usize) -> bool {
    let Some(signature) = n.parent() else {
        return false;
    };
    if n.byte_range() != (pos..pos + 2) || signature.kind() != "property_signature" {
        return false;
    }
    let Some(prev) = previous(signature) else {
        return false;
    };
    if !prev.is_named() || prev.end_position().row >= n.start_position().row {
        return false;
    }
    signature.child_by_field_name("name") == Some(n)
        && signature.child_by_field_name("type").is_some()
        && matches!(
            signature.parent().as_ref().map(Node::kind),
            Some("interface_body" | "object_type")
        )
}
