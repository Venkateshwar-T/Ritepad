//! GitHub Flavored Markdown (GFM) table data structures, parsing, and serialization.

/// Alignment for a table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TableAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TableAlign {
    /// Parses a delimiter cell such as `:---`, `:---:`, or `---:`.
    pub fn from_delimiter_cell(cell: &str) -> Option<Self> {
        let trimmed = cell.trim();
        if trimmed.is_empty() || !trimmed.contains('-') {
            return None;
        }

        // Must consist only of ':', '-', and spaces
        if !trimmed.chars().all(|c| c == ':' || c == '-' || c == ' ' || c == '\t') {
            return None;
        }

        let starts_colon = trimmed.starts_with(':');
        let ends_colon = trimmed.ends_with(':');

        if starts_colon && ends_colon {
            Some(TableAlign::Center)
        } else if ends_colon {
            Some(TableAlign::Right)
        } else {
            Some(TableAlign::Left)
        }
    }

    /// Serializes alignment to markdown delimiter format matching given width.
    pub fn to_delimiter(self, width: usize) -> String {
        let w = width.max(3);
        match self {
            TableAlign::Left => format!(":{}", "-".repeat(w - 1)),
            TableAlign::Center => format!(":{}:", "-".repeat(w.saturating_sub(2).max(1))),
            TableAlign::Right => format!("{}:", "-".repeat(w - 1)),
        }
    }
}

/// Represents a structured GFM table with headers, rows, and column alignments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableData {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub alignments: Vec<TableAlign>,
}

impl TableData {
    /// Creates a new table with headers and alignments.
    pub fn new(headers: Vec<String>, alignments: Vec<TableAlign>, rows: Vec<Vec<String>>) -> Self {
        let col_count = headers.len().max(alignments.len());
        let mut final_headers = headers;
        final_headers.resize(col_count, String::new());
        let mut final_alignments = alignments;
        final_alignments.resize(col_count, TableAlign::Left);

        let normalized_rows = rows
            .into_iter()
            .map(|mut row| {
                row.resize(col_count, String::new());
                row
            })
            .collect();

        Self {
            headers: final_headers,
            rows: normalized_rows,
            alignments: final_alignments,
        }
    }

    /// Number of columns in this table.
    pub fn column_count(&self) -> usize {
        self.headers.len().max(self.alignments.len())
    }

    /// Total number of rows including header (header = row 0, data rows = rows 1..).
    pub fn total_row_count(&self) -> usize {
        1 + self.rows.len()
    }

    /// Gets cell content by coordinate `(row, col)`.
    /// `row == 0` is the header row; `row >= 1` are body rows (`row - 1`).
    pub fn get_cell(&self, row: usize, col: usize) -> Option<&str> {
        if row == 0 {
            self.headers.get(col).map(|s| s.as_str())
        } else {
            self.rows.get(row - 1).and_then(|r| r.get(col).map(|s| s.as_str()))
        }
    }

    /// Gets mutable cell content by coordinate `(row, col)`.
    pub fn get_cell_mut(&mut self, row: usize, col: usize) -> Option<&mut String> {
        let cols = self.column_count();
        if col >= cols {
            return None;
        }

        if row == 0 {
            if col >= self.headers.len() {
                self.headers.resize(cols, String::new());
            }
            self.headers.get_mut(col)
        } else {
            let row_idx = row - 1;
            if row_idx >= self.rows.len() {
                return None;
            }
            let row_vec = &mut self.rows[row_idx];
            if col >= row_vec.len() {
                row_vec.resize(cols, String::new());
            }
            row_vec.get_mut(col)
        }
    }

    /// Appends a new empty row to the table.
    pub fn add_row(&mut self) {
        let cols = self.column_count();
        self.rows.push(vec![String::new(); cols]);
    }

    /// Appends a new column to the table with default or specified alignment.
    pub fn append_column(&mut self, alignment: TableAlign) {
        self.headers.push(String::new());
        self.alignments.push(alignment);
        let new_cols = self.column_count();
        for row in &mut self.rows {
            row.resize(new_cols, String::new());
        }
    }

