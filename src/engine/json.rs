//! High-performance JSON auto-formatting, syntax highlighting, bracket matching, and code folding.

use std::collections::{HashMap, HashSet};
use gpui::{rgba, Font, Hsla, TextRun};

/// Auto-formats a JSON string with clean 2-space indentation.
pub fn format_json(input: &str) -> Result<String, String> {
    let parsed: serde_json::Value = serde_json::from_str(input)
        .map_err(|e| format!("Invalid JSON: {}", e))?;
    serde_json::to_string_pretty(&parsed)
        .map_err(|e| format!("Formatting error: {}", e))
}

/// Minifies a valid JSON string by removing whitespace outside string values.
pub fn minify_json(input: &str) -> Result<String, String> {
    let parsed: serde_json::Value = serde_json::from_str(input)
        .map_err(|e| format!("Invalid JSON: {}", e))?;
    serde_json::to_string(&parsed)
        .map_err(|e| format!("Minification error: {}", e))
}

/// Represents a syntax diagnostic error detected by JSON validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonDiagnostic {
    pub line: usize,   // 0-indexed line number
    pub column: usize, // 0-indexed column number
    pub message: String,
}

/// Non-blocking validation returning precise error location and message without allocating a Value DOM.
pub fn validate_json(content: &str) -> Option<JsonDiagnostic> {
    if content.trim().is_empty() {
        return None;
    }
    match serde_json::from_str::<serde::de::IgnoredAny>(content) {
        Ok(_) => None,
        Err(e) => {
            let line = e.line().saturating_sub(1);
            let column = e.column().saturating_sub(1);
            let raw_msg = e.to_string();
            let message = if let Some(idx) = raw_msg.find(" at line ") {
                raw_msg[..idx].to_string()
            } else {
                raw_msg
            };
            Some(JsonDiagnostic {
                line,
                column,
                message,
            })
        }
    }
}

/// Token classification for syntax highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonTokenType {
    Key,
    StringValue,
    Number,
    Boolean,
    Null,
    Punctuation,
    Bracket(usize), // bracket depth
    Whitespace,
}

impl JsonTokenType {
    /// Palette mapped directly to DESIGN.md Section 4.4 reference colors.
    pub fn color(&self, is_dark: bool, default_text_color: Hsla) -> Hsla {
        if is_dark {
            match self {
                JsonTokenType::Key => rgba(0x8be9fdff).into(),          // #8BE9FD
                JsonTokenType::StringValue => rgba(0xf1a77cff).into(), // #F1A77C
                JsonTokenType::Number => rgba(0xbd93f9ff).into(),      // #BD93F9
                JsonTokenType::Boolean => rgba(0x50b4e9ff).into(),     // #50B4E9
                JsonTokenType::Null => rgba(0xff79c6ff).into(),        // #FF79C6
                JsonTokenType::Punctuation => rgba(0x9295a5ff).into(), // #9295A5
                JsonTokenType::Bracket(depth) => match depth % 3 {
                    0 => rgba(0xe5c07bff).into(), // #E5C07B Gold
                    1 => rgba(0xbd93f9ff).into(), // #BD93F9 Violet
                    _ => rgba(0x8be9fdff).into(), // #8BE9FD Cyan
                },
                JsonTokenType::Whitespace => default_text_color,
            }
        } else {
            match self {
                JsonTokenType::Key => rgba(0x0550aeff).into(),          // #0550AE
                JsonTokenType::StringValue => rgba(0x0a7b43ff).into(), // #0A7B43
                JsonTokenType::Number => rgba(0x8250dfff).into(),      // #8250DF
                JsonTokenType::Boolean => rgba(0x0969daff).into(),     // #0969DA
                JsonTokenType::Null => rgba(0xbf3989ff).into(),        // #BF3989
                JsonTokenType::Punctuation => rgba(0x57606aff).into(), // #57606A
                JsonTokenType::Bracket(depth) => match depth % 3 {
                    0 => rgba(0xd97706ff).into(), // #D97706 Amber
                    1 => rgba(0x7c3aedff).into(), // #7C3AED Violet
                    _ => rgba(0x0284c7ff).into(), // #0284C7 Cyan
                },
                JsonTokenType::Whitespace => default_text_color,
            }
        }
    }
}

/// Highlighting token with byte range and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonToken {
    pub range: std::ops::Range<usize>,
    pub token_type: JsonTokenType,
}

