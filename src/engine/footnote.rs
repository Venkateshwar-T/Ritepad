//! Footnote syntax parsing, ordinal resolution, and document-wide registry.

use std::collections::HashMap;

use super::state::BlockId;

/// Inline footnote reference parsed from `[^id]` syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineFootnoteReference {
    /// Footnote identifier without the `[^` and `]` markers.
    pub id: String,
    /// One-based display number, if a matching definition exists.
    pub ordinal: Option<usize>,
    /// Zero-based occurrence index across the document.
    pub occurrence_index: usize,
}

impl InlineFootnoteReference {
    /// Reconstructs the literal Markdown reference `[^id]`.
    pub fn raw_markdown(&self) -> String {
        format!("[^{}]", self.id)
    }
}

/// Definition block and first-reference metadata for one footnote identifier.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FootnoteDefinitionBinding {
    /// One-based display number assigned in first-reference order.
    pub ordinal: Option<usize>,
    /// Block index of the footnote definition in `Document::blocks`.
    pub definition_block_idx: usize,
    /// Block ID of the footnote definition.
    pub definition_block_id: BlockId,
    /// Block index of the first inline reference pointing to this footnote.
    pub first_reference_block_idx: Option<usize>,
}

/// Resolution metadata for one inline reference occurrence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FootnoteResolvedOccurrence {
    pub id: String,
    pub ordinal: Option<usize>,
    pub occurrence_index: usize,
}

/// Document-wide registry binding `[^id]` references to `[^id]:` definitions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FootnoteRegistry {
    pub bindings: HashMap<String, FootnoteDefinitionBinding>,
    pub block_occurrences: HashMap<BlockId, Vec<FootnoteResolvedOccurrence>>,
}

impl FootnoteRegistry {
    pub fn binding(&self, id: &str) -> Option<&FootnoteDefinitionBinding> {
        self.bindings.get(id)
    }

    pub fn ordinal(&self, id: &str) -> Option<usize> {
        self.binding(id).and_then(|b| b.ordinal)
    }

    pub fn occurrences_for_block(&self, block_id: BlockId) -> Option<&[FootnoteResolvedOccurrence]> {
        self.block_occurrences.get(&block_id).map(Vec::as_slice)
    }
}

/// Rejects empty identifiers, whitespace, and `^`, `[`, `]` delimiters.
pub fn is_valid_footnote_id(id: &str) -> bool {
    !id.is_empty()
        && !id
            .chars()
            .any(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r' | '^' | '[' | ']'))
}

/// Parses a footnote definition header (`[^id]: body`) after up to 3 leading spaces.
pub fn parse_footnote_definition_head(line: &str) -> Option<(String, String)> {
    let trimmed_end = line.trim_end();
    let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
    if leading_spaces > 3 {
        return None;
    }

    let rest = &trimmed_end[leading_spaces..];
    let after_open = rest.strip_prefix("[^")?;
    let label_end = after_open.find("]:")?;
    let id = after_open[..label_end].to_string();
    if !is_valid_footnote_id(&id) {
        return None;
    }

    let after_colon = &after_open[label_end + 2..];
    let remainder = after_colon
        .strip_prefix(' ')
        .or_else(|| after_colon.strip_prefix('\t'))
        .unwrap_or(after_colon)
        .to_string();
    Some((id, remainder))
}

/// Parses a literal `[^id]` inline footnote reference without trimming.
pub fn parse_inline_footnote_reference(markdown: &str) -> Option<String> {
    let rest = markdown.strip_prefix("[^")?;
    let id = rest.strip_suffix(']')?;
    is_valid_footnote_id(id).then(|| id.to_string())
}

/// Converts a positive ordinal into Unicode superscript digits (`1` -> `¹`).
pub fn superscript_ordinal(ordinal: usize) -> String {
    const SUPERSCRIPT_DIGITS: [char; 10] = [
        '\u{2070}', '\u{00B9}', '\u{00B2}', '\u{00B3}', '\u{2074}', '\u{2075}', '\u{2076}',
        '\u{2077}', '\u{2078}', '\u{2079}',
    ];

    ordinal
        .to_string()
        .chars()
        .filter_map(|ch| ch.to_digit(10).map(|d| SUPERSCRIPT_DIGITS[d as usize]))
        .collect()
}

/// Resolves all footnote definitions and references across a document block slice.
pub fn build_footnote_registry<B: std::borrow::Borrow<super::state::BlockRecord>>(
    blocks: &[B],
) -> FootnoteRegistry {
    let mut registry = FootnoteRegistry::default();

    for (idx, item) in blocks.iter().enumerate() {
        let block = item.borrow();
        if let super::state::BlockKind::FootnoteDefinition { id } = &block.kind {
            registry
                .bindings
                .entry(id.clone())
                .or_insert_with(|| FootnoteDefinitionBinding {
                    ordinal: None,
                    definition_block_idx: idx,
                    definition_block_id: block.id,
                    first_reference_block_idx: None,
                });
        }
    }

    let mut next_ordinal = 1usize;
    let mut occurrence_index = 0usize;

    for (idx, item) in blocks.iter().enumerate() {
        let block = item.borrow();
        let mut block_occs = Vec::new();
        for frag in &block.title.fragments {
            if let Some(ref fn_ref) = frag.footnote {
                let ord = if let Some(binding) = registry.bindings.get_mut(&fn_ref.id) {
                    if binding.ordinal.is_none() {
                        binding.ordinal = Some(next_ordinal);
                        binding.first_reference_block_idx = Some(idx);
                        next_ordinal += 1;
                    }
                    binding.ordinal
                } else {
                    None
                };
                block_occs.push(FootnoteResolvedOccurrence {
                    id: fn_ref.id.clone(),
                    ordinal: ord,
                    occurrence_index,
                });
                occurrence_index += 1;
            }
        }
        if !block_occs.is_empty() {
            registry.block_occurrences.insert(block.id, block_occs);
        }
    }

    registry
}
