//! Purpose: Retry rejected Go, TypeScript, JavaScript, JSX, TSX and Rust syntax once.
//! Invariants: Edits preserve byte offsets and must match the expected nodes in a clean tree.
//! Verify: cargo test --locked --test parse_typescript --test type_variance --test cli

mod attributes;
mod comparison;
mod go;
mod jsx;
mod names;
mod rust;
mod types;
mod using_name;
mod variance;

use big_code_analysis::{Ast, LANG, Source, tree_sitter::Node};

#[derive(Clone, Copy)]
enum Change {
    TsxAny,
    Variance { spaces: &'static str, name: usize },
    Name(names::Name),
    Signature,
    Fill(Fill, usize),
    MacroToken,
    MacroSpace(usize),
}

impl Change {
    fn blank(kind: Blank, len: usize) -> Self {
        Self::Fill(Fill::Blank(kind), len)
    }

    fn label(self) -> &'static str {
        match self {
            Self::TsxAny => "tsx_angle_assertion",
            Self::Variance { .. } => "typescript_variance",
            Self::Name(name) => name.label(),
            Self::Signature => "typescript_call_signatures",
            Self::Fill(kind, _) => kind.label(),
            Self::MacroToken => "rust_macro_punctuation",
            Self::MacroSpace(_) => "rust_macro_spacing",
        }
    }

    fn replacement(&self) -> &str {
        match self {
            Self::TsxAny => "!    ",
            Self::Variance { spaces, .. } => spaces,
            Self::Name(name) => name.replacement(),
            Self::Signature => ";",
            Self::MacroToken => "@",
            Self::Fill(kind, _) => kind.replacement(),
            Self::MacroSpace(_) => " ",
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Fill(_, len) => len,
            _ => self.replacement().len(),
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
        let Some(n) = root.descendant_for_byte_range(pos, pos + self.len()) else {
            return false;
        };
        match self {
            Self::TsxAny => valid_tsx_assertion(n, pos),
            Self::Variance { name, .. } => variance::valid(n, pos, name),
            Self::Name(name) => name.valid(n, pos),
            Self::Fill(kind, len) => kind.valid(root, n, pos, len),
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

#[derive(Clone, Copy)]
enum Blank {
    GoMethod,
    RustParameter,
    RustPattern,
    RustNegative,
    NamespaceExport,
    TypeExport,
}

impl Blank {
    fn label(self) -> &'static str {
        match self {
            Self::GoMethod => "go_method_type_parameters",
            Self::RustParameter => "rust_parameter_attributes",
            Self::RustPattern => "rust_pattern_attributes",
            Self::RustNegative => "rust_negative_const_argument",
            Self::NamespaceExport => "typescript_type_namespace_export",
            Self::TypeExport => "typescript_type_export",
        }
    }

    fn valid(self, n: Node, pos: usize, len: usize) -> bool {
        match self {
            Self::GoMethod => go::valid_method(n, pos..pos + len),
            Self::RustParameter => rust::valid_parameter(n, pos),
            Self::RustPattern => rust::valid_pattern(n, pos),
            Self::RustNegative => rust::valid_negative(n, pos),
            Self::NamespaceExport => valid_type_export(n, "namespace_export"),
            Self::TypeExport => valid_type_export(n, "*"),
        }
    }
}

#[derive(Clone, Copy)]
enum Fill {
    Blank(Blank),
    GoNew,
    ImportType,
    TaggedTemplate,
    ExportAttributes(usize),
    AbstractOverride,
    JsxAmpersand,
    NegativeComparison,
    NullText,
}

impl Fill {
    fn replacement(self) -> &'static str {
        match self {
            Self::GoNew => "x",
            Self::ImportType => "_",
            Self::JsxAmpersand => "+",
            Self::NegativeComparison => "~",
            _ => " ",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Blank(kind) => kind.label(),
            Self::GoNew => "go_new_expression",
            Self::ImportType => "typescript_import_type",
            Self::TaggedTemplate => "typescript_tagged_template",
            Self::ExportAttributes(_) => "export_attributes",
            Self::AbstractOverride => "typescript_abstract_override",
            Self::JsxAmpersand => "jsx_ampersand",
            Self::NegativeComparison => "typescript_negative_comparison",
            Self::NullText => "null_in_text",
        }
    }

    fn valid(self, root: Node, n: Node, pos: usize, len: usize) -> bool {
        match self {
            Self::Blank(kind) => kind.valid(n, pos, len),
            Self::GoNew => go::valid_new(n, pos),
            Self::ImportType => types::valid_import(n, pos..pos + len),
            Self::TaggedTemplate => types::valid_tag(n, pos..pos + len),
            Self::ExportAttributes(source_end) => attributes::valid(root, source_end),
            Self::AbstractOverride => types::valid_field(n, pos),
            Self::JsxAmpersand => jsx::valid(n),
            Self::NegativeComparison => comparison::valid(n),
            Self::NullText => text_content(n),
        }
    }
}

fn next_token<'a>(root: Node<'a>, code: &str, mut pos: usize) -> Option<Node<'a>> {
    loop {
        pos = code.len() - code[pos..].trim_start().len();
        let token = root.descendant_for_byte_range(pos, pos + 1)?;
        if !crate::syntax::comment(token) {
            return Some(token);
        }
        pos = token.end_byte();
    }
}