/// Tokenizes a single line of JSON with depth awareness.
pub fn tokenize_json_line(line: &str, start_depth: usize) -> (Vec<JsonToken>, usize) {
    let mut tokens = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut depth = start_depth;

    while i < bytes.len() {
        let b = bytes[i];

        // Whitespace
        if b.is_ascii_whitespace() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            tokens.push(JsonToken {
                range: start..i,
                token_type: JsonTokenType::Whitespace,
            });
            continue;
        }

        // Brackets
        if b == b'{' || b == b'[' {
            tokens.push(JsonToken {
                range: i..i + 1,
                token_type: JsonTokenType::Bracket(depth),
            });
            depth += 1;
            i += 1;
            continue;
        }

        if b == b'}' || b == b']' {
            depth = depth.saturating_sub(1);
            tokens.push(JsonToken {
                range: i..i + 1,
                token_type: JsonTokenType::Bracket(depth),
            });
            i += 1;
            continue;
        }

        // Colons, commas
        if b == b':' || b == b',' {
            tokens.push(JsonToken {
                range: i..i + 1,
                token_type: JsonTokenType::Punctuation,
            });
            i += 1;
            continue;
        }

        // Strings (Key or StringValue)
        if b == b'"' {
            let start = i;
            i += 1;
            let mut escaped = false;
            while i < bytes.len() {
                if escaped {
                    escaped = false;
                } else if bytes[i] == b'\\' {
                    escaped = true;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }

            // Check if followed by colon (ignoring whitespace) -> it's a Key
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let is_key = j < bytes.len() && bytes[j] == b':';

            tokens.push(JsonToken {
                range: start..i,
                token_type: if is_key {
                    JsonTokenType::Key
                } else {
                    JsonTokenType::StringValue
                },
            });
            continue;
        }

        // Numbers
        if b.is_ascii_digit() || b == b'-' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || bytes[i] == b'.'
                    || bytes[i] == b'e'
                    || bytes[i] == b'E'
                    || bytes[i] == b'+'
                    || bytes[i] == b'-')
            {
                i += 1;
            }
            tokens.push(JsonToken {
                range: start..i,
                token_type: JsonTokenType::Number,
            });
            continue;
        }

        // Keywords: true, false, null
        if line[i..].starts_with("true") {
            tokens.push(JsonToken {
                range: i..i + 4,
                token_type: JsonTokenType::Boolean,
            });
            i += 4;
            continue;
        }
        if line[i..].starts_with("false") {
            tokens.push(JsonToken {
                range: i..i + 5,
                token_type: JsonTokenType::Boolean,
            });
            i += 5;
            continue;
        }
        if line[i..].starts_with("null") {
            tokens.push(JsonToken {
                range: i..i + 4,
                token_type: JsonTokenType::Null,
            });
            i += 4;
            continue;
        }

        // Other char fallback
        let ch = line[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();
        tokens.push(JsonToken {
            range: i..i + ch_len,
            token_type: JsonTokenType::Punctuation,
        });
        i += ch_len;
    }

    (tokens, depth)
}

