//! Line-based text buffer and cursor navigation engine.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorBuffer {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub preferred_col: usize,
}

impl EditorBuffer {
    /// Creates a new buffer from initial text. Guarantees at least one line exists.
    pub fn new(text: &str) -> Self {
        let clean = text.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<String> = if clean.is_empty() {
            vec![String::new()]
        } else {
            clean.split('\n').map(String::from).collect()
        };

        Self {
            lines,
            cursor_row: 0,
            cursor_col: 0,
            preferred_col: 0,
        }
    }

    /// Returns the character count of a given line.
    #[inline]
    pub fn line_char_count(&self, row: usize) -> usize {
        self.lines.get(row).map_or(0, |l| l.chars().count())
    }

    /// Inserts a single character at the current cursor position.
    pub fn insert_char(&mut self, c: char) {
        if self.cursor_row >= self.lines.len() {
            self.lines.push(String::new());
            self.cursor_row = self.lines.len() - 1;
        }

        let line = &mut self.lines[self.cursor_row];
        let byte_offset = line
            .char_indices()
            .nth(self.cursor_col)
            .map_or(line.len(), |(idx, _)| idx);

        line.insert(byte_offset, c);
        self.cursor_col += 1;
        self.preferred_col = self.cursor_col;
    }

    /// Inserts a string at the current cursor position. Handles multiline insertion.
    pub fn insert_str(&mut self, s: &str) {
        for c in s.chars() {
            if c == '\n' {
                self.new_line();
            } else {
                self.insert_char(c);
            }
        }
    }

    /// Backspace deletes the character before the cursor, or joins with previous line.
    pub fn backspace(&mut self) {
        if self.cursor_col > 0 {
            if let Some(line) = self.lines.get_mut(self.cursor_row) {
                let remove_col = self.cursor_col - 1;
                let char_byte_range = line.char_indices().nth(remove_col).map(|(start, ch)| {
                    (start, start + ch.len_utf8())
                });

                if let Some((start, end)) = char_byte_range {
                    line.drain(start..end);
                    self.cursor_col -= 1;
                    self.preferred_col = self.cursor_col;
                }
            }
        } else if self.cursor_row > 0 {
            // Join with previous line
            let current_line = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            let prev_line = &mut self.lines[self.cursor_row];
            let prev_char_len = prev_line.chars().count();
            prev_line.push_str(&current_line);

            self.cursor_col = prev_char_len;
            self.preferred_col = self.cursor_col;
        }
    }