fn text_content(n: Node) -> bool {
    match n.kind() {
        "comment" | "regex_pattern" => true,
        "string_fragment" | "escape_sequence" => matches!(
            n.parent().as_ref().map(Node::kind),
            Some("string" | "template_string" | "template_literal_type")
        ),
        _ => false,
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

fn valid_type_export(n: Node, kind: &str) -> bool {
    n.kind() == "export_statement"
        && n.child_by_field_name("source").is_some()
        && n.child(1).as_ref().map(Node::kind) == Some(kind)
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
            && !text.starts_with("</")
            && let Some(token) = root.descendant_for_byte_range(pos, pos + 1)
            && signature_start(token)
        {
            changes.push((pos - 1, Change::Signature));
        }
        start += line.len();
    }
}

fn typescript_recovery(root: Node, code: &str, lang: LANG, changes: &mut Vec<(usize, Change)>) {
    names::as_bindings(root, code, changes);
    names::unique_comparisons(root, code, changes);
    comparison::collect(root, code, changes);
    types::collect(root, code, changes);
    signatures(root, code, changes);
    using_name::collect(root, code, changes);
    names::in_properties(root, code, changes);
    if lang == LANG::Tsx {
        tsx_assertions(root, code, changes);
    }
}

fn rejected(n: Node) -> bool {
    n.is_error() || n.is_missing()
}

fn namespace_export(n: Node, text: &str, changes: &mut Vec<(usize, Change)>) -> bool {
    if text != "type"
        || n.prev_sibling().as_ref().map(Node::kind) != Some("export")
        || n.next_sibling().as_ref().map(Node::kind) != Some("namespace_export")
    {
        return false;
    }
    changes.push((n.start_byte(), Change::blank(Blank::NamespaceExport, 4)));
    true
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
        if rejected(n) {
            let text = &code[n.byte_range()];
            if typescript
                && text == "type"
                && n.parent().is_some_and(|p| p.kind() == "export_statement")
                && n.prev_sibling().is_some_and(|s| s.kind() == "export")
                && n.next_sibling().is_some_and(|s| s.kind() == "*")
            {
                changes.push((n.start_byte(), Change::blank(Blank::TypeExport, 4)));
            } else if typescript {
                unresolved_typescript_error |= !namespace_export(n, text, &mut changes);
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
            } else {
                rust::collect(n, text, &mut changes);
            }
        }
        pending.extend(n.children(&mut n.walk()).filter(|c| c.has_error()));
    }
    if unresolved_typescript_error {
        typescript_recovery(root, code, lang, &mut changes);
    }
    changes
}

fn fill(bytes: &mut [u8], replacement: u8) {
    for b in bytes {
        if !matches!(b, b'\r' | b'\n') {
            *b = replacement;
        }
    }
}

fn apply(code: &str, changes: &[(usize, Change)]) -> (String, Vec<&'static str>) {
    let mut adjusted = code.as_bytes().to_vec();
    let mut labels = Vec::new();
    for &(pos, change) in changes {
        let text = change.replacement();
        let bytes = &mut adjusted[pos..pos + change.len()];
        if matches!(change, Change::Fill(..)) {
            fill(bytes, text.as_bytes()[0]);
        } else {
            bytes.copy_from_slice(text.as_bytes());
        }
        if let Change::MacroSpace(offset) = change {
            adjusted[pos + offset] = b'$';
        }
        if !labels.contains(&change.label()) {
            labels.push(change.label());
        }
    }
    (
        String::from_utf8(adjusted).expect("edits cover whole tokens"),
        labels,
    )
}

fn collect(root: Node, code: &str, lang: LANG) -> Vec<(usize, Change)> {
    let mut changes = Vec::new();
    if matches!(lang, LANG::Typescript | LANG::Tsx) {
        types::nested_tags(root, code, &mut changes);
        if !root.has_error() && code.contains("await") {
            types::imports(root, code, &mut changes);
        }
    }
    if !root.has_error() {
        return changes;
    }
    match lang {
        LANG::Go => return go::collect(root, code),
        LANG::Rust => return edits(root, code, lang),
        LANG::Typescript | LANG::Tsx => changes.extend(edits(root, code, lang)),
        LANG::Javascript | LANG::Mozjs => {}
        _ => return changes,
    }
    script_edits(root, code, lang, &mut changes);
    changes
}

fn script_edits(root: Node, code: &str, lang: LANG, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices('\0') {
        changes.push((pos, Change::Fill(Fill::NullText, 1)));
    }
    attributes::collect(root, code, changes);
    if lang != LANG::Typescript {
        jsx::collect(root, code, changes);
    }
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
    let changes = collect(root, code, lang);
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

#[cfg(test)]
mod tests;
