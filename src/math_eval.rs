//! Safe recursive-descent arithmetic evaluator (no `eval`, no panics, supports Persian digits).

use crate::persian_text::normalize_search;

pub fn evaluate(raw: &str) -> Option<f64> {
    let cleaned: String = normalize_search(raw)
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    if !cleaned
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '%' | '(' | ')' | '.'))
    {
        return None;
    }

    let bytes = cleaned.as_bytes();
    let mut pos = 0usize;

    let result = parse_expr(bytes, &mut pos)?;
    if pos != bytes.len() || !result.is_finite() {
        return None;
    }
    Some(result)
}

fn parse_expr(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut left = parse_term(b, pos)?;
    while *pos < b.len() {
        let op = b[*pos];
        if op != b'+' && op != b'-' {
            break;
        }
        *pos += 1;
        let right = parse_term(b, pos)?;
        left = if op == b'+' {
            left + right
        } else {
            left - right
        };
    }
    Some(left)
}

fn parse_term(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut left = parse_factor(b, pos)?;
    while *pos < b.len() {
        let op = b[*pos];
        if op != b'*' && op != b'/' && op != b'%' {
            break;
        }
        *pos += 1;
        let right = parse_factor(b, pos)?;
        if (op == b'/' || op == b'%') && right == 0.0 {
            return None;
        }
        left = match op {
            b'*' => left * right,
            b'/' => left / right,
            _ => left % right,
        };
    }
    Some(left)
}

fn parse_factor(b: &[u8], pos: &mut usize) -> Option<f64> {
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_factor(b, pos);
    }
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return parse_factor(b, pos).map(|v| -v);
    }
    if *pos < b.len() && b[*pos] == b'(' {
        *pos += 1;
        let inner = parse_expr(b, pos)?;
        if *pos >= b.len() || b[*pos] != b')' {
            return None;
        }
        *pos += 1;
        return Some(inner);
    }

    let start = *pos;
    let mut dots = 0u8;
    while *pos < b.len() {
        let c = b[*pos];
        if c.is_ascii_digit() {
            *pos += 1;
        } else if c == b'.' {
            dots += 1;
            if dots > 1 {
                return None;
            }
            *pos += 1;
        } else {
            break;
        }
    }
    if *pos == start {
        return None;
    }
    let slice = std::str::from_utf8(&b[start..*pos]).ok()?;
    let val = slice.parse::<f64>().ok()?;
    // Support trailing percentage shorthand like `15%` => `0.15`
    if *pos < b.len() && b[*pos] == b'%' {
        let next_is_digit = *pos + 1 < b.len() && b[*pos + 1].is_ascii_digit();
        if !next_is_digit {
            *pos += 1;
            return Some(val / 100.0);
        }
    }
    Some(val)
}
