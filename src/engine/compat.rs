//! Purpose: Retry rejected TypeScript, TSX and Rust syntax once.
//! Invariants: Edits preserve byte offsets and must match the expected nodes in a clean tree.
//! Verify: cargo test --locked --test type_variance --test cli

mod using_name;
mod variance;

use big_code_analysis::{Ast, LANG, Source, tree_sitter::Node};

#[derive(Clone, Copy)]
enum Change {
    TypeExport,
    TsxAny,
    Variance { spaces: &'static str, name: usize },
    UsingName([u8; 5]),
    Signature,
    MacroToken,
    MacroSpace(usize),
}

impl Change {
    fn label(self) -> &'static str {
        match self {
            Self::TypeExport => "typescript_type_export",
            Self::TsxAny => "tsx_angle_assertion",
            Self::Variance { .. } => "typescript_variance",
            Self::UsingName(_) => "typescript_using_name",
            Self::Signature => "typescript_call_signatures",
            Self::MacroToken => "rust_macro_punctuation",
            Self::MacroSpace(_) => "rust_macro_spacing",
        }
    }

    fn replacement(&self) -> &str {
        match self {
            Self::TypeExport => "    ",
            Self::TsxAny => "!    ",
            Self::Variance { spaces, .. } => spaces,
            Self::UsingName(name) => str::from_utf8(name).expect("ASCII identifier"),
            Self::Signature => ";",
            Self::MacroToken => "@",
            Self::MacroSpace(_) => " ",
        }
    }

    fn target_position(self, pos: usize) -> usize {
        match self {
            Self::MacroSpace(offset) => pos + offset,
            _ => pos,
        }
    }

    fn valid(self, root: Node, pos: usize) -> bool {
        let pos = self.target_position(pos);
        let Some(n) = root.descendant_for_byte_range(pos, pos + self.replacement().len()) else {
            return false;
        };
        match self {
            Self::TypeExport => valid_type_export(n),
            Self::TsxAny => valid_tsx_assertion(n, pos),
            Self::Variance { name, .. } => variance::valid(n, pos, name),
            Self::UsingName(_) => using_name::valid(n, pos),
            Self::Signature => {
                n.kind() == ";"
                    && n.parent()
                        .is_some_and(|p| matches!(p.kind(), "interface_body" | "object_type"))
                    && n.next_named_sibling()
                        .is_some_and(|s| s.kind() == "call_signature")
            }
            Self::MacroToken => valid_macro_token(n),
            Self::MacroSpace(_) => {
                n.kind() == "metavariable"
                    && n.start_byte() == pos
                    && n.parent().is_some_and(|p| {
                        matches!(p.kind(), "token_binding_pattern" | "token_repetition")
                    })
            }
        }
    }
}

fn valid_macro_token(n: Node) -> bool {
    n.kind() == "@" && in_macro(n)
}

// TSX parses <any> as an opening tag. Retry only unmatched tags inside a parse error.
// A unary operator keeps the operand and all original byte offsets in the retry.
fn tsx_assertions(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("<any>") {
        let Some(tag) = root.descendant_for_byte_range(pos, pos + 5) else {
            continue;
        };
        if tag.kind() == "jsx_opening_element" && tag.parent().as_ref().is_some_and(Node::is_error)
        {
            changes.push((pos, Change::TsxAny));
        }
    }
}

fn valid_tsx_assertion(n: Node, pos: usize) -> bool {
    // After the first unmatched tag, JSX recovery can read literal text as more tags.
    if crate::syntax::comment(n) || n.kind() == "string_fragment" {
        return true;
    }
    n.kind() == "unary_expression"
        && n.start_byte() == pos
        && n.child_by_field_name("operator").as_ref().map(Node::kind) == Some("!")
}

fn valid_type_export(n: Node) -> bool {
    n.kind() == "export_statement" && n.child_by_field_name("source").is_some()
}

fn in_macro(n: Node) -> bool {
    n.parent()
        .is_some_and(|p| matches!(p.kind(), "token_tree" | "token_tree_pattern"))
}

fn signature_start(token: Node) -> bool {
    token.kind() == "<"
        && !matches!(
            token.parent().as_ref().map(Node::kind),
            Some("jsx_opening_element" | "jsx_self_closing_element")
        )
}

