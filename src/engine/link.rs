//! Reference-style link definitions and autolink helpers.

use std::collections::HashMap;
use std::str::FromStr;

use gpui::http_client::Uri;

use super::str_util::{
    find_unescaped_byte, is_escaped_byte, normalize_reference_label, unescape_ascii_punctuation,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FenceInfo {
    ch: char,
    len: usize,
}

enum HtmlBlockStart {
    Comment,
    Tag {
        name: String,
        self_closing: bool,
        closes_same_line: bool,
    },
}

/// Global reference definition for `[label]: destination "title"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkReferenceDefinition {
    pub destination: String,
    pub title: Option<String>,
}

/// First-seen link reference definitions keyed by normalized lowercase label.
pub type LinkReferenceDefinitions = HashMap<String, LinkReferenceDefinition>;

/// Collects document-wide `[label]: destination` definitions outside fences and HTML blocks.
pub fn parse_link_reference_definitions(markdown: &str) -> LinkReferenceDefinitions {
    let lines: Vec<&str> = markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let normalized_lines: Vec<String> = lines
        .iter()
        .map(|line| strip_reference_scan_container_prefixes(line).to_string())
        .collect();
    let normalized_refs: Vec<&str> = normalized_lines.iter().map(String::as_str).collect();

    let mut definitions = LinkReferenceDefinitions::new();
    let mut index = 0usize;
    let mut active_fence: Option<FenceInfo> = None;
    let mut active_html_tag: Option<String> = None;
    let mut active_html_comment = false;

    while index < lines.len() {
        let line = normalized_refs[index];

        if let Some(fence) = active_fence {
            if is_reference_scan_closing_fence(line, fence) {
                active_fence = None;
            }
            index += 1;
            continue;
        }
        if active_html_comment {
            if line.contains("-->") || line.trim().is_empty() {
                active_html_comment = false;
            }
            index += 1;
            continue;
        }
        if let Some(ref tag_name) = active_html_tag {
            if line.trim().is_empty()
                || parse_reference_scan_html_close_tag_name(line).as_deref() == Some(tag_name.as_str())
            {
                active_html_tag = None;
            }
            index += 1;
            continue;
        }
        if let Some(fence) = parse_reference_scan_opening_fence(line) {
            if !is_reference_scan_closing_fence(line, fence) {
                active_fence = Some(fence);
            }
            index += 1;
            continue;
        }
        if let Some(html_start) = parse_reference_scan_html_block_start(line) {
            match html_start {
                HtmlBlockStart::Comment => {
                    if !line.contains("-->") {
                        active_html_comment = true;
                    }
                }
                HtmlBlockStart::Tag {
                    name,
                    self_closing,
                    closes_same_line,
                } => {
                    if !self_closing && !closes_same_line {
                        active_html_tag = Some(name);
                    }
                }
            }
            index += 1;
            continue;
        }

        if let Some((label, definition, consumed)) = parse_link_reference_definition(&normalized_refs, index) {
            definitions.entry(label).or_insert(definition);
            index += consumed;
        } else {
            index += 1;
        }
    }

    definitions
}

/// Parses a standalone single-line `[label]: destination "title"` reference definition.
pub fn parse_single_link_reference_definition_line(line: &str) -> Option<(String, LinkReferenceDefinition)> {
    let slice = [line];
    let (label, def, consumed) = parse_link_reference_definition(&slice, 0)?;
    (consumed == 1).then_some((label, def))
}

/// Accepts valid HTTP/HTTPS URIs or non-empty `mailto:` addresses containing `@`.
pub fn is_supported_autolink_target(target: &str) -> bool {
    if target
        .strip_prefix("mailto:")
        .is_some_and(|addr| !addr.is_empty() && addr.contains('@'))
    {
        return true;
    }

    Uri::from_str(target)
        .ok()
        .and_then(|uri| uri.scheme_str().map(str::to_owned))
        .is_some_and(|scheme| matches!(scheme.as_str(), "http" | "https"))
}

/// Splits a target string into `(destination, optional_title)`.
pub fn parse_link_target(inner: &str) -> Option<(String, Option<String>)> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.ends_with('"') {
        let close_quote = trimmed.len() - 1;
        if !is_escaped_byte(trimmed, close_quote)
            && let Some(open_quote) = find_open_title_quote(trimmed, close_quote)
        {
            let destination = trimmed[..open_quote.saturating_sub(1)].trim_end();
            let title = unescape_ascii_punctuation(&trimmed[open_quote + 1..close_quote]);
            if destination.is_empty() {
                return None;
            }
            return Some((normalize_link_destination(destination), Some(title)));
        }
    }

    Some((normalize_link_destination(trimmed), None))
}

fn parse_link_reference_definition(
    lines: &[&str],
    start: usize,
) -> Option<(String, LinkReferenceDefinition, usize)> {
    let line = lines.get(start)?;
    let trimmed_end = line.trim_end();
    let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
    if leading_spaces > 3 {
        return None;
    }

    let rest = &trimmed_end[leading_spaces..];
    if !rest.starts_with('[') || rest.starts_with("[^") {
        return None;
    }

    let label_end = find_unescaped_byte(rest, 1, b']')?;
    if rest.as_bytes().get(label_end + 1) != Some(&b':') {
        return None;
    }

    let label = normalize_reference_label(&rest[1..label_end])?;
    let mut target = rest[label_end + 2..].trim_start().to_string();
    let mut consumed = 1usize;

    if let Some(next_line) = lines.get(start + 1)
        && is_reference_definition_title_continuation(next_line)
    {
        if !target.is_empty() {
            target.push(' ');
        }
        target.push_str(next_line.trim());
        consumed += 1;
    }

    let (destination, title) = parse_link_target(&target)?;
    Some((label, LinkReferenceDefinition { destination, title }, consumed))
}