    /// Delete removes the character under the cursor, or pulls up the next line.
    pub fn delete(&mut self) {
        if self.cursor_row >= self.lines.len() {
            return;
        }

        let line_len = self.line_char_count(self.cursor_row);
        if self.cursor_col < line_len {
            let line = &mut self.lines[self.cursor_row];
            let char_byte_range = line.char_indices().nth(self.cursor_col).map(|(start, ch)| {
                (start, start + ch.len_utf8())
            });

            if let Some((start, end)) = char_byte_range {
                line.drain(start..end);
            }
        } else if self.cursor_row + 1 < self.lines.len() {
            // Pull up next line
            let next_line = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next_line);
        }
    }

    /// Smart Enter: splits current line with markdown list/quote continuation.
    pub fn new_line(&mut self) {
        if self.cursor_row >= self.lines.len() {
            self.lines.push(String::new());
            self.cursor_row = self.lines.len() - 1;
            self.cursor_col = 0;
            self.preferred_col = 0;
            return;
        }

        let current_line = &self.lines[self.cursor_row];
        let (raw_prefix, is_empty_marker) = detect_list_continuation(current_line);

        // If the line only contains the list prefix without text, clear the marker
        if is_empty_marker {
            self.lines[self.cursor_row].clear();
            self.cursor_col = 0;
            self.preferred_col = 0;
            return;
        }

        // Only continue prefix if the split occurs at or after the prefix
        let prefix = if self.cursor_col >= raw_prefix.chars().count() {
            raw_prefix
        } else {
            String::new()
        };

        // Split current line at cursor_col
        let byte_offset = current_line
            .char_indices()
            .nth(self.cursor_col)
            .map_or(current_line.len(), |(idx, _)| idx);

        let left_part = current_line[..byte_offset].to_string();
        let right_part = current_line[byte_offset..].to_string();

        self.lines[self.cursor_row] = left_part;
        let new_line_content = format!("{}{}", prefix, right_part);
        let new_cursor_col = prefix.chars().count();

        self.lines.insert(self.cursor_row + 1, new_line_content);
        self.cursor_row += 1;
        self.cursor_col = new_cursor_col;
        self.preferred_col = self.cursor_col;
    }

    /// Moves cursor left by one character, wrapping to previous line if at start.
    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.line_char_count(self.cursor_row);
        }
        self.preferred_col = self.cursor_col;
    }

    /// Moves cursor right by one character, wrapping to next line if at end.
    pub fn move_right(&mut self) {
        let line_len = self.line_char_count(self.cursor_row);
        if self.cursor_col < line_len {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
        self.preferred_col = self.cursor_col;
    }

    /// Moves cursor up to previous line, preserving preferred column.
    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            let line_len = self.line_char_count(self.cursor_row);
            self.cursor_col = self.preferred_col.min(line_len);
        }
    }

    /// Moves cursor down to next line, preserving preferred column.
    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            let line_len = self.line_char_count(self.cursor_row);
            self.cursor_col = self.preferred_col.min(line_len);
        }
    }

    /// Jumps to start of current line.
    pub fn move_home(&mut self) {
        self.cursor_col = 0;
        self.preferred_col = 0;
    }

    /// Jumps to end of current line.
    pub fn move_end(&mut self) {
        self.cursor_col = self.line_char_count(self.cursor_row);
        self.preferred_col = self.cursor_col;
    }

    /// Safely sets the cursor to a specific row and column.
    pub fn set_cursor(&mut self, row: usize, col: usize) {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.cursor_row = row.min(self.lines.len() - 1);
        let line_len = self.line_char_count(self.cursor_row);
        self.cursor_col = col.min(line_len);
        self.preferred_col = self.cursor_col;
    }

    /// Toggles a task checkbox `- [ ] ` <-> `- [x] ` on the given line.
    pub fn toggle_task(&mut self, row: usize) {
        if let Some(line) = self.lines.get_mut(row) {
            if let Some(rest) = line.strip_prefix("- [ ] ") {
                *line = format!("- [x] {}", rest);
            } else if let Some(rest) = line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] ")) {
                *line = format!("- [ ] {}", rest);
            }
        }
    }

    /// Calculates total words in the buffer.
    pub fn word_count(&self) -> usize {
        self.lines
            .iter()
            .map(|line| line.split_whitespace().count())
            .sum()
    }

    /// Calculates total characters in the buffer.
    pub fn char_count(&self) -> usize {
        self.lines.iter().map(|line| line.chars().count()).sum()
    }
}

impl std::fmt::Display for EditorBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.lines.join("\n"))
    }
}

