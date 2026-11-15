//! Markdown block and inline span tokenizer.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    Code(String),
    Strikethrough(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8, Vec<InlineSpan>),
    Blockquote(Vec<InlineSpan>),
    TaskList(bool, Vec<InlineSpan>),
    BulletList(Vec<InlineSpan>),
    NumberedList(usize, Vec<InlineSpan>),
    CodeFenceStart(String),
    CodeLine(String),
    CodeFenceEnd,
    HorizontalRule,
    Paragraph(Vec<InlineSpan>),
}

/// Parses inline spans (bold, italic, code, strikethrough) from a line of text.
pub fn parse_inline_spans(line: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Strikethrough: ~~...~~
        if i + 1 < chars.len() && chars[i] == '~' && chars[i + 1] == '~' {
            let rest = &chars[i + 2..];
            if let Some(close_offset) = rest.windows(2).position(|w| w[0] == '~' && w[1] == '~') {
                if close_offset > 0 {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let content: String = rest[..close_offset].iter().collect();
                    spans.push(InlineSpan::Strikethrough(content));
                    i += 2 + close_offset + 2;
                    continue;
                }
            }
        }

        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            let rest = &chars[i + 2..];
            if let Some(close_offset) = rest.windows(2).position(|w| w[0] == '*' && w[1] == '*') {
                if close_offset > 0 {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let content: String = rest[..close_offset].iter().collect();
                    spans.push(InlineSpan::Bold(content));
                    i += 2 + close_offset + 2;
                    continue;
                }
            }
        }

        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(close_offset) = chars[i + 1..].iter().position(|&c| c == '`') {
                if close_offset > 0 {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let content: String = chars[i + 1..i + 1 + close_offset].iter().collect();
                    spans.push(InlineSpan::Code(content));
                    i += 1 + close_offset + 1;
                    continue;
                }
            }
        }

        // Italic: *...* (single asterisk, not followed by another asterisk)
        if chars[i] == '*' {
            let rest = &chars[i + 1..];
            if let Some(close_offset) = rest.iter().position(|&c| c == '*') {
                if close_offset > 0 && (i + 1 + close_offset + 1 >= chars.len() || chars[i + 1 + close_offset + 1] != '*') {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let content: String = rest[..close_offset].iter().collect();
                    spans.push(InlineSpan::Italic(content));
                    i += 1 + close_offset + 1;
                    continue;
                }
            }
        }

        current.push(chars[i]);
        i += 1;
    }

    if !current.is_empty() || spans.is_empty() {
        spans.push(InlineSpan::Plain(current));
    }

    spans
}

/// Parses the raw document lines into categorized markdown blocks.
pub fn parse_blocks(raw: &str) -> Vec<(usize, BlockKind)> {
    let mut blocks = Vec::new();
    let mut in_code_block = false;

    for (idx, line) in raw.split('\n').enumerate() {
        if line.starts_with("```") {
            if !in_code_block {
                in_code_block = true;
                let lang = line.trim_start_matches('`').trim().to_string();
                blocks.push((idx, BlockKind::CodeFenceStart(lang)));
            } else {
                in_code_block = false;
                blocks.push((idx, BlockKind::CodeFenceEnd));
            }
            continue;
        }

        if in_code_block {
            blocks.push((idx, BlockKind::CodeLine(line.to_string())));
            continue;
        }

        // Horizontal rule: ---, ***, ___
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push((idx, BlockKind::HorizontalRule));
            continue;
        }

        // Task List: - [ ] or - [x]
        if let Some(rest) = line.strip_prefix("- [ ] ") {
            blocks.push((idx, BlockKind::TaskList(false, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] ")) {
            blocks.push((idx, BlockKind::TaskList(true, parse_inline_spans(rest))));
            continue;
        }

        // Blockquote: >
        if let Some(rest) = line.strip_prefix("> ") {
            blocks.push((idx, BlockKind::Blockquote(parse_inline_spans(rest))));
            continue;
        } else if line == ">" {
            blocks.push((idx, BlockKind::Blockquote(vec![InlineSpan::Plain(String::new())])));
            continue;
        }

        // Headings: # to ######
        if let Some(rest) = line.strip_prefix("###### ") {
            blocks.push((idx, BlockKind::Heading(6, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("##### ") {
            blocks.push((idx, BlockKind::Heading(5, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("#### ") {
            blocks.push((idx, BlockKind::Heading(4, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("### ") {
            blocks.push((idx, BlockKind::Heading(3, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            blocks.push((idx, BlockKind::Heading(2, parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ") {
            blocks.push((idx, BlockKind::Heading(1, parse_inline_spans(rest))));
            continue;
        }

        // Bullet lists: - or *
        if let Some(rest) = line.strip_prefix("- ") {
            blocks.push((idx, BlockKind::BulletList(parse_inline_spans(rest))));
            continue;
        }
        if let Some(rest) = line.strip_prefix("* ") {
            blocks.push((idx, BlockKind::BulletList(parse_inline_spans(rest))));
            continue;
        }

        // Numbered list: e.g. "1. "
        if let Some(dot_idx) = line.find(". ") {
            if let Ok(num) = line[..dot_idx].parse::<usize>() {
                let rest = &line[dot_idx + 2..];
                blocks.push((idx, BlockKind::NumberedList(num, parse_inline_spans(rest))));
                continue;
            }
        }

        // Regular paragraph
        blocks.push((idx, BlockKind::Paragraph(parse_inline_spans(line))));
    }

    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_headings() {
        let blocks = parse_blocks("# H1\n## H2\n### H3\n###### H6");
        assert_eq!(blocks.len(), 4);
        assert!(matches!(blocks[0].1, BlockKind::Heading(1, _)));
        assert!(matches!(blocks[1].1, BlockKind::Heading(2, _)));
        assert!(matches!(blocks[2].1, BlockKind::Heading(3, _)));
        assert!(matches!(blocks[3].1, BlockKind::Heading(6, _)));
    }

    #[test]
    fn test_parse_task_lists_and_bullets() {
        let blocks = parse_blocks("- [ ] Task 1\n- [x] Task 2\n- Bullet\n1. Numbered");
        assert_eq!(blocks.len(), 4);
        assert!(matches!(blocks[0].1, BlockKind::TaskList(false, _)));
        assert!(matches!(blocks[1].1, BlockKind::TaskList(true, _)));
        assert!(matches!(blocks[2].1, BlockKind::BulletList(_)));
        assert!(matches!(blocks[3].1, BlockKind::NumberedList(1, _)));
    }

    #[test]
    fn test_parse_rule_and_blockquote() {
        let blocks = parse_blocks("> Quote\n---");
        assert_eq!(blocks.len(), 2);
        assert!(matches!(blocks[0].1, BlockKind::Blockquote(_)));
        assert!(matches!(blocks[1].1, BlockKind::HorizontalRule));
    }

    #[test]
    fn test_parse_inline_spans() {
        let spans = parse_inline_spans("Text with **bold** and *italic* and `code` and ~~strike~~");
        assert!(spans.iter().any(|s| matches!(s, InlineSpan::Bold(t) if t == "bold")));
        assert!(spans.iter().any(|s| matches!(s, InlineSpan::Italic(t) if t == "italic")));
        assert!(spans.iter().any(|s| matches!(s, InlineSpan::Code(t) if t == "code")));
        assert!(spans.iter().any(|s| matches!(s, InlineSpan::Strikethrough(t) if t == "strike")));
    }
}
