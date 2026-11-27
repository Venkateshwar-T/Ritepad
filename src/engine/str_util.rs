//! Panic-proof UTF-8 boundary slicing helpers for Marklet.
#![allow(dead_code)]


use std::ops::Range;

/// Returns the nearest char boundary at or before `index`.
#[inline]
pub fn floor_char_boundary(s: &str, mut index: usize) -> usize {
    index = index.min(s.len());
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Returns the nearest char boundary at or after `index`.
#[inline]
pub fn ceil_char_boundary(s: &str, mut index: usize) -> usize {
    let len = s.len();
    if index >= len {
        return len;
    }
    while index < len && !s.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Slices a string safely, clamping to valid char boundaries without panicking.
/// Uses inward clamping so partial code points are excluded safely.
#[inline]
pub fn safe_slice(s: &str, range: Range<usize>) -> &str {
    let len = s.len();
    let start = ceil_char_boundary(s, range.start.min(len));
    let end = floor_char_boundary(s, range.end.min(len));
    if start >= end {
        ""
    } else {
        &s[start..end]
    }
}

/// Splits a string into two at the nearest character boundary at or before `index`.
#[inline]
pub fn safe_split_at(s: &str, index: usize) -> (&str, &str) {
    let boundary = floor_char_boundary(s, index);
    (&s[..boundary], &s[boundary..])
}

/// Returns the byte index of the character immediately preceding `offset` (or 0 if at start).
#[inline]
pub fn prev_char_boundary(s: &str, offset: usize) -> usize {
    let clamped = floor_char_boundary(s, offset);
    if clamped == 0 {
        return 0;
    }
    floor_char_boundary(s, clamped - 1)
}

/// Returns the byte index immediately after the character starting at `offset` (or `s.len()`).
#[inline]
pub fn next_char_boundary(s: &str, offset: usize) -> usize {
    let clamped = floor_char_boundary(s, offset);
    if clamped >= s.len() {
        return s.len();
    }
    s[clamped..]
        .chars()
        .next()
        .map(|c| clamped + c.len_utf8())
        .unwrap_or(s.len())
}

/// Steps backward one word from `offset` within `s` cleanly along UTF-8 scalar boundaries.
pub fn step_word_left(s: &str, offset: usize) -> usize {
    let mut pos = floor_char_boundary(s, offset);
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if s[prev..pos].chars().all(|c| c.is_whitespace()) {
            pos = prev;
        } else {
            break;
        }
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if !s[prev..pos].chars().all(|c| c.is_whitespace()) {
            pos = prev;
        } else {
            break;
        }
    }
    pos
}

/// Steps forward one word from `offset` within `s` cleanly along UTF-8 scalar boundaries.
pub fn step_word_right(s: &str, offset: usize) -> usize {
    let mut pos = floor_char_boundary(s, offset);
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if !s[pos..next].chars().all(|c| c.is_whitespace()) {
            pos = next;
        } else {
            break;
        }
    }
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if s[pos..next].chars().all(|c| c.is_whitespace()) {
            pos = next;
        } else {
            break;
        }
    }
    pos
}

/// Tests whether an odd-length backslash run immediately precedes byte `index`.
#[inline]
pub fn is_escaped_byte(input: &str, index: usize) -> bool {
    if index == 0 || index > input.len() {
        return false;
    }
    let bytes = input.as_bytes();
    let mut backslashes = 0usize;
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        if bytes[cursor] == b'\\' {
            backslashes += 1;
        } else {
            break;
        }
    }
    backslashes % 2 == 1
}

/// Finds the first unescaped occurrence of ASCII byte `target` at or after `start`.
#[inline]
pub fn find_unescaped_byte(input: &str, start: usize, target: u8) -> Option<usize> {
    let bytes = input.as_bytes();
    (start..bytes.len()).find(|&idx| bytes[idx] == target && !is_escaped_byte(input, idx))
}

