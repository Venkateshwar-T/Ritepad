//! Live Markdown shortcut triggers for in-place block conversion.

use super::state::BlockKind;

/// Live-detects a Markdown prefix typed by the user and returns the corresponding
/// [`BlockKind`] and the prefix length in bytes to strip from visible text.
pub fn detect_markdown_shortcut(value: &str) -> Option<(BlockKind, usize)> {
    // Headings 1..=6
    if value.starts_with("###### ") {
        return Some((BlockKind::Heading { level: 6 }, 7));
    }
    if value.starts_with("##### ") {
        return Some((BlockKind::Heading { level: 5 }, 6));
    }
    if value.starts_with("#### ") {
        return Some((BlockKind::Heading { level: 4 }, 5));
    }
    if value.starts_with("### ") {
        return Some((BlockKind::Heading { level: 3 }, 4));
    }
    if value.starts_with("## ") {
        return Some((BlockKind::Heading { level: 2 }, 3));
    }
    if value.starts_with("# ") {
        return Some((BlockKind::Heading { level: 1 }, 2));
    }

    // Task lists: - [ ] or - [x] or -[] or -[ ]
    if value.starts_with("- [ ] ") {
        return Some((BlockKind::TaskListItem { checked: false }, 6));
    }
    if value.starts_with("- [x] ") || value.starts_with("- [X] ") {
        return Some((BlockKind::TaskListItem { checked: true }, 6));
    }
    if value.starts_with("- [ ]") {
        return Some((BlockKind::TaskListItem { checked: false }, 5));
    }
    if value.starts_with("- [x]") || value.starts_with("- [X]") {
        return Some((BlockKind::TaskListItem { checked: true }, 5));
    }
    if value.starts_with("-[ ] ") {
        return Some((BlockKind::TaskListItem { checked: false }, 5));
    }
    if value.starts_with("-[ ]") {
        return Some((BlockKind::TaskListItem { checked: false }, 4));
    }
    if value.starts_with("-[x] ") || value.starts_with("-[X] ") {
        return Some((BlockKind::TaskListItem { checked: true }, 5));
    }
    if value.starts_with("-[x]") || value.starts_with("-[X]") {
        return Some((BlockKind::TaskListItem { checked: true }, 4));
    }
    if value.starts_with("-[] ") {
        return Some((BlockKind::TaskListItem { checked: false }, 4));
    }
    if value.starts_with("-[]") {
        return Some((BlockKind::TaskListItem { checked: false }, 3));
    }

    // Bulleted lists: - or * or +
    if value.starts_with("- ") || value.starts_with("* ") || value.starts_with("+ ") {
        return Some((BlockKind::BulletedListItem, 2));
    }

    // Numbered lists: [1..999999999]. or )
    if let Some((num, prefix_len)) = parse_numbered_shortcut(value) {
        return Some((BlockKind::NumberedListItem { number: num }, prefix_len));
    }

    // Quote: >
    if value.starts_with("> ") {
        return Some((BlockKind::Quote, 2));
    }

    // Thematic break / Separator: --- or *** or ___ followed by space
    if (value.starts_with("--- ") || value.starts_with("*** ") || value.starts_with("___ "))
        && value.trim().len() >= 3
    {
        return Some((BlockKind::Separator, value.len()));
    }

    // Code block opening: ``` or ~~~
    if value.starts_with("```") || value.starts_with("~~~") {
        return Some((
            BlockKind::CodeBlock {
                language: None,
            },
            3,
        ));
    }

    None
}

fn parse_numbered_shortcut(value: &str) -> Option<(usize, usize)> {
    let digit_len = value.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 || digit_len > 9 {
        return None;
    }

    let num: usize = value[..digit_len].parse().ok()?;
    let bytes = value.as_bytes();
    let marker = *bytes.get(digit_len)?;
    if marker != b'.' && marker != b')' {
        return None;
    }

    let separator = *bytes.get(digit_len + 1)?;
    if separator == b' ' || separator == b'\t' {
        Some((num, digit_len + 2))
    } else {
        None
    }
}
