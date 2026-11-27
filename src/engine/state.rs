//! Semantic block model, nesting hierarchy, and Markdown roundtrip serialization.

use std::sync::Arc;

use super::footnote::parse_footnote_definition_head;
use super::html::{HtmlDocument, is_html_block_opening_line, parse_html_document};
use super::inline::InlineTextTree;
use super::link::{
    LinkReferenceDefinitions, parse_link_reference_definitions,
    parse_single_link_reference_definition_line,
};

static NEXT_BLOCK_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A lightweight, collision-free identifier for editable blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u64);

impl BlockId {
    #[inline]
    pub fn new() -> Self {
        Self(NEXT_BLOCK_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl Default for BlockId {
    fn default() -> Self {
        Self::new()
    }
}

/// The high-level file format / document mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocumentKind {
    #[default]
    Markdown,
    PlainText,
    Json,
    Code(crate::engine::code_highlight::CodeLanguage),
}

impl DocumentKind {
    pub fn is_code(&self) -> bool {
        matches!(self, Self::Code(_))
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Markdown => "MARKDOWN",
            Self::PlainText => "TEXT",
            Self::Json => "JSON",
            Self::Code(lang) => lang.display_name(),
        }
    }
}

/// The semantic kind of an editable block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Plain paragraph with inline formatting (and optional standalone image).
    Paragraph,
    /// Heading level 1 to 6.
    Heading { level: u8 },
    /// Unordered bulleted list item.
    BulletedListItem,
    /// Ordered numbered list item.
    NumberedListItem { number: usize },
    /// Interactive task checkbox item.
    TaskListItem { checked: bool },
    /// Blockquote container item (`>`).
    Quote,
    /// Footnote definition container (`[^id]: body`).
    FootnoteDefinition { id: String },
    /// Fenced code block with code lines.
    CodeBlock { language: Option<String> },
    /// Horizontal rule divider.
    Separator,
    /// Structured GFM table.
    Table(super::table::TableData),
    /// HTML block (`<div>`, `<p>`, `<details>`, etc.) with semantic preview and raw source.
    HtmlBlock,
    /// HTML comment (`<!-- ... -->`).
    Comment,
    /// Link/image reference definition (`[label]: url "title"`).
    LinkReferenceDef {
        label: String,
        destination: String,
        title: Option<String>,
    },
}

impl BlockKind {
    pub fn is_heading(&self) -> bool {
        matches!(self, Self::Heading { .. })
    }

    pub fn is_list_item(&self) -> bool {
        matches!(
            self,
            Self::BulletedListItem | Self::NumberedListItem { .. } | Self::TaskListItem { .. }
        )
    }

    pub fn supports_children(&self) -> bool {
        self.is_list_item() || matches!(self, Self::Quote | Self::FootnoteDefinition { .. })
    }

    /// Determines the kind of a new sibling created when pressing Enter on this block.
    pub fn newline_sibling_kind(&self) -> Self {
        match self {
            Self::BulletedListItem => Self::BulletedListItem,
            Self::NumberedListItem { number } => Self::NumberedListItem { number: number + 1 },
            Self::TaskListItem { .. } => Self::TaskListItem { checked: false },
            Self::Quote => Self::Quote,
            Self::FootnoteDefinition { .. } => Self::Paragraph,
            _ => Self::Paragraph,
        }
    }

    /// Recognizes a horizontal rule (thematic break) of at least three matching marks (-, *, _).
    pub fn parse_separator_line(value: &str) -> bool {
        let trimmed_end = value.trim_end();
        let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
        if leading_spaces > 3 {
            return false;
        }
        let rest = &trimmed_end[leading_spaces..];
        let mut marker = None;
        let mut marker_count = 0usize;
        for ch in rest.chars() {
            if ch == ' ' {
                continue;
            }
            if !matches!(ch, '-' | '*' | '_') {
                return false;
            }
            if let Some(existing) = marker {
                if existing != ch {
                    return false;
                }
            } else {
                marker = Some(ch);
            }
            marker_count += 1;
        }
        marker_count >= 3
    }

