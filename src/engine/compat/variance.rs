//! Purpose: Read TypeScript variance modifiers in rejected type parameter lists.
//! Invariants: Only declaration parameters qualify. The retry must keep each name at its original byte.
//! Verify: cargo test --locked --test type_variance

use super::{Change, Node};

fn class(kind: &str) -> bool {
    matches!(
        kind,
        "class" | "class_declaration" | "abstract_class_declaration"
    )
}

fn declaration(list: Node) -> Option<Node> {
    if list.kind() != "type_parameters" {
        return None;
    }
    let owner = list.parent()?;
    (class(owner.kind())
        || matches!(
            owner.kind(),
            "interface_declaration" | "type_alias_declaration"
        ))
    .then_some(owner)
}

fn parameter_at(n: Node, pos: usize) -> Option<Node> {
    if n.kind() == "type_parameter" {
        return Some(n);
    }
    let mut next = n.first_named_child_for_byte(pos)?;
    while crate::syntax::comment(next) {
        next = next.next_named_sibling()?;
    }
    Some(next)
}

pub(super) fn valid(n: Node, pos: usize, name: usize) -> bool {
    let Some(p) = parameter_at(n, pos) else {
        return false;
    };
    p.kind() == "type_parameter"
        && p.parent().and_then(declaration).is_some()
        && p.child_by_field_name("name").as_ref().map(Node::start_byte) == Some(name)
}

// Tree-sitter can put either the modifier or the name in ERROR. Open only
// these wrappers so commas in constraints and defaults stay inside their types.
// Keep looking for signature errors inside constraints and defaults.
pub(super) fn collect(list: Node, code: &str, changes: &mut Vec<(usize, Change)>) -> bool {
    let Some(owner) = declaration(list) else {
        return false;
    };
    let mut nested_error = false;
    let before = changes.len();
    let mut pending = vec![list];
    let mut words = Vec::new();
    while let Some(n) = pending.pop() {
        match n.kind() {
            "type_parameters" | "type_parameter" | "ERROR" => {
                let start = pending.len();
                pending.extend(n.children(&mut n.walk()));
                pending[start..].reverse();
            }
            "comment" => {}
            "identifier" | "type_identifier" | "const" => {
                words.push((&code[n.byte_range()], n.start_byte()))
            }
            _ => {
                nested_error |= n.has_error();
                collect_prefix(&mut words, code, n, class(owner.kind()), changes);
                words.clear();
            }
        }
    }
    changes.len() > before && !nested_error
}

fn same_line(text: &str) -> bool {
    !text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

fn not_const(word: &(&str, usize)) -> bool {
    word.0 != "const"
}

fn collect_prefix(
    words: &mut Vec<(&str, usize)>,
    code: &str,
    next: Node,
    is_class: bool,
    changes: &mut Vec<(usize, Change)>,
) {
    let Some((identifier, name)) = words.pop() else {
        return;
    };
    if words.is_empty() || reserved(identifier) || !same_line(&code[words[0].1..name]) {
        return;
    }
    // Before a same-line extends clause, TypeScript reads out as another modifier.
    if identifier == "out"
        && next.kind() == "constraint"
        && same_line(&code[name..next.start_byte()])
    {
        return;
    }
    if is_class {
        words.retain(not_const);
    }
    record(words, name, changes);
}

fn record(modifiers: &[(&str, usize)], name: usize, changes: &mut Vec<(usize, Change)>) {
    let input = Change::Variance { spaces: "  ", name };
    let output = Change::Variance {
        spaces: "   ",
        name,
    };
    match *modifiers {
        [("in", pos)] => changes.push((pos, input)),
        [("out", pos)] => changes.push((pos, output)),
        [("in", i), ("out", o)] => changes.extend([(i, input), (o, output)]),
        _ => {}
    }
}

fn reserved(name: &str) -> bool {
    const RESERVED: &str = "break case catch class const continue debugger default delete do else enum \
        export extends false finally for function if import in instanceof new null return super switch \
        this throw true try typeof var void while with any bigint boolean never number object string \
        symbol undefined unknown";
    for word in RESERVED.split_ascii_whitespace() {
        if word == name {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::measure_source;

    #[test]
    fn variance_keeps_comments_and_nested_signatures_separate() {
        let code = "/*\n  <out X>\n*/\nconst s = `\n  <in Y>\n`;\n\
                    type A<in /* a */ out /* b */ É extends {\n  <X>(x: X): X\n  <Y>(y: Y): Y\n}> = {x: É}";
        let file = measure_source("a.ts", code).unwrap();
        assert_eq!(
            file.syntax_adaptations,
            ["typescript_variance", "typescript_call_signatures"]
        );
    }

    #[test]
    fn variance_preserves_parameter_names_and_class_modifiers() {
        for code in [
            "class A<const out T, in out U> {}",
            "interface A<K, in /* comment */ out, out V extends Map<K, V>> {}",
            "type A<out T extends Foo<B, C> = Foo<B, C>> = { x: T }",
        ] {
            let file = measure_source("a.ts", code).unwrap();
            assert_eq!(file.syntax_adaptations, ["typescript_variance"], "{code}");
        }
    }

    #[test]
    fn variance_rejects_bad_modifiers_names_and_type_arguments() {
        for code in [
            "interface A<out in T> {}",
            "type A<in in T> = {}",
            "interface A<out in> {}",
            "interface A<in out class> {}",
            "interface A<const out T> {}",
            "class A<const\nout T> {}",
            "type A<in out extends string> = {}",
            "type A<out\nT> = {}",
            "class A<in /*\n*/ out T> {}",
            "interface A<out T extends Foo<out U>> {}",
            "type A<out T> = { f<in U>(): U }",
        ] {
            assert!(measure_source("a.ts", code).is_err(), "{code}");
        }
    }
}