    /// Inserts a new column at the given index.
    pub fn insert_column(&mut self, col_idx: usize, alignment: TableAlign) {
        let cols = self.column_count();
        let idx = col_idx.min(cols);
        self.headers.insert(idx, String::new());
        if idx < self.alignments.len() {
            self.alignments.insert(idx, alignment);
        } else {
            self.alignments.push(alignment);
        }
        for row in &mut self.rows {
            if idx < row.len() {
                row.insert(idx, String::new());
            } else {
                row.push(String::new());
            }
        }
    }

    /// Removes a column by index if there is more than 1 column. Returns true if removed.
    pub fn remove_column(&mut self, col_idx: usize) -> bool {
        let cols = self.column_count();
        if cols <= 1 || col_idx >= cols {
            return false;
        }
        if col_idx < self.headers.len() {
            self.headers.remove(col_idx);
        }
        if col_idx < self.alignments.len() {
            self.alignments.remove(col_idx);
        }
        for row in &mut self.rows {
            if col_idx < row.len() {
                row.remove(col_idx);
            }
        }
        true
    }

    /// Inserts a new empty row at the given row index (0 is after header, 1 is after row 1, etc.).
    pub fn insert_row(&mut self, row_idx: usize) {
        let cols = self.column_count();
        let idx = row_idx.min(self.rows.len());
        self.rows.insert(idx, vec![String::new(); cols]);
    }

    /// Removes a row from data rows by zero-based row index (where 0 is first body row).
    pub fn remove_row(&mut self, row_idx: usize) -> bool {
        if row_idx >= self.rows.len() {
            return false;
        }
        self.rows.remove(row_idx);
        true
    }

    /// Sets the alignment for a column.
    pub fn set_alignment(&mut self, col_idx: usize, align: TableAlign) {
        let cols = self.column_count();
        if col_idx >= self.alignments.len() {
            self.alignments.resize(cols, TableAlign::Left);
        }
        if col_idx < self.alignments.len() {
            self.alignments[col_idx] = align;
        }
    }

    /// Returns the byte range `(start, end)` within `to_markdown()` for the given cell `(row, col)`.
    pub fn cell_range_in_markdown(&self, row: usize, col: usize) -> Option<(usize, usize)> {
        let cols = self.column_count();
        if col >= cols || row >= self.total_row_count() {
            return None;
        }

        let md = self.to_markdown();
        let lines: Vec<&str> = md.split('\n').collect();
        let target_line_idx = if row == 0 { 0 } else { row + 1 };
        let line = *lines.get(target_line_idx)?;

        let line_start: usize = lines[..target_line_idx].iter().map(|l| l.len() + 1).sum();
        let pipes = unescaped_pipe_byte_indices(line);
        let pipe_start = *pipes.get(col)?;
        let pipe_end = *pipes.get(col + 1)?;
        let seg = &line[pipe_start + 1..pipe_end];
        let trimmed = seg.trim_matches(' ');
        if trimmed.is_empty() {
            let caret_pos = (line_start + pipe_start + 2).min(line_start + pipe_end);
            Some((caret_pos, caret_pos))
        } else {
            let lead = seg.len() - seg.trim_start_matches(' ').len();
            let trail = seg.len() - seg.trim_end_matches(' ').len();
            Some((line_start + pipe_start + 1 + lead, line_start + pipe_end - trail))
        }
    }

    /// Maps a cell coordinate `(row, col, cell_offset)` to an absolute source offset in `to_markdown()`.
    pub fn source_offset_for_cell(&self, row: usize, col: usize, cell_offset: usize) -> usize {
        if let Some((start, end)) = self.cell_range_in_markdown(row, col) {
            let raw_cell = self.get_cell(row, col).unwrap_or("");
            let escaped_offset = raw_to_escaped_offset(raw_cell, cell_offset);
            (start + escaped_offset).min(end)
        } else {
            0
        }
    }