    /// Recognizes a setext heading underline (=== for H1, --- for H2) of at least 3 characters.
    pub fn parse_setext_underline(line: &str) -> Option<u8> {
        let trimmed_end = line.trim_end();
        let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
        if leading_spaces > 3 {
            return None;
        }
        let rest = &trimmed_end[leading_spaces..];
        if rest.len() < 3 {
            return None;
        }
        if rest.bytes().all(|b| b == b'=') {
            Some(1)
        } else if rest.bytes().all(|b| b == b'-') {
            Some(2)
        } else {
            None
        }
    }
}

/// A standalone block entity in the Marklet document.
/// Equality intentionally ignores `id` and derived `html` so history snapshots deduplicate cleanly.
#[derive(Debug, Clone)]
pub struct BlockRecord {
    pub id: BlockId,
    pub kind: BlockKind,
    pub indent_depth: usize,
    pub quote_depth: usize,
    pub title: InlineTextTree,
    pub html: Option<HtmlDocument>,
}

impl PartialEq for BlockRecord {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.indent_depth == other.indent_depth
            && self.quote_depth == other.quote_depth
            && self.title == other.title
    }
}

impl Eq for BlockRecord {}

/// Wraps a sequence of owned `BlockRecord`s in `Arc` for copy-on-write sharing.
#[inline]
pub fn wrap_blocks(blocks: Vec<BlockRecord>) -> Vec<Arc<BlockRecord>> {
    blocks.into_iter().map(Arc::new).collect()
}

impl BlockRecord {
    pub fn new(kind: BlockKind, title: InlineTextTree) -> Self {
        let html = if kind == BlockKind::HtmlBlock {
            Some(parse_html_document(&title.visible_text()))
        } else {
            None
        };
        Self {
            id: BlockId::new(),
            kind,
            indent_depth: 0,
            quote_depth: 0,
            title,
            html,
        }
    }

    pub fn with_indent(mut self, indent_depth: usize) -> Self {
        self.indent_depth = indent_depth;
        self
    }

    pub fn with_quote_depth(mut self, quote_depth: usize) -> Self {
        self.quote_depth = quote_depth;
        self
    }

    pub fn refresh_html(&mut self) {
        if self.kind == BlockKind::HtmlBlock {
            self.html = Some(parse_html_document(&self.title.visible_text()));
        } else {
            self.html = None;
        }
    }

    #[inline]
    pub fn effective_quote_depth(&self) -> usize {
        self.quote_depth + usize::from(self.kind == BlockKind::Quote)
    }

    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::Paragraph,
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn paragraph_with_refs(text: &str, refs: &LinkReferenceDefinitions) -> Self {
        Self::new(
            BlockKind::Paragraph,
            InlineTextTree::parse_markdown_with_link_references(text, refs),
        )
    }

