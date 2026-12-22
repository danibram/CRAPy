//! Purpose: Retry rejected Go, TypeScript, JavaScript, JSX, TSX and Rust syntax.
//! Invariants: Edits preserve byte offsets and must match the expected nodes in a clean tree.
//! Verify: cargo test --locked --test parse_typescript --test type_variance --test cli

mod attributes;
mod comparison;
mod erased;
mod go;
mod jsx;
mod names;
mod rust;
mod tags;
mod types;
mod using_name;
mod variance;

use big_code_analysis::{Ast, LANG, Source, tree_sitter::Node};
pub(crate) use erased::Erased;

#[derive(Clone, Copy)]
enum Change {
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

    fn exported_import(self) -> Option<usize> {
        match self {
            Self::Fill(Fill::Blank(Blank::ExportImport(import)), _) => Some(import),
            _ => None,
        }
    }

    fn target_position(self, pos: usize) -> usize {
        match self {
            Self::MacroSpace(offset) => pos + offset,
            _ => self.exported_import().unwrap_or(pos),
        }
    }

    fn valid(self, root: Node, pos: usize) -> bool {
        let pos = self.target_position(pos);
        let Some(n) = root.descendant_for_byte_range(pos, pos + self.len()) else {
            return false;
        };
        match self {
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
    ExportImport(usize),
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
            Self::ExportImport(_) => "typescript_export_import",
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
            Self::ExportImport(_) => valid_export_import(n, pos),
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
    TaggedTemplate(tags::Tag),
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
            Self::TaggedTemplate(_) => "typescript_tagged_template",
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
            Self::TaggedTemplate(tag) => tag.valid(n, pos..pos + len),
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

fn valid_type_export(n: Node, kind: &str) -> bool {
    n.kind() == "export_statement"
        && n.child_by_field_name("source").is_some()
        && n.child(1).as_ref().map(Node::kind) == Some(kind)
}

fn valid_export_import(keyword: Node, pos: usize) -> bool {
    let Some(statement) = keyword.parent() else {
        return false;
    };
    if keyword.kind() != "import" || statement.start_byte() != pos {
        return false;
    }
    statement.kind() == "import_statement"
        && statement.parent().as_ref().map(Node::kind) == Some("program")
        && statement
            .named_children(&mut statement.walk())
            .filter_map(types::argument_kind)
            .eq(["import_require_clause"])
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

fn typescript_recovery(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    names::as_bindings(root, code, changes);
    names::unique_comparisons(root, code, changes);
    comparison::collect(root, code, changes);
    types::collect(root, code, changes);
    signatures(root, code, changes);
    using_name::collect(root, code, changes);
    names::in_properties(root, code, changes);
}

fn rejected(n: Node) -> bool {
    n.is_error() || n.is_missing()
}

fn exported_import(alias: Node) -> Option<(usize, Change)> {
    let export = alias.parent()?;
    if alias.kind() != "import_alias" || export.kind() != "export_statement" {
        return None;
    }
    let kind = Blank::ExportImport(alias.start_byte());
    export
        .children(&mut export.walk())
        .filter_map(types::argument_kind)
        .eq(["export", "import_alias"])
        .then_some((export.start_byte(), Change::blank(kind, "export".len())))
}

// The grammar ends the alias at `require` and inserts a missing semicolon before `(`.
// A newline makes that semicolon implicit, so even a clean tree can split the call.
fn split_imports(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, name) in code.match_indices("require") {
        let end = pos + name.len();
        if let Some(token) = root.descendant_for_byte_range(pos, end)
            && token.byte_range() == (pos..end)
            && let Some(alias) = token.parent()
            && !alias.has_error()
            && let Some(edit) = exported_import(alias)
            && next_token(root, code, end).as_ref().map(Node::kind) == Some("(")
        {
            changes.push(edit);
        }
    }
}

fn export_recovery(n: Node, text: &str, changes: &mut Vec<(usize, Change)>) -> bool {
    if n.is_missing()
        && n.kind() == ";"
        && let Some(edit) = n.parent().and_then(exported_import)
    {
        changes.push(edit);
        return true;
    }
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
                unresolved_typescript_error |= !export_recovery(n, text, &mut changes);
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
        typescript_recovery(root, code, &mut changes);
    }
    changes
}

fn fill(bytes: &mut [u8], kind: Fill) {
    let replacement = kind.replacement().as_bytes()[0];
    for b in bytes.iter_mut() {
        if !matches!(b, b'\r' | b'\n') {
            *b = replacement;
        }
    }
    if matches!(kind, Fill::ImportType) {
        // Keep one identifier over the keyword and blank the arguments across lines.
        bytes[..types::IMPORT.len()].fill(b'_');
    }
}

fn apply(code: &str, changes: &[(usize, Change)]) -> (String, Vec<&'static str>) {
    let mut adjusted = code.as_bytes().to_vec();
    let mut labels = Vec::new();
    let mut import_end = 0;
    for &(pos, change) in changes {
        if let Change::Fill(Fill::ImportType, len) = change {
            if pos < import_end {
                continue;
            }
            import_end = pos + len;
        }
        let bytes = &mut adjusted[pos..pos + change.len()];
        if let Change::Fill(kind, _) = change {
            fill(bytes, kind);
        } else {
            bytes.copy_from_slice(change.replacement().as_bytes());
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

fn probe<E>(
    root: Node,
    code: &str,
    changes: &mut Vec<(usize, Change)>,
    parse: impl Fn(&str) -> Result<Ast, E>,
) -> Option<(Ast, Vec<&'static str>)> {
    // Probe all calls together, restore runtime imports, then allow one pass for nested calls.
    for _ in 0..3 {
        if changes.is_empty() {
            break;
        }
        let (adjusted, labels) = apply(code, changes);
        let retry = parse(&adjusted).ok()?;
        let tree = retry.as_tree_sitter().root_node();
        if !types::prune_imports(root, tree, changes) {
            return Some((retry, labels));
        }
    }
    None
}

fn collect(root: Node, code: &str, lang: LANG) -> Result<Vec<(usize, Change)>, String> {
    let mut changes = Vec::new();
    if matches!(lang, LANG::Typescript | LANG::Tsx) {
        types::imports(root, code, &mut changes)?;
        split_imports(root, code, &mut changes);
    }
    if !root.has_error() {
        return Ok(changes);
    }
    match lang {
        LANG::Go => return Ok(go::collect(root, code)),
        LANG::Rust => return Ok(edits(root, code, lang)),
        LANG::Typescript | LANG::Tsx => changes.extend(edits(root, code, lang)),
        LANG::Javascript | LANG::Mozjs => {}
        _ => return Ok(changes),
    }
    script_edits(root, code, lang, &mut changes);
    Ok(changes)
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

#[derive(Default)]
struct Edits {
    changes: Vec<(usize, Change)>,
    erased: Erased,
}

pub(super) struct Parsed {
    pub ast: Ast,
    pub labels: Vec<&'static str>,
    pub erased: Erased,
}

impl Parsed {
    fn original(ast: Ast) -> Self {
        Self {
            ast,
            labels: Vec::new(),
            erased: Erased::default(),
        }
    }

    fn adapted(
        original: Node,
        retry: Ast,
        code: &str,
        edits: Edits,
        mut labels: Vec<&'static str>,
    ) -> Result<Self, String> {
        let changes = &edits.changes;
        types::validate_imports(original, changes, &mut labels)?;
        let ast = using_name::restore(retry, code, changes)?;
        let erased = edits
            .erased
            .collect(original, ast.as_tree_sitter().root_node(), changes);
        Ok(Self {
            ast,
            labels,
            erased,
        })
    }
}

fn fallback(original: Ast, changes: &[(usize, Change)]) -> Result<Parsed, String> {
    let root = original.as_tree_sitter().root_node();
    if root.has_error() {
        return Ok(Parsed::original(original));
    }
    for &(_, change) in changes {
        if let Some(pos) = change.exported_import()
            && let Some(token) = root.descendant_for_byte_range(pos, pos + types::IMPORT.len())
        {
            let point = token.start_position();
            return Err(format!(
                "line {}, column {}: parser rejected exported import assignment",
                point.row + 1,
                point.column + 1
            ));
        }
    }
    Ok(Parsed::original(original))
}

pub(super) fn parse(name: &str, code: &str, lang: LANG) -> Result<Parsed, String> {
    let parse =
        |text: &str| Ast::parse(Source::new(lang, text.as_bytes()).with_name(Some(name.into())));
    let original = parse(code).map_err(|e| e.to_string())?;
    let root = original.as_tree_sitter().root_node();
    let mut edits = Edits {
        changes: collect(root, code, lang)?,
        erased: Erased::default(),
    };
    if matches!(lang, LANG::Typescript | LANG::Tsx) && code.contains('`') {
        tags::collect(root, code, &mut edits);
    }
    let changes = &mut edits.changes;
    if let Some((retry, labels)) = probe(root, code, changes, parse) {
        let tree = retry.as_tree_sitter().root_node();
        if !tree.has_error() && changes.iter().all(|&(pos, change)| change.valid(tree, pos)) {
            return Parsed::adapted(root, retry, code, edits, labels);
        }
    }
    fallback(original, changes)
}

#[cfg(test)]
mod tests;