    /// Maps an absolute source offset in `to_markdown()` to `(row, col, cell_offset)`.
    pub fn cell_for_source_offset(&self, source_offset: usize) -> (usize, usize, usize) {
        let cols = self.column_count();
        if cols == 0 {
            return (0, 0, 0);
        }

        let md = self.to_markdown();
        let lines: Vec<&str> = md.split('\n').collect();
        if lines.is_empty() {
            return (0, 0, 0);
        }

        let mut running_offset = 0usize;
        let mut target_line_idx = 0usize;
        let mut line_rel_offset = 0usize;

        for (i, line) in lines.iter().enumerate() {
            let line_len = line.len();
            let next_offset = running_offset + line_len + 1;
            if source_offset < next_offset || i == lines.len() - 1 {
                target_line_idx = i;
                line_rel_offset = source_offset.saturating_sub(running_offset).min(line_len);
                break;
            }
            running_offset = next_offset;
        }

        let visual_row = target_line_idx.saturating_sub(1);

        let line = lines[target_line_idx];
        let pipe_indices = unescaped_pipe_byte_indices(line);
        if pipe_indices.len() < 2 {
            return (visual_row, 0, 0);
        }

        let mut target_col = 0usize;
        let mut pipe_start = pipe_indices[0];
        let mut pipe_end = pipe_indices[1];

        for c in 0..(pipe_indices.len() - 1) {
            let start = pipe_indices[c];
            let end = pipe_indices[c + 1];
            if line_rel_offset <= end || c + 1 == pipe_indices.len() - 1 {
                target_col = c.min(cols.saturating_sub(1));
                pipe_start = start;
                pipe_end = end;
                break;
            }
        }

        let raw_cell = self.get_cell(visual_row, target_col).unwrap_or("");
        let seg = &line[pipe_start + 1..pipe_end];
        let lead = seg.len() - seg.trim_start_matches(' ').len();
        let content_start_in_line = if seg.trim_matches(' ').is_empty() {
            pipe_start + 2
        } else {
            pipe_start + 1 + lead
        };
        let escaped_rel = line_rel_offset.saturating_sub(content_start_in_line);
        let offset_in_cell = escaped_to_raw_offset(raw_cell, escaped_rel);

        (visual_row, target_col, offset_in_cell)
    }

    /// Serializes this table into standard aligned Markdown pipe format.
    pub fn to_markdown(&self) -> String {
        let cols = self.column_count();
        if cols == 0 {
            return String::new();
        }

        // 1. Calculate display column widths using escaped cell character count (matching format! width)
        let mut col_widths = vec![3usize; cols];
        for (col, w) in col_widths.iter_mut().enumerate() {
            if let Some(h) = self.headers.get(col) {
                *w = (*w).max(escape_pipe(h).chars().count());
            }
            for row in &self.rows {
                if let Some(cell) = row.get(col) {
                    *w = (*w).max(escape_pipe(cell).chars().count());
                }
            }
        }

        let mut lines = Vec::new();

        // 2. Format header row
        let header_cells: Vec<String> = (0..cols)
            .map(|col| {
                let text = self.headers.get(col).map(|s| s.as_str()).unwrap_or("");
                let escaped = escape_pipe(text);
                let w = col_widths[col];
                format_aligned_cell(&escaped, w, self.alignments.get(col).copied().unwrap_or_default())
            })
            .collect();
        lines.push(format!("| {} |", header_cells.join(" | ")));

        // 3. Format delimiter row
        let delimiter_cells: Vec<String> = (0..cols)
            .map(|col| {
                let w = col_widths[col];
                let align = self.alignments.get(col).copied().unwrap_or_default();
                align.to_delimiter(w)
            })
            .collect();
        lines.push(format!("| {} |", delimiter_cells.join(" | ")));

        // 4. Format data rows
        for row in &self.rows {
            let row_cells: Vec<String> = (0..cols)
                .map(|col| {
                    let text = row.get(col).map(|s| s.as_str()).unwrap_or("");
                    let escaped = escape_pipe(text);
                    let w = col_widths[col];
                    format_aligned_cell(&escaped, w, self.alignments.get(col).copied().unwrap_or_default())
                })
                .collect();
            lines.push(format!("| {} |", row_cells.join(" | ")));
        }

        lines.join("\n")
    }
}

fn format_aligned_cell(escaped: &str, width: usize, align: TableAlign) -> String {
    match align {
        TableAlign::Left => format!("{:<width$}", escaped, width = width),
        TableAlign::Center => {
            let char_len = escaped.chars().count();
            let total_pad = width.saturating_sub(char_len);
            let left_pad = total_pad / 2;
            let right_pad = total_pad - left_pad;
            format!("{}{}{}", " ".repeat(left_pad), escaped, " ".repeat(right_pad))
        }
        TableAlign::Right => format!("{:>width$}", escaped, width = width),
    }
}

