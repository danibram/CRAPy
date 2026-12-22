//! Purpose: Identify JavaScript and TypeScript functions with placeholder bodies. Share marker checks across languages.
//! Invariants: Only direct statements count. A dynamic error message cannot prove a stub.
//! Verify: cargo test --locked --test rules_more cr026_

use super::{first_argument, first_expression, non_comment, unparenthesized};
use big_code_analysis::tree_sitter::Node;

pub(super) fn is_stub(node: Node, code: &str) -> bool {
    if !matches!(
        node.kind(),
        "function_declaration"
            | "function_expression"
            | "generator_function_declaration"
            | "generator_function"
            | "method_definition"
            | "arrow_function"
    ) {
        return false;
    }
    let Some(body) = node.child_by_field_name("body") else {
        return false;
    };
    body.kind() == "statement_block" && placeholder_body(body, code)
}

fn placeholder_body(body: Node, code: &str) -> bool {
    let mut cursor = body.walk();
    let mut statements = body.named_children(&mut cursor).filter(non_comment);
    match statements.next() {
        None => has_marker(body, code),
        Some(statement) => {
            statement.kind() == "throw_statement"
                && statements.next().is_none()
                && error_message(statement, code).is_some_and(placeholder_message)
        }
    }
}

pub(super) fn has_marker(node: Node, code: &str) -> bool {
    for child in node.named_children(&mut node.walk()) {
        if crate::syntax::comment(child) && words(&code[child.byte_range()]).any(task_marker) {
            return true;
        }
    }
    false
}

pub(super) fn marked_comments_only(body: Node, code: &str) -> bool {
    first_expression(body).is_none() && has_marker(body, code)
}

fn error_message<'a>(statement: Node, code: &'a str) -> Option<&'a str> {
    let error = unparenthesized(first_expression(statement)?)?;
    let constructor = match error.kind() {
        "new_expression" => error.child_by_field_name("constructor")?,
        "call_expression" => error.child_by_field_name("function")?,
        _ => return None,
    };
    if constructor.kind() != "identifier" || !code[constructor.byte_range()].ends_with("Error") {
        return None;
    }
    let message = first_argument(error)?;
    literal(message).then_some(&code[message.byte_range()])
}

fn literal(message: Node) -> bool {
    match message.kind() {
        "string" => true,
        "template_string" => {
            for part in message.named_children(&mut message.walk()) {
                if part.kind() == "template_substitution" {
                    return false;
                }
            }
            true
        }
        _ => false,
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    fn separator(c: char) -> bool {
        !c.is_alphanumeric() && c != '_'
    }
    text.split(separator).filter(nonempty)
}

fn nonempty(word: &&str) -> bool {
    !word.is_empty()
}

fn task_marker(word: &str) -> bool {
    word.eq_ignore_ascii_case("TODO") || word.eq_ignore_ascii_case("FIXME")
}

pub(super) fn placeholder_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    let mut previous = "";
    let mut before = "";
    for word in words(&lower) {
        if task_marker(word)
            || word == "unimplemented"
            || matches!(
                (before, previous, word),
                (_, "not", "implemented")
                    | ("not", "yet", "implemented")
                    | ("to", "be", "implemented")
                    | ("", "to", "do")
            )
        {
            return true;
        }
        before = previous;
        previous = word;
    }
    false
}
