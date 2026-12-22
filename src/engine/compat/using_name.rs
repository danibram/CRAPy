//! Purpose: Read TypeScript and TSX names that the grammar treats as `using` keywords.
//! Invariants: Keep resource declarations intact and restore the original bytes before measurement.
//! Verify: cargo test --locked --test using_name && cargo test --locked --lib using_name

use super::{Ast, Change, Node};
use std::collections::HashSet;

fn substitute(code: &str) -> Option<[u8; 5]> {
    let mut used = HashSet::new();
    for window in code.as_bytes().windows(5) {
        if window[0] == b'_' {
            used.insert(window);
        }
    }
    for index in 0..=u16::MAX {
        let name = format!("_{index:04x}");
        if !used.contains(name.as_bytes()) {
            return name.as_bytes().try_into().ok();
        }
    }
    None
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

// Recovery can move the keyword out of its assignment, even into a separate ERROR.
fn declaration(root: Node, code: &str, end: usize) -> bool {
    let Some(binding) = next_token(root, code, end) else {
        return false;
    };
    let word = &code[binding.byte_range()];
    if !word.starts_with(['_', '$', '\\']) && !word.starts_with(char::is_alphabetic) {
        return false;
    }
    matches!(
        next_token(root, code, binding.end_byte())
            .as_ref()
            .map(Node::kind),
        Some("=" | ":")
    )
}

fn candidate(root: Node, code: &str, pos: usize) -> bool {
    let Some(n) = root.descendant_for_byte_range(pos, pos + 5) else {
        return false;
    };
    if n.byte_range() != (pos..pos + 5) || declaration(root, code, n.end_byte()) {
        return false;
    }
    // Recovery can read `${using}` as a complete object literal.
    matches!(n.kind(), "using" | "shorthand_property_identifier")
        || (n.kind().ends_with("identifier") && n.parent().as_ref().is_some_and(Node::has_error))
}

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    let mut substitute_name = None;
    for (pos, _) in code.match_indices("using") {
        if !candidate(root, code, pos) {
            continue;
        }
        if substitute_name.is_none() {
            substitute_name = substitute(code);
        }
        let Some(name) = substitute_name else {
            return;
        };
        changes.push((pos, Change::UsingName(name)));
    }
}

pub(super) fn valid(n: Node, pos: usize) -> bool {
    // After a broken `${using}`, recovery can tokenize the rest of the template as code.
    // The clean tree identifies literal text, whose original bytes we restore too.
    if n.kind() == "string_fragment" {
        return n.parent().as_ref().map(Node::kind) == Some("template_string");
    }
    n.byte_range() == (pos..pos + 5) && n.kind().ends_with("identifier")
}

fn needs_original_text(edit: &(usize, Change)) -> bool {
    matches!(
        edit.1,
        Change::UsingName(_) | Change::TsxAny | Change::Fill(..)
    )
}

pub(super) fn restore(ast: Ast, code: &str, changes: &[(usize, Change)]) -> Result<Ast, String> {
    if !changes.iter().any(needs_original_text) {
        return Ok(ast);
    }
    // Native function and scope names come from the AST's source buffer.
    match Ast::from_tree_sitter(
        ast.language(),
        ast.as_tree_sitter().clone(),
        code.as_bytes().to_vec(),
        ast.name().map(str::to_owned),
    ) {
        Ok(tree) => Ok(tree),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{apply, edits, parse};
    use crate::measure_source;
    use big_code_analysis::{Ast, LANG, Source};

    #[test]
    fn keeps_resource_keywords_and_skips_existing_spellings() {
        let code = "const _0000 = 0; // _0001 using\n\
            async function f(using: any) {\n\
              using /* keep */ x = open();\n\
              await using y = using;\n\
              return using;\n\
            }";
        let lang = LANG::Typescript;
        let ast = Ast::parse(Source::new(lang, code.as_bytes())).unwrap();
        let changes = edits(ast.as_tree_sitter().root_node(), code, lang);
        let (adjusted, labels) = apply(code, &changes);
        assert_eq!(labels, ["typescript_using_name"]);
        assert_eq!(
            adjusted,
            code.replace("using:", "_0002:").replace("using;", "_0002;")
        );
        let (accepted, labels) = parse("a.ts", code, lang).unwrap();
        assert_eq!(labels, ["typescript_using_name"]);
        assert_eq!(accepted.source(), code.as_bytes());
    }

    #[test]
    fn restores_names_for_native_metrics_and_fingerprints() {
        let code = "function using(using: number) { return using; }";
        let file = measure_source("a.ts", code).unwrap();
        let raw = file.bca.as_ref().unwrap();
        assert_eq!(raw.spaces[0].name.as_deref(), Some("using"));
        assert_eq!(file.functions[0].name, "using");
        let other = measure_source("a.ts", &code.replace("using", "_0000")).unwrap();
        assert_ne!(
            file.functions[0].body_fingerprint(),
            other.functions[0].body_fingerprint()
        );
    }

    #[test]
    fn combines_with_variance_and_keeps_template_text() {
        let code = "interface A<out T> { using?: T }\n\
            function f(using: A<string>) { return `using ${using.using} using ${using}`; }";
        let (ast, labels) = parse("a.tsx", code, LANG::Tsx).unwrap();
        assert_eq!(labels, ["typescript_variance", "typescript_using_name"]);
        assert_eq!(ast.source(), code.as_bytes());
    }

    #[test]
    fn reads_names_in_jsx_and_variable_bindings() {
        let code = "const using = () => 1;\nfunction f() { return (\n  <div>{using()}</div>\n); }";
        let file = measure_source("a.tsx", code).unwrap();
        assert_eq!(file.syntax_adaptations, ["typescript_using_name"]);
        assert_eq!(file.functions[0].name, "using");
    }
}
