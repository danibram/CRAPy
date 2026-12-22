//! Purpose: Resolve static JavaScript property keys for destructuring.
//! Invariants: Unknown or oversized numeric keys leave the binding unresolved.
//! Verify: cargo test --locked --test compare

use big_code_analysis::tree_sitter::Node;

use super::wrapped_expression;

pub(super) fn static_key(member: Node, code: &str) -> Option<Vec<u16>> {
    let mut key = match member.kind() {
        "pair" | "pair_pattern" => member.child_by_field_name("key")?,
        "method_definition" => member.child_by_field_name("name")?,
        "object_assignment_pattern" => member.child_by_field_name("left")?,
        _ => member,
    };
    if key.has_error() {
        return None;
    }
    let computed = key.kind() == "computed_property_name";
    if computed {
        let mut cursor = key.walk();
        key = key
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())?;
        while let Some(expression) = wrapped_expression(key) {
            key = expression;
        }
    }

    let raw = &code[key.byte_range()];
    match key.kind() {
        "property_identifier"
        | "shorthand_property_identifier"
        | "shorthand_property_identifier_pattern"
            if !computed =>
        {
            decode_text(raw, true)
        }
        "string" => decode_text(&raw[1..raw.len() - 1], false),
        "template_string" if computed => {
            let mut cursor = key.walk();
            if key
                .named_children(&mut cursor)
                .any(|child| child.kind() == "template_substitution")
            {
                return None;
            }
            decode_text(&raw[1..raw.len() - 1], false)
        }
        "number" => Some(number_key(raw)?.encode_utf16().collect()),
        kind @ ("true" | "false" | "null") if computed => Some(kind.encode_utf16().collect()),
        _ => None,
    }
}

fn decode_text(raw: &str, identifier: bool) -> Option<Vec<u16>> {
    let mut chars = raw.chars().peekable();
    let mut units = Vec::new();
    while let Some(ch) = chars.next() {
        let value = match ch {
            '\\' => match chars.next()? {
                'u' => unicode_escape(&mut chars)?,
                _ if identifier => return None,
                'x' => hex_digits(&mut chars, 2)?,
                'b' => 8,
                'f' => 12,
                'n' => 10,
                'r' => 13,
                't' => 9,
                'v' => 11,
                '0' if !chars.peek().is_some_and(char::is_ascii_digit) => 0,
                '0'..='9' => return None,
                '\r' => {
                    chars.next_if_eq(&'\n');
                    continue;
                }
                '\n' | '\u{2028}' | '\u{2029}' => continue,
                other => other as u32,
            },
            '\r' => {
                chars.next_if_eq(&'\n');
                10
            }
            other => other as u32,
        };
        // JavaScript strings can contain individual surrogate code units.
        if let Ok(unit) = u16::try_from(value) {
            units.push(unit);
        } else {
            units.extend_from_slice(char::from_u32(value)?.encode_utf16(&mut [0; 2]));
        }
    }
    Some(units)
}

fn unicode_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<u32> {
    if chars.next_if_eq(&'{').is_none() {
        return hex_digits(chars, 4);
    }
    let mut value = chars.next()?.to_digit(16)?;
    while chars.next_if_eq(&'}').is_none() {
        value = value
            .checked_mul(16)?
            .checked_add(chars.next()?.to_digit(16)?)?;
    }
    Some(value)
}

fn hex_digits(chars: &mut impl Iterator<Item = char>, count: usize) -> Option<u32> {
    (0..count).try_fold(0, |value, _| Some(value * 16 + chars.next()?.to_digit(16)?))
}

const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;
const MAX_NUMBER_BYTES: usize = 128;

fn number_key(raw: &str) -> Option<String> {
    // Each property can revisit this literal. Bound the work before stripping separators.
    if raw.len() > MAX_NUMBER_BYTES {
        return None;
    }
    let raw = raw.replace('_', "");
    let (digits, bigint) = raw
        .strip_suffix('n')
        .map_or((raw.as_str(), false), |s| (s, true));
    let radix = match digits.as_bytes() {
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'o' | b'O', ..] => 8,
        [b'0', b'b' | b'B', ..] => 2,
        [b'0', next, ..] if next.is_ascii_digit() => return None,
        _ => 10,
    };
    if radix != 10 {
        let digits = &digits[2..];
        if bigint {
            return radix_bigint(digits, radix);
        }
        let value = u64::from_str_radix(digits, radix).ok()?;
        return (value <= MAX_SAFE_INTEGER).then(|| value.to_string());
    }
    if bigint {
        return digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.to_owned());
    }
    decimal_key(digits)
}

fn decimal_key(digits: &str) -> Option<String> {
    let value: f64 = digits.parse().ok()?;
    if !(0.0..=MAX_SAFE_INTEGER as f64).contains(&value) {
        return None;
    }
    let key = if value != 0.0 && value < 1e-6 {
        if !value.is_normal() {
            return None;
        }
        format!("{value:e}")
    } else {
        value.to_string()
    };
    // Reject spellings that lose digits when converted to a Number.
    let decimal = normalized_decimal(digits)?;
    if value.fract() != 0.0 && decimal.0.len() > 15 {
        return None;
    }
    (decimal == normalized_decimal(&key)?).then_some(key)
}

fn normalized_decimal(raw: &str) -> Option<(String, i32)> {
    let (mantissa, exponent) = match raw.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
        None => (raw, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Some((String::new(), 0));
    }
    let trimmed = significant.trim_end_matches('0');
    let exponent = exponent
        .checked_sub(i32::try_from(fraction.len()).ok()?)?
        .checked_add(i32::try_from(significant.len() - trimmed.len()).ok()?)?;
    Some((trimmed.to_owned(), exponent))
}

fn radix_bigint(raw: &str, radix: u32) -> Option<String> {
    let mut decimal = vec![0];
    for digit in raw.chars() {
        let mut carry = digit.to_digit(radix)?;
        for place in &mut decimal {
            carry += *place * radix;
            *place = carry % 10;
            carry /= 10;
        }
        while carry != 0 {
            decimal.push(carry % 10);
            carry /= 10;
        }
    }
    decimal
        .into_iter()
        .rev()
        .map(|digit| char::from_digit(digit, 10))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{MAX_NUMBER_BYTES, number_key};

    #[test]
    fn numeric_key_limit_includes_prefix_separators_and_suffix() {
        let digits = "0_".repeat((MAX_NUMBER_BYTES - 4) / 2);
        assert_eq!(number_key(&format!("0x{digits}fn")).as_deref(), Some("15"));
        assert_eq!(number_key(&format!("0x{digits}ffn")), None);
        assert_eq!(
            number_key(&format!("{}n", "1".repeat(MAX_NUMBER_BYTES))),
            None
        );
    }
}