/// Removes backslashes preceding ASCII punctuation (`\*` -> `*`).
pub fn unescape_ascii_punctuation(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(|next| next.is_ascii_punctuation()) {
            output.push(chars.next().expect("peeked punctuation must exist"));
        } else {
            output.push(ch);
        }
    }
    output
}

/// Collapses Unicode whitespace runs to single ASCII spaces and lowercases a non-empty label.
pub fn normalize_reference_label(label: &str) -> Option<String> {
    let mut normalized = String::with_capacity(label.len());
    for word in label.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.to_lowercase())
    }
}

/// Decodes a single HTML entity reference (`&amp;`, `&#39;`, `&#x2764;`) using WHATWG HTML5 rules.
/// Returns `None` if `candidate` is not a valid entity reference.
pub fn decode_html_entity(candidate: &str) -> Option<String> {
    if !candidate.starts_with('&') || !candidate.ends_with(';') || candidate.len() < 3 || candidate.len() > 36 {
        return None;
    }
    let inner = &candidate[1..candidate.len() - 1];
    if let Some(num_body) = inner.strip_prefix('#') {
        let code = if let Some(hex) = num_body.strip_prefix('x').or_else(|| num_body.strip_prefix('X')) {
            if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u32::from_str_radix(hex, 16).ok()?
        } else {
            if num_body.is_empty() || !num_body.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            num_body.parse::<u32>().ok()?
        };
        let ch = if code == 0 {
            '\u{FFFD}'
        } else {
            char::from_u32(code).unwrap_or('\u{FFFD}')
        };
        return Some(ch.to_string());
    }
    if !inner.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let probe = format!("x{candidate}");
    let mut decoded = String::new();
    for event in pulldown_cmark::Parser::new_ext(&probe, pulldown_cmark::Options::empty()) {
        if let pulldown_cmark::Event::Text(t) = event {
            decoded.push_str(&t);
        }
    }
    let rest = decoded.strip_prefix('x')?;
    (rest != candidate).then(|| rest.to_string())
}

/// Decodes all valid HTML entities (`&...;`) in plain text while preserving invalid ones literally.
pub fn decode_html_entities_in_text(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut idx = 0usize;
    while let Some(rel_amp) = input[idx..].find('&') {
        let amp = idx + rel_amp;
        out.push_str(&input[idx..amp]);
        if let Some(rel_semi) = input[amp + 1..].find(';')
            && rel_semi <= 34
        {
            let end = amp + 1 + rel_semi + 1;
            let candidate = &input[amp..end];
            if let Some(decoded) = decode_html_entity(candidate) {
                out.push_str(&decoded);
                idx = end;
                continue;
            }
        }
        out.push('&');
        idx = amp + 1;
    }
    out.push_str(&input[idx..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ascii_and_multibyte_boundaries() {
        let text = "a🦀b";
        // 'a' = 0..1, '🦀' = 1..5, 'b' = 5..6
        assert_eq!(floor_char_boundary(text, 0), 0);
        assert_eq!(floor_char_boundary(text, 1), 1);
        assert_eq!(floor_char_boundary(text, 2), 1);
        assert_eq!(floor_char_boundary(text, 3), 1);
        assert_eq!(floor_char_boundary(text, 4), 1);
        assert_eq!(floor_char_boundary(text, 5), 5);
        assert_eq!(floor_char_boundary(text, 6), 6);

        assert_eq!(ceil_char_boundary(text, 0), 0);
        assert_eq!(ceil_char_boundary(text, 1), 1);
        assert_eq!(ceil_char_boundary(text, 2), 5);
        assert_eq!(ceil_char_boundary(text, 3), 5);
        assert_eq!(ceil_char_boundary(text, 4), 5);
        assert_eq!(ceil_char_boundary(text, 5), 5);
        assert_eq!(ceil_char_boundary(text, 6), 6);

        assert_eq!(safe_slice(text, 1..5), "🦀");
        assert_eq!(safe_slice(text, 2..4), "");
        assert_eq!(safe_slice(text, 0..1), "a");
        assert_eq!(safe_slice(text, 5..6), "b");
    }
}