/// Converts JSON tokens to GPUI TextRuns for rendering with theme awareness.
pub fn highlight_json_line_runs(
    line: &str,
    start_depth: usize,
    font: Font,
    is_dark: bool,
    default_text_color: Hsla,
) -> (Vec<TextRun>, usize) {
    let (tokens, end_depth) = tokenize_json_line(line, start_depth);
    if tokens.is_empty() {
        return (
            vec![TextRun {
                len: line.len(),
                font,
                color: default_text_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            end_depth,
        );
    }

    let runs = tokens
        .into_iter()
        .map(|tok| {
            let color = tok.token_type.color(is_dark, default_text_color);
            TextRun {
                len: tok.range.end - tok.range.start,
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }
        })
        .collect();

    (runs, end_depth)
}

/// Finds the matching bracket pair if cursor is on or immediately adjacent to a bracket
/// using a single-pass bracket stack that validates opening/closing types and skips strings.
pub fn find_matching_bracket(
    lines: &[String],
    cursor_line: usize,
    cursor_col: usize,
) -> Option<((usize, usize), (usize, usize))> {
    if lines.is_empty() || cursor_line >= lines.len() {
        return None;
    }

    let line = &lines[cursor_line];
    let bytes = line.as_bytes();

    let target_col = if cursor_col < bytes.len() && matches!(bytes[cursor_col], b'{' | b'[' | b'}' | b']') {
        Some(cursor_col)
    } else if cursor_col > 0 && cursor_col - 1 < bytes.len() && matches!(bytes[cursor_col - 1], b'{' | b'[' | b'}' | b']') {
        Some(cursor_col - 1)
    } else {
        None
    }?;

    let is_open_target = matches!(bytes[target_col], b'{' | b'[');
    let mut stack: Vec<(u8, usize, usize)> = Vec::new();
    let mut tracking_open = false;
    let mut open_depth = 0usize;

    for (l, l_str) in lines.iter().enumerate() {
        if !is_open_target && l > cursor_line {
            break;
        }
        let mut in_string = false;
        let mut escaped = false;

        for (c, &b) in l_str.as_bytes().iter().enumerate() {
            let is_target = l == cursor_line && c == target_col;
            if in_string {
                if is_target {
                    return None;
                }
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }

            if b == b'"' {
                in_string = true;
                continue;
            }

            if b == b'{' || b == b'[' {
                if is_open_target && is_target {
                    tracking_open = true;
                    open_depth = stack.len();
                }
                stack.push((b, l, c));
            } else if b == b'}' || b == b']' {
                let expected_open = if b == b'}' { b'{' } else { b'[' };
                let Some((open_b, open_l, open_c)) = stack.pop() else {
                    if is_target {
                        return None;
                    }
                    continue;
                };
                if open_b != expected_open {
                    if tracking_open && stack.len() <= open_depth {
                        return None;
                    }
                    if is_target {
                        return None;
                    }
                    continue;
                }
                if tracking_open && stack.len() == open_depth {
                    return Some(((cursor_line, target_col), (l, c)));
                }
                if !is_open_target && is_target {
                    return Some(((cursor_line, target_col), (open_l, open_c)));
                }
            }
        }
    }

    None
}

#[derive(Debug, Clone)]
enum JsonPathScope {
    Object { active_key: Option<String> },
    Array { index: usize },
}

/// Resolves the JSON path (e.g. `$.users[0].name`) corresponding to the given line and column.
pub fn json_path_at(lines: &[String], cursor_line: usize, cursor_col: usize) -> Option<String> {
    if lines.is_empty() || cursor_line >= lines.len() {
        return Some("$".to_string());
    }

    let mut stack: Vec<JsonPathScope> = Vec::new();

    for (l_idx, line) in lines.iter().enumerate() {
        let is_target_line = l_idx == cursor_line;
        let bytes = line.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if is_target_line && i >= cursor_col {
                return Some(build_path_string(&stack));
            }

            let b = bytes[i];

            if b == b'"' {
                let start = i + 1;
                i += 1;
                let mut esc = false;
                while i < bytes.len() {
                    if esc {
                        esc = false;
                    } else if bytes[i] == b'\\' {
                        esc = true;
                    } else if bytes[i] == b'"' {
                        break;
                    }
                    i += 1;
                }
                let str_val = line.get(start..i).unwrap_or("");
                if i < bytes.len() {
                    i += 1;
                }

                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    if let Some(JsonPathScope::Object { active_key }) = stack.last_mut() {
                        *active_key = Some(str_val.to_string());
                    }
                    i = j + 1;
                }
                continue;
            }

            match b {
                b'{' => {
                    stack.push(JsonPathScope::Object { active_key: None });
                }
                b'}' => {
                    stack.pop();
                }
                b'[' => {
                    stack.push(JsonPathScope::Array { index: 0 });
                }
                b']' => {
                    stack.pop();
                }
                b',' => {
                    if let Some(top) = stack.last_mut() {
                        match top {
                            JsonPathScope::Object { active_key } => {
                                *active_key = None;
                            }
                            JsonPathScope::Array { index } => {
                                *index += 1;
                            }
                        }
                    }
                }
                _ => {}
            }

            i += 1;
        }

        if is_target_line {
            return Some(build_path_string(&stack));
        }
    }

    Some(build_path_string(&stack))
}

fn build_path_string(stack: &[JsonPathScope]) -> String {
    let mut path = String::from("$");
    for scope in stack {
        match scope {
            JsonPathScope::Object { active_key: Some(k) } => {
                path.push('.');
                path.push_str(k);
            }
            JsonPathScope::Object { active_key: None } => {}
            JsonPathScope::Array { index } => {
                path.push_str(&format!("[{}]", index));
            }
        }
    }
    path
}