    pub fn plain_paragraph(text: impl Into<String>) -> Self {
        Self::new(BlockKind::Paragraph, InlineTextTree::plain(text.into()))
    }

    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::Heading {
                level: level.clamp(1, 6),
            },
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn bullet(text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::BulletedListItem,
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn numbered(number: usize, text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::NumberedListItem { number },
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn task(checked: bool, text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::TaskListItem { checked },
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn quote(text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::Quote,
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn footnote_def(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::FootnoteDefinition { id: id.into() },
            InlineTextTree::parse_markdown(&text.into()),
        )
    }

    pub fn html_block(raw: impl Into<String>) -> Self {
        let raw_str = raw.into();
        let html = Some(parse_html_document(&raw_str));
        Self {
            id: BlockId::new(),
            kind: BlockKind::HtmlBlock,
            indent_depth: 0,
            quote_depth: 0,
            title: InlineTextTree::plain(raw_str),
            html,
        }
    }

    pub fn comment_block(raw: impl Into<String>) -> Self {
        Self::new(BlockKind::Comment, InlineTextTree::plain(raw.into()))
    }

    pub fn link_ref_def(
        label: impl Into<String>,
        destination: impl Into<String>,
        title: Option<String>,
    ) -> Self {
        let label = label.into();
        let destination = destination.into();
        let mut raw = format!("[{label}]: {destination}");
        if let Some(ref t) = title {
            raw.push_str(&format!(" \"{}\"", t.replace('"', "\\\"")));
        }
        Self::new(
            BlockKind::LinkReferenceDef {
                label,
                destination,
                title,
            },
            InlineTextTree::plain(raw),
        )
    }

    pub fn code(language: Option<String>, content: impl Into<String>) -> Self {
        Self {
            id: BlockId::new(),
            kind: BlockKind::CodeBlock { language },
            indent_depth: 0,
            quote_depth: 0,
            title: InlineTextTree::plain(content.into()),
            html: None,
        }
    }

    pub fn separator() -> Self {
        Self::new(BlockKind::Separator, InlineTextTree::new())
    }

    pub fn table(data: super::table::TableData) -> Self {
        let md = data.to_markdown();
        Self {
            id: BlockId::new(),
            kind: BlockKind::Table(data),
            indent_depth: 0,
            quote_depth: 0,
            title: InlineTextTree::plain(md),
            html: None,
        }
    }

    /// Returns the combined outer quote & indentation prefix before the block's own marker.
    pub fn container_prefix(&self) -> String {
        let mut out = String::new();
        for _ in 0..self.quote_depth {
            out.push_str("> ");
        }
        for _ in 0..self.indent_depth {
            out.push_str("  ");
        }
        out
    }

    /// Returns the full line prefix preceding the block's editable text in Markdown source.
    pub fn markdown_line_prefix(&self) -> String {
        let mut prefix = self.container_prefix();
        match &self.kind {
            BlockKind::Paragraph
            | BlockKind::CodeBlock { .. }
            | BlockKind::Separator
            | BlockKind::Table(_)
            | BlockKind::HtmlBlock
            | BlockKind::Comment
            | BlockKind::LinkReferenceDef { .. } => {}
            BlockKind::Heading { level } => {
                prefix.push_str(&"#".repeat(*level as usize));
                prefix.push(' ');
            }
            BlockKind::BulletedListItem => prefix.push_str("- "),
            BlockKind::TaskListItem { checked } => {
                prefix.push_str(if *checked { "- [x] " } else { "- [ ] " });
            }
            BlockKind::NumberedListItem { number } => {
                prefix.push_str(&format!("{number}. "));
            }
            BlockKind::Quote => {
                if self.title.is_empty() {
                    prefix.push('>');
                } else {
                    prefix.push_str("> ");
                }
            }
            BlockKind::FootnoteDefinition { id } => {
                prefix.push_str(&format!("[^{id}]: "));
            }
        }
        prefix
    }

    /// Serializes this block to its standard Markdown line representation.
    pub fn to_markdown(&self) -> String {
        let outer = self.container_prefix();
        match &self.kind {
            BlockKind::Paragraph => format!("{outer}{}", self.title.to_markdown()),
            BlockKind::Heading { .. }
            | BlockKind::BulletedListItem
            | BlockKind::TaskListItem { .. }
            | BlockKind::NumberedListItem { .. }
            | BlockKind::FootnoteDefinition { .. } => {
                format!("{}{}", self.markdown_line_prefix(), self.title.to_markdown())
            }
            BlockKind::Quote => {
                if self.title.is_empty() {
                    self.markdown_line_prefix()
                } else {
                    format!("{}{}", self.markdown_line_prefix(), self.title.to_markdown())
                }
            }
            BlockKind::CodeBlock { language } => {
                let lang_str = language.as_deref().unwrap_or("");
                let content = self.title.visible_text();
                let longest_bt = longest_char_run(&content, '`');
                let fence = if longest_bt >= 3 || lang_str.contains('`') {
                    let longest_tilde = longest_char_run(&content, '~');
                    "~".repeat(longest_tilde.max(2) + 1)
                } else {
                    "```".to_string()
                };
                if outer.is_empty() {
                    format!("{fence}{lang_str}\n{content}\n{fence}")
                } else {
                    let mut out = format!("{outer}{fence}{lang_str}");
                    for line in content.split('\n') {
                        out.push('\n');
                        out.push_str(&outer);
                        out.push_str(line);
                    }
                    out.push('\n');
                    out.push_str(&outer);
                    out.push_str(&fence);
                    out
                }
            }
            BlockKind::Separator => format!("{outer}---"),
            BlockKind::Table(table) => {
                let raw = table.to_markdown();
                if outer.is_empty() {
                    raw
                } else {
                    raw.split('\n')
                        .map(|l| format!("{outer}{l}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            BlockKind::HtmlBlock | BlockKind::Comment | BlockKind::LinkReferenceDef { .. } => {
                let raw = self.title.visible_text();
                if outer.is_empty() {
                    raw
                } else {
                    raw.split('\n')
                        .map(|l| format!("{outer}{l}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
        }
    }
}

fn longest_char_run(text: &str, needle: char) -> usize {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for ch in text.chars() {
        if ch == needle {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    max_run
}

/// Maps a visible text offset in a BlockRecord to its corresponding source Markdown line offset.
pub fn visible_to_source_offset(block: &BlockRecord, visible_offset: usize) -> usize {
    let prefix_len = block.markdown_line_prefix().len();
    match &block.kind {
        BlockKind::Paragraph
        | BlockKind::Heading { .. }
        | BlockKind::BulletedListItem
        | BlockKind::TaskListItem { .. }
        | BlockKind::NumberedListItem { .. }
        | BlockKind::Quote
        | BlockKind::FootnoteDefinition { .. } => {
            prefix_len + block.title.visible_to_markdown_offset(visible_offset, false)
        }
        BlockKind::CodeBlock { language } => {
            let lang_str = language.as_deref().unwrap_or("");
            let code_prefix = block.container_prefix().len() + 3 + lang_str.len() + 1;
            code_prefix + visible_offset.min(block.title.visible_len())
        }
        BlockKind::Separator => block.container_prefix().len(),
        BlockKind::Table(_)
        | BlockKind::HtmlBlock
        | BlockKind::Comment
        | BlockKind::LinkReferenceDef { .. } => {
            block.container_prefix().len() + visible_offset
        }
    }
}

/// Maps a source Markdown line offset in a BlockRecord to its corresponding visible text offset.
pub fn source_to_visible_offset(block: &BlockRecord, source_offset: usize) -> usize {
    let prefix_len = block.markdown_line_prefix().len();
    match &block.kind {
        BlockKind::Paragraph
        | BlockKind::Heading { .. }
        | BlockKind::BulletedListItem
        | BlockKind::TaskListItem { .. }
        | BlockKind::NumberedListItem { .. }
        | BlockKind::Quote
        | BlockKind::FootnoteDefinition { .. } => {
            if source_offset < prefix_len {
                0
            } else {
                block
                    .title
                    .markdown_to_visible_offset(source_offset - prefix_len)
            }
        }
        BlockKind::CodeBlock { language } => {
            let lang_str = language.as_deref().unwrap_or("");
            let code_prefix = block.container_prefix().len() + 3 + lang_str.len() + 1;
            let max_code_len = block.title.visible_len();
            if source_offset < code_prefix {
                0
            } else {
                (source_offset - code_prefix).min(max_code_len)
            }
        }
        BlockKind::Separator => 0,
        BlockKind::Table(_)
        | BlockKind::HtmlBlock
        | BlockKind::Comment
        | BlockKind::LinkReferenceDef { .. } => {
            source_offset.saturating_sub(block.container_prefix().len())
        }
    }
}

/// Peels leading `>` quote markers (`> `, `>>`, `> > `) from a line, returning `(quote_depth, remainder)`.
fn peel_leading_quotes(mut line: &str) -> (usize, &str) {
    let mut depth = 0usize;
    loop {
        let trimmed = line.trim_start_matches(' ');
        let spaces = line.len() - trimmed.len();
        if spaces > 3 || !trimmed.starts_with('>') {
            break;
        }
        depth += 1;
        let after_gt = &trimmed[1..];
        line = after_gt.strip_prefix(' ').unwrap_or(after_gt);
    }
    (depth, line)
}

fn spaces_to_indent_depth(spaces: usize) -> usize {
    if spaces == 0 {
        0
    } else if spaces < 4 {
        1
    } else {
        spaces / 2
    }
}

fn strip_container_prefix(line: &str) -> (usize, usize, &str, bool) {
    let lead_spaces = line.bytes().take_while(|b| *b == b' ').count();
    let after_spaces = &line[lead_spaces..];
    if line.trim_start_matches(' ').starts_with('>') && lead_spaces <= 3 {
        let (q_depth, after_q) = peel_leading_quotes(line);
        let inner_spaces = after_q.bytes().take_while(|b| *b == b' ').count();
        (
            q_depth,
            spaces_to_indent_depth(inner_spaces),
            &after_q[inner_spaces..],
            true,
        )
    } else if lead_spaces >= 2 {
        let indent_depth = spaces_to_indent_depth(lead_spaces);
        if after_spaces.starts_with('>') {
            let (q_depth, after_q) = peel_leading_quotes(after_spaces);
            (q_depth, indent_depth, after_q, false)
        } else {
            (0, indent_depth, after_spaces, false)
        }
    } else {
        (0, 0, line, true)
    }
}

fn strip_exact_quote_prefix(line: &str, quote_depth: usize, indent_depth: usize) -> Option<&str> {
    let mut rest = line;
    for _ in 0..quote_depth {
        let trimmed = rest.trim_start_matches(' ');
        let spaces = rest.len() - trimmed.len();
        if spaces > 3 || !trimmed.starts_with('>') {
            return None;
        }
        rest = trimmed[1..].strip_prefix(' ').unwrap_or(&trimmed[1..]);
    }
    let expected_spaces = indent_depth * 2;
    let avail = rest.bytes().take_while(|b| *b == b' ').count();
    let take = avail.min(expected_spaces);
    Some(&rest[take..])
}

/// Parses a full Markdown string into an ordered sequence of `BlockRecord`s.
pub fn parse_markdown_to_blocks(content: &str) -> Vec<BlockRecord> {
    if content.trim().is_empty() {
        return vec![BlockRecord::paragraph("")];
    }

    let link_refs = parse_link_reference_definitions(content);
    let mut blocks = Vec::new();
    let lines: Vec<&str> = content
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut i = 0usize;

    while i < lines.len() {
        let raw_line = lines[i];

        // Blank line runs
        if raw_line.trim().is_empty() {
            let blank_start = i;
            while i < lines.len() && lines[i].trim().is_empty() {
                i += 1;
            }
            let blank_run_len = i - blank_start;
            let previous_is_list = blocks
                .last()
                .map(|b: &BlockRecord| b.kind.is_list_item())
                .unwrap_or(false);
            let next_is_list = lines.get(i).is_some_and(|l| {
                let (_, _, body, _) = strip_container_prefix(l);
                looks_like_list_marker(body)
            });

            let preserved_empty_blocks =
                if blocks.is_empty() || (previous_is_list && next_is_list) {
                    blank_run_len
                } else {
                    blank_run_len.saturating_sub(1)
                };

            for _ in 0..preserved_empty_blocks {
                blocks.push(BlockRecord::paragraph(""));
            }
            continue;
        }

        let (quote_depth, indent_depth, body, quote_outer) = strip_container_prefix(raw_line);
        let trimmed_body = body.trim_start();

        // 1. Fenced code block (root, indented under list/footnote, or inside quote): ``` or ~~~
        let allow_fence = quote_outer
            || blocks.last().is_some_and(|b| {
                b.kind.is_list_item()
                    || b.indent_depth > 0
                    || matches!(b.kind, BlockKind::FootnoteDefinition { .. })
            });
        if (trimmed_body.starts_with("```") || trimmed_body.starts_with("~~~"))
            && allow_fence
        {
            let fence_char = if trimmed_body.starts_with("~~~") { '~' } else { '`' };
            let fence_len = trimmed_body.chars().take_while(|&c| c == fence_char).count();
            let rest = &trimmed_body[fence_char.len_utf8() * fence_len..];
            if !(fence_char == '`' && rest.contains('`')) {
                let lang = rest.trim();
                let language = if lang.is_empty() {
                    None
                } else {
                    Some(lang.to_string())
                };
                let mut code_lines = Vec::new();
                i += 1;
                while i < lines.len() {
                    let inner = if quote_depth > 0 || indent_depth > 0 {
                        match strip_exact_quote_prefix(lines[i], quote_depth, indent_depth) {
                            Some(s) => s,
                            None => break,
                        }
                    } else {
                        lines[i]
                    };
                    let inner_trimmed = inner.trim_start();
                    let close_len = inner_trimmed
                        .chars()
                        .take_while(|&c| c == fence_char)
                        .count();
                    if close_len >= fence_len
                        && inner_trimmed[fence_char.len_utf8() * close_len..].trim().is_empty()
                    {
                        i += 1;
                        break;
                    }
                    code_lines.push(inner);
                    i += 1;
                }
                blocks.push(
                    BlockRecord::code(language, code_lines.join("\n"))
                        .with_quote_depth(quote_depth)
                        .with_indent(indent_depth),
                );
                continue;
            }
        }

        // 2. HTML comments and HTML blocks
        if let Some((tag, closed_same_line)) = is_html_block_opening_line(trimmed_body) {
            if tag == "<!--" {
                let mut collected = vec![body];
                i += 1;
                if !closed_same_line {
                    while i < lines.len() {
                        let next_inner = if quote_depth > 0 || indent_depth > 0 {
                            strip_exact_quote_prefix(lines[i], quote_depth, indent_depth)
                                .unwrap_or(lines[i])
                        } else {
                            lines[i]
                        };
                        collected.push(next_inner);
                        let done = next_inner.contains("-->");
                        i += 1;
                        if done {
                            break;
                        }
                    }
                }
                blocks.push(
                    BlockRecord::comment_block(collected.join("\n"))
                        .with_quote_depth(quote_depth)
                        .with_indent(indent_depth),
                );
                continue;
            } else {
                let mut collected = vec![body];
                i += 1;
                if !closed_same_line {
                    let close_tag = format!("</{tag}>");
                    let mut depth = 1usize;
                    let open_prefix = format!("<{tag}");
                    while i < lines.len() {
                        let next_line = lines[i];
                        if next_line.trim().is_empty() && depth == 0 {
                            break;
                        }
                        let lower = next_line.to_ascii_lowercase();
                        if lower.contains(&open_prefix) && !lower.contains(&close_tag) {
                            depth += 1;
                        }
                        collected.push(next_line);
                        if lower.contains(&close_tag) {
                            depth = depth.saturating_sub(1);
                            i += 1;
                            if depth == 0 {
                                break;
                            }
                            continue;
                        }
                        // Blank-line terminated block HTML (e.g. standalone wrapper or unclosed tag)
                        if next_line.trim().is_empty() && tag != "details" && tag != "div" {
                            break;
                        }
                        i += 1;
                    }
                }
                blocks.push(
                    BlockRecord::html_block(collected.join("\n"))
                        .with_quote_depth(quote_depth)
                        .with_indent(indent_depth),
                );
                continue;
            }
        }

        // 3. Link reference definitions: `[label]: destination "title"`
        if quote_depth == 0
            && indent_depth == 0
            && let Some((label, def)) = parse_single_link_reference_definition_line(raw_line)
        {
            blocks.push(BlockRecord::link_ref_def(label, def.destination, def.title));
            i += 1;
            continue;
        }

        // 4. Table block: `| Header | Header |` followed by delimiter row
        if quote_depth == 0
            && indent_depth == 0
            && i + 1 < lines.len()
            && crate::engine::table::is_table_header_and_delimiter(lines[i], lines[i + 1])
            && let Some((table_data, lines_consumed)) =
                crate::engine::table::parse_table_block(&lines[i..])
        {
            blocks.push(BlockRecord::table(table_data));
            i += lines_consumed;
            continue;
        }

        // 5. Footnote definition: `[^id]: body`
        if quote_depth == 0
            && indent_depth == 0
            && let Some((fn_id, remainder)) = parse_footnote_definition_head(raw_line)
        {
            blocks.push(BlockRecord::new(
                BlockKind::FootnoteDefinition { id: fn_id },
                InlineTextTree::parse_markdown_with_link_references(&remainder, &link_refs),
            ));
            i += 1;
            continue;
        }

        // 6. Setext heading
        if quote_depth == 0
            && indent_depth == 0
            && i + 1 < lines.len()
            && !raw_line.trim().is_empty()
            && !raw_line.starts_with('#')
            && !raw_line.starts_with('>')
            && !raw_line.starts_with('-')
            && !raw_line.starts_with('*')
            && let Some(level) = BlockKind::parse_setext_underline(lines[i + 1])
        {
            blocks.push(BlockRecord::new(
                BlockKind::Heading { level },
                InlineTextTree::parse_markdown_with_link_references(raw_line.trim_end(), &link_refs),
            ));
            i += 2;
            continue;
        }

        // 7. Horizontal rule
        if BlockKind::parse_separator_line(body) {
            blocks.push(
                BlockRecord::separator()
                    .with_quote_depth(quote_depth)
                    .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 8. Headings: #..######
        if let Some((level, rest)) = parse_atx_heading_prefix(body) {
            blocks.push(
                BlockRecord::new(
                    BlockKind::Heading { level },
                    InlineTextTree::parse_markdown_with_link_references(rest, &link_refs),
                )
                .with_quote_depth(quote_depth)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 9. Task list item: - [ ] or - [x] or - [X]
        if let Some(rest) = body.strip_prefix("- [ ] ") {
            blocks.push(
                BlockRecord::new(
                    BlockKind::TaskListItem { checked: false },
                    InlineTextTree::parse_markdown_with_link_references(rest, &link_refs),
                )
                .with_quote_depth(quote_depth)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }
        if let Some(rest) = body
            .strip_prefix("- [x] ")
            .or_else(|| body.strip_prefix("- [X] "))
        {
            blocks.push(
                BlockRecord::new(
                    BlockKind::TaskListItem { checked: true },
                    InlineTextTree::parse_markdown_with_link_references(rest, &link_refs),
                )
                .with_quote_depth(quote_depth)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 10. Bulleted list item: - or * or +
        if let Some(rest) = body
            .strip_prefix("- ")
            .or_else(|| body.strip_prefix("* "))
            .or_else(|| body.strip_prefix("+ "))
        {
            blocks.push(
                BlockRecord::new(
                    BlockKind::BulletedListItem,
                    InlineTextTree::parse_markdown_with_link_references(rest, &link_refs),
                )
                .with_quote_depth(quote_depth)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 11. Numbered list item: 1. or 1)
        if let Some((num, rest)) = parse_numbered_list_prefix(body) {
            blocks.push(
                BlockRecord::new(
                    BlockKind::NumberedListItem { number: num },
                    InlineTextTree::parse_markdown_with_link_references(rest, &link_refs),
                )
                .with_quote_depth(quote_depth)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 12. Blockquote line (`> text`, `> > text`, `  > text`, or bare `>`)
        if quote_depth > 0 {
            blocks.push(
                BlockRecord::new(
                    BlockKind::Quote,
                    InlineTextTree::parse_markdown_with_link_references(body, &link_refs),
                )
                .with_quote_depth(quote_depth - 1)
                .with_indent(indent_depth),
            );
            i += 1;
            continue;
        }

        // 13. Paragraph (including indented continuation paragraphs inside lists/footnotes)
        let under_container = blocks.last().is_some_and(|prev| {
            prev.effective_quote_depth() == quote_depth
                && (prev.kind.is_list_item()
                    || matches!(prev.kind, BlockKind::FootnoteDefinition { .. })
                    || prev.indent_depth > 0)
        });
        if indent_depth > 0 && !under_container {
            blocks.push(BlockRecord::paragraph_with_refs(raw_line, &link_refs));
        } else {
            blocks.push(
                BlockRecord::paragraph_with_refs(body, &link_refs).with_indent(indent_depth),
            );
        }
        i += 1;
    }

    if blocks.is_empty() {
        blocks.push(BlockRecord::paragraph(""));
    }

    resolve_block_slice_footnotes(&mut blocks);
    blocks
}

/// Resolves document-wide footnote ordinals (`¹`, `²`, ...) across all blocks in-place.
pub fn resolve_block_slice_footnotes(blocks: &mut [BlockRecord]) {
    let registry = super::footnote::build_footnote_registry(blocks);
    let mut occ_counter = 0usize;
    for block in blocks.iter_mut() {
        block.title.apply_footnote_ordinals(|id| {
            let occ = occ_counter;
            occ_counter += 1;
            registry.ordinal(id).map(|ord| (ord, occ))
        });
    }
}

fn parse_atx_heading_prefix(line: &str) -> Option<(u8, &str)> {
    let bytes = line.as_bytes();
    for lvl in (1usize..=6).rev() {
        if bytes.len() > lvl && bytes[..lvl].iter().all(|&b| b == b'#') && bytes[lvl] == b' ' {
            return Some((lvl as u8, &line[lvl + 1..]));
        }
    }
    None
}

fn parse_numbered_list_prefix(line: &str) -> Option<(usize, &str)> {
    if let Some(dot_idx) = line.find(". ")
        && dot_idx > 0
        && dot_idx <= 9
        && line[..dot_idx].bytes().all(|b| b.is_ascii_digit())
        && let Ok(num) = line[..dot_idx].parse::<usize>()
    {
        return Some((num, &line[dot_idx + 2..]));
    }
    if let Some(paren_idx) = line.find(") ")
        && paren_idx > 0
        && paren_idx <= 9
        && line[..paren_idx].bytes().all(|b| b.is_ascii_digit())
        && let Ok(num) = line[..paren_idx].parse::<usize>()
    {
        return Some((num, &line[paren_idx + 2..]));
    }
    None
}

fn looks_like_list_marker(body: &str) -> bool {
    body.starts_with("- ")
        || body.starts_with("* ")
        || body.starts_with("+ ")
        || body.starts_with("- [ ] ")
        || body.starts_with("- [x] ")
        || body.starts_with("- [X] ")
        || parse_numbered_list_prefix(body).is_some()
}

/// Serializes a sequence of BlockRecords to a single Markdown string with 1:1 roundtrip fidelity.
pub fn serialize_blocks_to_markdown<B: std::borrow::Borrow<BlockRecord>>(blocks: &[B]) -> String {
    let mut lines = Vec::new();
    let mut pending_empty_roots = 0usize;
    let mut wrote_non_empty_root = false;
    let mut previous_was_list_item = false;
    let mut previous_quote_depth = 0usize;

    for item in blocks {
        let block = item.borrow();
        let is_empty_para = block.kind == BlockKind::Paragraph
            && block.indent_depth == 0
            && block.quote_depth == 0
            && block.title.is_empty();
        if is_empty_para {
            pending_empty_roots += 1;
            continue;
        }

        let current_is_list_item = block.kind.is_list_item();
        let current_quote_depth = block.effective_quote_depth();
        if wrote_non_empty_root {
            let keep_tight = (previous_was_list_item && current_is_list_item)
                || (previous_quote_depth > 0 && current_quote_depth > 0);
            let separator_count = if keep_tight {
                pending_empty_roots
            } else {
                pending_empty_roots + 1
            };
            lines.extend(std::iter::repeat_n(String::new(), separator_count));
        } else if pending_empty_roots > 0 {
            lines.extend(std::iter::repeat_n(String::new(), pending_empty_roots));
        }

        lines.push(block.to_markdown());
        wrote_non_empty_root = true;
        pending_empty_roots = 0;
        previous_was_list_item = current_is_list_item;
        previous_quote_depth = current_quote_depth;
    }

    if wrote_non_empty_root {
        if pending_empty_roots > 0 {
            lines.extend(std::iter::repeat_n(String::new(), pending_empty_roots + 1));
        }
    } else if pending_empty_roots > 1 {
        lines.extend(std::iter::repeat_n(String::new(), pending_empty_roots));
    }

    lines.join("\n")
}

/// Checks whether an empty paragraph block functions as a CommonMark delimiter
/// between formatted structures and should be visually collapsed in Rendered mode.
///
/// Since `parse_markdown_to_blocks` already absorbs single CommonMark separator blank lines
/// (`\n\n`) without creating empty blocks, any remaining empty paragraph block represents
/// an intentional blank line added by the user and must remain visible 1:1 in Rendered mode.
pub fn is_rendered_block_suppressed<B: std::borrow::Borrow<BlockRecord>>(
    _blocks: &[B],
    _idx: usize,
) -> bool {
    false
}
