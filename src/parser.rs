#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Code(String),
    Bold(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph(Vec<InlineSpan>),
    Heading(u8, Vec<InlineSpan>),
    Blockquote(Vec<InlineSpan>),
    CodeFenceStart(String),
    CodeLine(String),
    CodeFenceEnd,
}

/// Parses inline spans (`code` and **bold**) once confirmed by a trailing space or end-of-line.
pub fn parse_inline_spans(line: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Inline code: `...` followed by space or already committed
        if chars[i] == '`' {
            if let Some(close_offset) = chars[i + 1..].iter().position(|&c| c == '`') {
                let end_idx = i + 1 + close_offset;
                // Trigger live inline code pill once space is pressed after closing backtick
                // or if another token follows
                let committed = end_idx + 1 < chars.len();
                if committed && close_offset > 0 {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let code_str: String = chars[i + 1..end_idx].iter().collect();
                    spans.push(InlineSpan::Code(code_str));
                    i = end_idx + 1;
                    continue;
                }
            }
        }

        // Bold: **...** followed by space/char
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            let rest = &chars[i + 2..];
            if let Some(close_offset) = rest
                .windows(2)
                .position(|w| w[0] == '*' && w[1] == '*')
            {
                let end_idx = i + 2 + close_offset;
                let committed = end_idx + 2 < chars.len();
                if committed && close_offset > 0 {
                    if !current.is_empty() {
                        spans.push(InlineSpan::Plain(std::mem::take(&mut current)));
                    }
                    let bold_str: String = chars[i + 2..end_idx].iter().collect();
                    spans.push(InlineSpan::Bold(bold_str));
                    i = end_idx + 2;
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

/// Parses the raw document lines into live blocks triggered by prefixes + space (`> `, `# `, ```).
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

        // Live Blockquote trigger: `> ` (greater-than followed by space)
        if let Some(stripped) = line.strip_prefix("> ") {
            blocks.push((idx, BlockKind::Blockquote(parse_inline_spans(stripped))));
        } else if let Some(stripped) = line.strip_prefix("### ") {
            blocks.push((idx, BlockKind::Heading(3, parse_inline_spans(stripped))));
        } else if let Some(stripped) = line.strip_prefix("## ") {
            blocks.push((idx, BlockKind::Heading(2, parse_inline_spans(stripped))));
        } else if let Some(stripped) = line.strip_prefix("# ") {
            blocks.push((idx, BlockKind::Heading(1, parse_inline_spans(stripped))));
        } else {
            blocks.push((idx, BlockKind::Paragraph(parse_inline_spans(line))));
        }
    }

    blocks
}