/// Helper to detect markdown list or blockquote continuation on Enter.
fn detect_list_continuation(line: &str) -> (String, bool) {
    if let Some(rest) = line.strip_prefix("- [ ] ").or_else(|| line.strip_prefix("- [x] ")).or_else(|| line.strip_prefix("- [X] ")) {
        return ("- [ ] ".to_string(), rest.trim().is_empty());
    }
    if let Some(rest) = line.strip_prefix("- ") {
        return ("- ".to_string(), rest.trim().is_empty());
    }
    if let Some(rest) = line.strip_prefix("* ") {
        return ("* ".to_string(), rest.trim().is_empty());
    }
    if let Some(rest) = line.strip_prefix("> ") {
        return ("> ".to_string(), rest.trim().is_empty());
    }
    // Numbered list: e.g. "1. "
    if let Some(dot_idx) = line.find(". ") {
        if let Ok(num) = line[..dot_idx].parse::<usize>() {
            let rest = &line[dot_idx + 2..];
            return (format!("{}. ", num + 1), rest.trim().is_empty());
        }
    }

    (String::new(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_buffer_creation_and_insertion() {
        let mut buf = EditorBuffer::new("hello\nworld");
        assert_eq!(buf.lines.len(), 2);
        assert_eq!(buf.cursor_row, 0);
        assert_eq!(buf.cursor_col, 0);

        buf.insert_char('X');
        assert_eq!(buf.lines[0], "Xhello");
        assert_eq!(buf.cursor_col, 1);

        buf.insert_str("YZ");
        assert_eq!(buf.lines[0], "XYZhello");
        assert_eq!(buf.cursor_col, 3);
    }

    #[test]
    fn test_backspace_within_line_and_across_lines() {
        let mut buf = EditorBuffer::new("abc\ndef");
        buf.cursor_row = 0;
        buf.cursor_col = 2; // after 'b'
        buf.backspace();
        assert_eq!(buf.lines[0], "ac");
        assert_eq!(buf.cursor_col, 1);

        // Backspace at start of line 1 joins with line 0
        buf.cursor_row = 1;
        buf.cursor_col = 0;
        buf.backspace();
        assert_eq!(buf.lines.len(), 1);
        assert_eq!(buf.lines[0], "acdef");
        assert_eq!(buf.cursor_row, 0);
        assert_eq!(buf.cursor_col, 2);
    }

    #[test]
    fn test_delete_within_line_and_across_lines() {
        let mut buf = EditorBuffer::new("abc\ndef");
        buf.cursor_row = 0;
        buf.cursor_col = 1; // at 'b'
        buf.delete();
        assert_eq!(buf.lines[0], "ac");

        // Delete at end of line 0 pulls line 1 up
        buf.cursor_col = 2;
        buf.delete();
        assert_eq!(buf.lines.len(), 1);
        assert_eq!(buf.lines[0], "acdef");
    }

    #[test]
    fn test_new_line_split_and_list_continuation() {
        let mut buf = EditorBuffer::new("- [ ] first item");
        buf.cursor_row = 0;
        buf.cursor_col = buf.lines[0].len();
        buf.new_line();
        assert_eq!(buf.lines.len(), 2);
        assert_eq!(buf.lines[0], "- [ ] first item");
        assert_eq!(buf.lines[1], "- [ ] ");
        assert_eq!(buf.cursor_row, 1);
        assert_eq!(buf.cursor_col, 6);

        // Pressing new_line on empty list item clears it
        buf.new_line();
        assert_eq!(buf.lines.len(), 2);
        assert_eq!(buf.lines[1], "");
        assert_eq!(buf.cursor_col, 0);
    }

    #[test]
    fn test_new_line_at_start_of_list_marker_does_not_duplicate_prefix() {
        let mut buf = EditorBuffer::new("- [ ] task item");
        buf.set_cursor(0, 0);
        buf.new_line();
        assert_eq!(buf.lines.len(), 2);
        assert_eq!(buf.lines[0], "");
        assert_eq!(buf.lines[1], "- [ ] task item");
    }

    #[test]
    fn test_crlf_normalization() {
        let buf = EditorBuffer::new("hello\r\nworld\r\n!");
        assert_eq!(buf.lines, vec!["hello", "world", "!"]);
    }

    #[test]
    fn test_uppercase_task_marker_continuation() {
        let mut buf = EditorBuffer::new("- [X] done");
        buf.set_cursor(0, 10);
        buf.new_line();
        assert_eq!(buf.lines[1], "- [ ] ");
    }

    #[test]
    fn test_cursor_navigation_and_clamping() {
        let mut buf = EditorBuffer::new("short\nlonger line");
        buf.set_cursor(1, 10);
        assert_eq!(buf.cursor_col, 10);
        assert_eq!(buf.preferred_col, 10);

        buf.move_up();
        assert_eq!(buf.cursor_row, 0);
        assert_eq!(buf.cursor_col, 5); // clamped to "short".len()

        buf.move_down();
        assert_eq!(buf.cursor_row, 1);
        assert_eq!(buf.cursor_col, 10); // restored preferred_col

        buf.move_left();
        assert_eq!(buf.cursor_col, 9);

        buf.move_right();
        assert_eq!(buf.cursor_col, 10);

        buf.move_home();
        assert_eq!(buf.cursor_col, 0);

        buf.move_end();
        assert_eq!(buf.cursor_col, 11);

        assert_eq!(buf.to_string(), "short\nlonger line");
    }

    #[test]
    fn test_toggle_task_checkbox() {
        let mut buf = EditorBuffer::new("- [ ] task one\n- [x] task two");
        buf.toggle_task(0);
        assert_eq!(buf.lines[0], "- [x] task one");

        buf.toggle_task(1);
        assert_eq!(buf.lines[1], "- [ ] task two");
    }

    #[test]
    fn test_metrics_words_and_chars() {
        let buf = EditorBuffer::new("Hello world!\nTwo lines.");
        assert_eq!(buf.word_count(), 4);
        assert_eq!(buf.char_count(), 22);
    }
}