fn signatures(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t']);
        let pos = start + line.len() - text.len();
        if pos > start
            && text.starts_with('<')
            && let Some(token) = root.descendant_for_byte_range(pos, pos + 1)
            && signature_start(token)
        {
            changes.push((pos - 1, Change::Signature));
        }
        start += line.len();
    }
}

fn typescript_recovery(root: Node, code: &str, lang: LANG, changes: &mut Vec<(usize, Change)>) {
    signatures(root, code, changes);
    using_name::collect(root, code, changes);
    if lang == LANG::Tsx {
        tsx_assertions(root, code, changes);
    }
}

fn edits(root: Node, code: &str, lang: LANG) -> Vec<(usize, Change)> {
    let typescript = matches!(lang, LANG::Typescript | LANG::Tsx);
    let mut changes = Vec::new();
    let mut unresolved_typescript_error = false;
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        if typescript && variance::collect(n, code, &mut changes) {
            continue;
        }
        if n.is_error() || n.is_missing() {
            let text = &code[n.byte_range()];
            if typescript
                && text == "type"
                && n.parent().is_some_and(|p| p.kind() == "export_statement")
                && n.prev_sibling().is_some_and(|s| s.kind() == "export")
                && n.next_sibling().is_some_and(|s| s.kind() == "*")
            {
                changes.push((n.start_byte(), Change::TypeExport));
            } else if typescript {
                unresolved_typescript_error = true;
            } else if text == "$"
                && n.parent().is_some_and(|p| {
                    matches!(p.kind(), "token_repetition" | "token_repetition_pattern")
                })
                && let Some(next) = n.next_sibling().filter(|s| s.kind() == "identifier")
            {
                let gap = &code[n.end_byte()..next.start_byte()];
                if !gap.is_empty() && gap.bytes().all(|b| matches!(b, b' ' | b'\t')) {
                    changes.push((n.start_byte(), Change::MacroSpace(gap.len())));
                }
            } else if in_macro(n)
                && (text == "~"
                    || (text == "$"
                        && n.next_sibling()
                            .is_some_and(|s| matches!(s.kind(), ")" | "]" | "}"))))
            {
                changes.push((n.start_byte(), Change::MacroToken));
            }
        }
        pending.extend(n.children(&mut n.walk()).filter(|c| c.has_error()));
    }
    if unresolved_typescript_error {
        typescript_recovery(root, code, lang, &mut changes);
    }
    changes
}

fn apply(code: &str, changes: &[(usize, Change)]) -> (String, Vec<&'static str>) {
    let mut adjusted = code.to_owned();
    let mut labels = Vec::new();
    for &(pos, change) in changes {
        let text = change.replacement();
        adjusted.replace_range(pos..pos + text.len(), text);
        if let Change::MacroSpace(offset) = change {
            adjusted.replace_range(pos + offset..pos + offset + 1, "$");
        }
        if !labels.contains(&change.label()) {
            labels.push(change.label());
        }
    }
    (adjusted, labels)
}

pub(super) fn parse(
    name: &str,
    code: &str,
    lang: LANG,
) -> Result<(Ast, Vec<&'static str>), String> {
    let parse =
        |text: &str| Ast::parse(Source::new(lang, text.as_bytes()).with_name(Some(name.into())));
    let original = parse(code).map_err(|e| e.to_string())?;
    let root = original.as_tree_sitter().root_node();
    if !root.has_error() || !matches!(lang, LANG::Typescript | LANG::Tsx | LANG::Rust) {
        return Ok((original, Vec::new()));
    }
    let changes = edits(root, code, lang);
    if changes.is_empty() {
        return Ok((original, Vec::new()));
    }
    let (adjusted, labels) = apply(code, &changes);
    if let Ok(retry) = parse(&adjusted) {
        let tree = retry.as_tree_sitter().root_node();
        if !tree.has_error() && changes.iter().all(|&(pos, change)| change.valid(tree, pos)) {
            let ast = using_name::restore(retry, code, &changes)?;
            return Ok((ast, labels));
        }
    }
    Ok((original, Vec::new()))
}
