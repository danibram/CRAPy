//! Purpose: Read the fixed part of a JavaScript string or template in a module call.
//! Invariants: Only unescaped delimiters end the prefix. Decoding never returns a partial path.
//! Verify: cargo test --locked graph && python3 -I tests/acceptance/cr084_escapes.py

use std::borrow::Cow;
use std::iter::Peekable;
use std::str::Chars;

pub(super) struct Literal<'a> {
    pub prefix: &'a str,
    pub interpolated: bool,
    pub tail: &'a str,
}

pub(super) fn split(text: &str, quote: char) -> Option<Literal<'_>> {
    let mut chars = text.char_indices();
    let mut substitution = None;
    while let Some((i, ch)) = chars.next() {
        if ch == quote {
            return Some(Literal {
                prefix: &text[..substitution.unwrap_or(i)],
                interpolated: substitution.is_some(),
                tail: chars.as_str(),
            });
        }
        if ch == '\\' {
            chars.next()?;
        } else if quote == '`' && ch == '$' && chars.as_str().starts_with('{') {
            substitution.get_or_insert(i);
        }
    }
    None
}

pub(super) fn decode(raw: &str) -> Option<Cow<'_, str>> {
    if !raw.contains(['\\', '\r']) {
        return Some(Cow::Borrowed(raw));
    }
    let mut chars = raw.chars().peekable();
    let mut units = Vec::new();
    while let Some(ch) = next_char(&mut chars) {
        let value = if ch == '\\' {
            let escaped = next_char(&mut chars)?;
            if matches!(escaped, '\n' | '\u{2028}' | '\u{2029}') {
                continue;
            }
            escape(escaped, &mut chars)?
        } else {
            ch as u32
        };
        // Two Unicode escapes can supply the two halves of one UTF-16 surrogate pair.
        if let Ok(unit) = u16::try_from(value) {
            units.push(unit);
        } else {
            units.extend_from_slice(char::from_u32(value)?.encode_utf16(&mut [0; 2]));
        }
    }
    String::from_utf16(&units).ok().map(Cow::Owned)
}

fn next_char(chars: &mut Peekable<Chars<'_>>) -> Option<char> {
    let ch = chars.next()?;
    if ch == '\r' {
        chars.next_if_eq(&'\n');
        return Some('\n');
    }
    Some(ch)
}

fn escape(ch: char, chars: &mut Peekable<Chars<'_>>) -> Option<u32> {
    match ch {
        'u' => unicode_escape(chars),
        'x' => hex(chars, 2),
        '0' if !chars.peek().is_some_and(char::is_ascii_digit) => Some(0),
        '0'..='9' => None,
        other => Some(simple_escape(other)),
    }
}

fn simple_escape(ch: char) -> u32 {
    for (letter, code) in [
        ('b', 8),
        ('t', 9),
        ('n', 10),
        ('v', 11),
        ('f', 12),
        ('r', 13),
    ] {
        if ch == letter {
            return code;
        }
    }
    ch as u32
}

fn unicode_escape(chars: &mut Peekable<Chars<'_>>) -> Option<u32> {
    if chars.next_if_eq(&'{').is_none() {
        return hex(chars, 4);
    }
    let mut value = chars.next()?.to_digit(16)?;
    while chars.next_if_eq(&'}').is_none() {
        value = value
            .checked_mul(16)?
            .checked_add(chars.next()?.to_digit(16)?)?;
    }
    Some(value)
}

fn hex(chars: &mut impl Iterator<Item = char>, count: usize) -> Option<u32> {
    let mut value = 0;
    for _ in 0..count {
        value = value * 16 + chars.next()?.to_digit(16)?;
    }
    Some(value)
}