fn unescaped_pipe_byte_indices(line: &str) -> Vec<usize> {
    let mut pipes = Vec::new();
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            pipes.push(idx);
        }
    }
    pipes
}

fn raw_to_escaped_offset(raw: &str, raw_offset: usize) -> usize {
    let clamped = crate::engine::str_util::floor_char_boundary(raw, raw_offset);
    let mut escaped_len = 0usize;
    let mut escaped = false;
    for ch in raw[..clamped].chars() {
        if !escaped && ch == '|' {
            escaped_len += 1;
        }
        escaped_len += ch.len_utf8();
        escaped = !escaped && ch == '\\';
    }
    escaped_len
}

fn escaped_to_raw_offset(raw: &str, escaped_rel: usize) -> usize {
    let mut consumed_escaped = 0usize;
    let mut escaped = false;
    for (raw_idx, ch) in raw.char_indices() {
        let extra = usize::from(!escaped && ch == '|');
        let ch_escaped_len = extra + ch.len_utf8();
        if consumed_escaped + ch_escaped_len > escaped_rel {
            return raw_idx;
        }
        consumed_escaped += ch_escaped_len;
        escaped = !escaped && ch == '\\';
    }
    raw.len()
}

/// Splits a table line into individual cell strings, respecting escaped pipes `\|` and `\\|`.
pub fn split_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut cells = Vec::new();
    let mut current = String::new();
    let mut escaped = false;

    let start_byte = if trimmed.starts_with('|') { 1 } else { 0 };
    let mut end_byte = trimmed.len();
    if trimmed.len() > 1 && trimmed.ends_with('|') {
        let trailing_backslashes = trimmed[..trimmed.len() - 1]
            .bytes()
            .rev()
            .take_while(|&b| b == b'\\')
            .count();
        if trailing_backslashes % 2 == 0 {
            end_byte -= 1;
        }
    }

    for ch in trimmed[start_byte..end_byte].chars() {
        if escaped {
            current.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            cells.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }

    cells.push(current.trim().to_string());
    cells
}

/// Escapes literal `|` as `\|` unless already escaped (respecting backslash parity).
fn escape_pipe(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut escaped = false;
    for ch in text.chars() {
        if !escaped && ch == '|' {
            result.push('\\');
        }
        result.push(ch);
        escaped = !escaped && ch == '\\';
    }
    result
}

/// Checks if two adjacent lines form a valid GFM table header and delimiter row.
pub fn is_table_header_and_delimiter(header_line: &str, delim_line: &str) -> bool {
    if !header_line.contains('|') || !delim_line.contains('|') {
        return false;
    }

    let delim_cells = split_table_row(delim_line);
    if delim_cells.is_empty() {
        return false;
    }

    // Every delimiter cell must be valid `:?---+:?`
    delim_cells
        .iter()
        .all(|cell| TableAlign::from_delimiter_cell(cell).is_some())
}

/// Parses a slice of Markdown lines into a `TableData` and returns the number of lines consumed.
pub fn parse_table_block(lines: &[&str]) -> Option<(TableData, usize)> {
    if lines.len() < 2 {
        return None;
    }

    if !is_table_header_and_delimiter(lines[0], lines[1]) {
        return None;
    }

    let headers = split_table_row(lines[0]);
    let delim_cells = split_table_row(lines[1]);
    let alignments: Vec<TableAlign> = delim_cells
        .iter()
        .map(|c| TableAlign::from_delimiter_cell(c).unwrap_or_default())
        .collect();

    let col_count = headers.len().max(alignments.len());
    let mut rows = Vec::new();
    let mut lines_consumed = 2;

    for line in lines.iter().skip(2) {
        let trimmed = line.trim();
        // A table row must contain '|' and not be a blank line or another block trigger (e.g. heading/rule)
        if trimmed.is_empty()
            || !trimmed.contains('|')
            || trimmed.starts_with('#')
            || trimmed == "---"
            || trimmed == "***"
            || trimmed.starts_with("```")
        {
            break;
        }

        let mut row_cells = split_table_row(line);
        row_cells.resize(col_count, String::new());
        rows.push(row_cells);
        lines_consumed += 1;
    }

    Some((TableData::new(headers, alignments, rows), lines_consumed))
}