pub(crate) fn strip_reference_scan_container_prefixes(mut line: &str) -> &str {
    loop {
        let original = line;
        if let Some(rest) = strip_reference_scan_quote_prefix(line) {
            line = rest;
            continue;
        }
        if let Some(rest) = strip_reference_scan_list_marker(line) {
            line = rest;
            continue;
        }
        if line == original {
            return line;
        }
    }
}

fn strip_reference_scan_quote_prefix(line: &str) -> Option<&str> {
    let leading_spaces = line.bytes().take_while(|b| *b == b' ').count();
    if leading_spaces > 3 {
        return None;
    }
    let rest = &line[leading_spaces..];
    if !rest.starts_with('>') {
        return None;
    }
    Some(rest[1..].strip_prefix(' ').unwrap_or(&rest[1..]))
}

fn strip_reference_scan_list_marker(line: &str) -> Option<&str> {
    let indent_bytes: usize = line
        .chars()
        .take_while(|ch| matches!(ch, ' ' | '\t'))
        .map(char::len_utf8)
        .sum();
    let rest = &line[indent_bytes..];

    if let Some(marker) = rest.chars().next()
        && matches!(marker, '-' | '*' | '+')
    {
        let after_marker = &rest[marker.len_utf8()..];
        return after_marker.strip_prefix(' ').or_else(|| after_marker.strip_prefix('\t'));
    }

    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if !(1..=9).contains(&digit_len) {
        return None;
    }
    let marker = *rest.as_bytes().get(digit_len)?;
    if !matches!(marker, b'.' | b')') {
        return None;
    }
    let separator = *rest.as_bytes().get(digit_len + 1)?;
    if !matches!(separator, b' ' | b'\t') {
        return None;
    }
    Some(&rest[digit_len + 2..])
}

fn parse_reference_scan_opening_fence(line: &str) -> Option<FenceInfo> {
    let trimmed = line.trim_end();
    let ch = trimmed.chars().next()?;
    if !matches!(ch, '`' | '~') {
        return None;
    }
    let len = trimmed.chars().take_while(|c| *c == ch).count();
    let rest = &trimmed[ch.len_utf8() * len..];
    if ch == '`' && rest.contains('`') {
        return None;
    }
    (len >= 3).then_some(FenceInfo { ch, len })
}

fn is_reference_scan_closing_fence(line: &str, opener: FenceInfo) -> bool {
    let trimmed = line.trim_end();
    if !trimmed.starts_with(opener.ch) {
        return false;
    }
    let run_len = trimmed.chars().take_while(|c| *c == opener.ch).count();
    run_len == opener.len && trimmed[opener.ch.len_utf8() * run_len..].trim().is_empty()
}

fn parse_reference_scan_html_block_start(line: &str) -> Option<HtmlBlockStart> {
    let rest = line.trim_start().trim_end();
    if rest.starts_with("<!--") {
        return Some(HtmlBlockStart::Comment);
    }
    let tagged = rest.strip_prefix('<')?;
    if tagged.starts_with('/') {
        return None;
    }
    let name_len = tagged
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .count();
    if name_len == 0 {
        return None;
    }
    let name = &tagged[..name_len];
    let next = tagged[name_len..].chars().next()?;
    if !matches!(next, '>' | ' ' | '\t' | '/') {
        return None;
    }
    Some(HtmlBlockStart::Tag {
        name: name.to_string(),
        self_closing: rest.ends_with("/>"),
        closes_same_line: rest.contains(&format!("</{name}>")),
    })
}

fn parse_reference_scan_html_close_tag_name(line: &str) -> Option<String> {
    let rest = line.trim_start().trim_end();
    let tagged = rest.strip_prefix("</")?;
    let name_len = tagged
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .count();
    if name_len == 0 {
        return None;
    }
    let name = &tagged[..name_len];
    let next = tagged[name_len..].chars().next()?;
    if !matches!(next, '>' | ' ' | '\t') {
        return None;
    }
    Some(name.to_string())
}

fn normalize_link_destination(destination: &str) -> String {
    let destination = unescape_ascii_punctuation(destination);
    if destination.starts_with('<')
        && destination.ends_with('>')
        && is_supported_autolink_target(&destination[1..destination.len() - 1])
    {
        destination[1..destination.len() - 1].to_string()
    } else {
        destination
    }
}

fn is_reference_definition_title_continuation(line: &str) -> bool {
    let indent_bytes: usize = line
        .chars()
        .take_while(|ch| matches!(ch, ' ' | '\t'))
        .map(char::len_utf8)
        .sum();
    if indent_bytes == 0 {
        return false;
    }
    let trimmed = line[indent_bytes..].trim();
    (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
        || (trimmed.starts_with('(') && trimmed.ends_with(')'))
}

fn find_open_title_quote(input: &str, close_quote: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    (0..close_quote).rev().find(|&index| {
        bytes[index] == b'"'
            && !is_escaped_byte(input, index)
            && index > 0
            && bytes[index - 1].is_ascii_whitespace()
    })
}