/// Manages code folding state for JSON blocks (`{}` and `[]`).
#[derive(Debug, Clone, Default)]
pub struct JsonFoldManager {
    /// Line indices that are currently collapsed.
    collapsed_lines: HashSet<usize>,
    /// Precomputed outermost matching block ends: `start_line -> end_line`.
    fold_ends: HashMap<usize, usize>,
    /// Sorted, merged inclusive line intervals currently hidden inside collapsed folds.
    hidden_ranges: Vec<(usize, usize)>,
}

impl JsonFoldManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn rebuild_hidden_ranges(&mut self) {
        self.hidden_ranges.clear();
        let mut intervals: Vec<(usize, usize)> = self
            .collapsed_lines
            .iter()
            .filter_map(|&start| {
                self.fold_ends
                    .get(&start)
                    .filter(|&&end| end > start)
                    .map(|&end| (start + 1, end))
            })
            .collect();
        if intervals.is_empty() {
            return;
        }
        intervals.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(intervals.len());
        for (s, e) in intervals {
            if let Some(last) = merged.last_mut()
                && s <= last.1 + 1
            {
                last.1 = last.1.max(e);
            } else {
                merged.push((s, e));
            }
        }
        self.hidden_ranges = merged;
    }

    /// Recomputes all foldable blocks from the document lines in linear time.
    pub fn update_from_lines(&mut self, lines: &[String]) {
        self.fold_ends.clear();
        let mut bracket_stack: Vec<(char, usize)> = Vec::new();

        for (line_idx, line) in lines.iter().enumerate() {
            let mut in_string = false;
            let mut escaped = false;

            for b in line.bytes() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b'"' {
                        in_string = false;
                    }
                    continue;
                }

                if b == b'"' {
                    in_string = true;
                    continue;
                }

                if b == b'{' || b == b'[' {
                    bracket_stack.push((b as char, line_idx));
                } else if (b == b'}' || b == b']')
                    && let Some((open_char, start_line)) = bracket_stack.pop()
                {
                    let expected_open = if b == b'}' { '{' } else { '[' };
                    if open_char == expected_open && start_line < line_idx {
                        // Track the outermost multi-line span when multiple brackets open on the same line.
                        self.fold_ends
                            .entry(start_line)
                            .and_modify(|end| *end = (*end).max(line_idx))
                            .or_insert(line_idx);
                    }
                }
            }
        }

        // Prune orphaned collapsed lines that are no longer foldable after edits.
        self.collapsed_lines
            .retain(|line_idx| self.fold_ends.contains_key(line_idx));
        self.rebuild_hidden_ranges();
    }

    /// Checks if a line is the start of a multi-line foldable block in O(1).
    pub fn get_fold_end(&self, line_idx: usize) -> Option<usize> {
        self.fold_ends.get(&line_idx).copied()
    }

    /// Toggles the collapsed state for a block starting at `line_idx`.
    pub fn toggle_fold(&mut self, line_idx: usize) {
        if self.collapsed_lines.remove(&line_idx) {
            self.rebuild_hidden_ranges();
        } else if self.fold_ends.contains_key(&line_idx) {
            self.collapsed_lines.insert(line_idx);
            self.rebuild_hidden_ranges();
        }
    }

    /// Returns whether the block starting at `line_idx` is currently collapsed.
    pub fn is_folded(&self, line_idx: usize) -> bool {
        self.collapsed_lines.contains(&line_idx)
    }

    /// Returns whether a given line is hidden because it is inside an active collapsed block in O(log C).
    pub fn is_line_hidden(&self, line_idx: usize) -> bool {
        let idx = self
            .hidden_ranges
            .partition_point(|&(start, _)| start <= line_idx);
        idx > 0 && line_idx <= self.hidden_ranges[idx - 1].1
    }

    /// Generates a collapsed inline preview for a block header line, e.g. ` { ... }` or ` [ ... ]`.
    pub fn collapsed_preview_text(&self, _line_idx: usize, original_text: &str) -> String {
        let trimmed_end = original_text.trim_end();
        if trimmed_end.ends_with('{') {
            format!("{} ... }}", trimmed_end)
        } else if trimmed_end.ends_with('[') {
            format!("{} ... ]", trimmed_end)
        } else {
            format!("{} ...", trimmed_end)
        }
    }
}
