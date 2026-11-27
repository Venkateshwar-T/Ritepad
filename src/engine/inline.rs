//! Inline text formatting, links, entities, escapes, HTML styles, and footnotes for Marklet blocks.

use std::ops::Range;

use super::footnote::{InlineFootnoteReference, is_valid_footnote_id, superscript_ordinal};
use super::html::{HtmlInlineStyle, has_dangerous_attrs, parse_html_attrs, parse_inline_style};
use super::link::{LinkReferenceDefinitions, is_supported_autolink_target, parse_link_target};
use super::str_util::{decode_html_entity, normalize_reference_label, safe_split_at};

/// Baseline placement for inline text runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InlineScript {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

/// Active inline formatting for a span of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub underline: bool,
    pub script: InlineScript,
}

impl InlineStyle {
    pub fn plain() -> Self {
        Self::default()
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub fn superscript(mut self) -> Self {
        self.script = InlineScript::Superscript;
        self
    }

    pub fn subscript(mut self) -> Self {
        self.script = InlineScript::Subscript;
        self
    }

    pub fn has_script(self) -> bool {
        self.script != InlineScript::Normal
    }

    pub fn is_plain(&self) -> bool {
        !self.bold
            && !self.italic
            && !self.strikethrough
            && !self.code
            && !self.underline
            && self.script == InlineScript::Normal
    }
}

/// Metadata for parsed Markdown links and autolinks attached to an inline fragment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineLink {
    Inline {
        destination: String,
        title: Option<String>,
    },
    Reference {
        label: String,
        destination: String,
    },
    Autolink {
        target: String,
    },
}

impl InlineLink {
    pub fn open_target(&self) -> &str {
        match self {
            Self::Inline { destination, .. } | Self::Reference { destination, .. } => destination,
            Self::Autolink { target } => target,
        }
    }

    pub fn raw_target(&self) -> &str {
        match self {
            Self::Inline { destination, .. } => destination,
            Self::Reference { label, .. } => label,
            Self::Autolink { target } => target,
        }
    }

    fn format_affixes(&self) -> (String, String) {
        match self {
            Self::Inline { destination, title } => {
                let close = match title {
                    Some(t) => format!("]({} \"{}\")", destination, t.replace('"', "\\\"")),
                    None => format!("]({destination})"),
                };
                ("[".to_string(), close)
            }
            Self::Reference { label, .. } => ("[".to_string(), format!("][{label}]")),
            Self::Autolink { .. } => ("<".to_string(), ">".to_string()),
        }
    }
}

/// Collects ordered `(open, close)` Markdown affixes (outer-to-inner) for a fragment style without allocating.
fn collect_style_affixes(style: InlineStyle, text: &str) -> ([(&'static str, &'static str); 5], usize) {
    let mut pairs = [("", ""); 5];
    let mut count = 0;

    if style.strikethrough {
        pairs[count] = ("~~", "~~");
        count += 1;
    }
    if style.bold && style.italic {
        pairs[count] = ("***", "***");
        count += 1;
    } else if style.bold {
        pairs[count] = ("**", "**");
        count += 1;
    } else if style.italic {
        pairs[count] = ("*", "*");
        count += 1;
    }
    if style.underline {
        pairs[count] = ("<u>", "</u>");
        count += 1;
    }
    match style.script {
        InlineScript::Superscript => {
            pairs[count] = ("<sup>", "</sup>");
            count += 1;
        }
        InlineScript::Subscript => {
            pairs[count] = ("<sub>", "</sub>");
            count += 1;
        }
        InlineScript::Normal => {}
    }
    if style.code {
        pairs[count] = if text.contains('`') { ("``", "``") } else { ("`", "`") };
        count += 1;
    }

    (pairs, count)
}

fn fragment_markdown_text_and_affix_lens(frag: &InlineFragment) -> (String, usize, usize) {
    if let Some(ref fn_ref) = frag.footnote {
        let raw = fn_ref.raw_markdown();
        let len = raw.len();
        return (raw, len, 0);
    }

    let inner_body = if frag.escaped && !frag.style.code {
        let mut out = String::with_capacity(frag.text.len() * 2);
        for ch in frag.text.chars() {
            if ch.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(ch);
        }
        out
    } else {
        frag.text.clone()
    };

    let (pairs, count) = collect_style_affixes(frag.style, &inner_body);
    let mut open_str = String::new();
    let mut close_str = String::new();

    if let Some(ref link) = frag.link {
        let (l_open, l_close) = link.format_affixes();
        open_str.push_str(&l_open);
        close_str.push_str(&l_close);
    }

    for &(open, _) in &pairs[..count] {
        open_str.push_str(open);
    }
    let mut style_close = String::new();
    for &(_, close) in pairs[..count].iter().rev() {
        style_close.push_str(close);
    }

    let full = if matches!(frag.link, Some(InlineLink::Autolink { .. })) {
        format!("<{inner_body}>")
    } else {
        format!("{open_str}{inner_body}{style_close}{close_str}")
    };

    let open_len = if matches!(frag.link, Some(InlineLink::Autolink { .. })) {
        1
    } else {
        open_str.len()
    };
    let close_len = if matches!(frag.link, Some(InlineLink::Autolink { .. })) {
        1
    } else {
        style_close.len() + close_str.len()
    };

    (full, open_len, close_len)
}

/// Returns the primary opening and closing markdown delimiters for a formatted style.
pub fn get_format_delimiters(style: InlineStyle) -> Option<(&'static str, &'static str)> {
    if style.code {
        Some(("`", "`"))
    } else if style.bold && style.italic {
        Some(("***", "***"))
    } else if style.bold {
        Some(("**", "**"))
    } else if style.italic {
        Some(("*", "*"))
    } else if style.strikethrough {
        Some(("~~", "~~"))
    } else if style.underline {
        Some(("<u>", "</u>"))
    } else if style.script == InlineScript::Superscript {
        Some(("<sup>", "</sup>"))
    } else if style.script == InlineScript::Subscript {
        Some(("<sub>", "</sub>"))
    } else {
        None
    }
}

/// A span of visible text with its inline style and rich metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub range: Range<usize>,
    pub style: InlineStyle,
    pub html_style: Option<HtmlInlineStyle>,
    pub link: Option<InlineLink>,
    pub footnote: Option<InlineFootnoteReference>,
}

/// A formatted piece of text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineFragment {
    pub text: String,
    pub style: InlineStyle,
    pub html_style: Option<HtmlInlineStyle>,
    pub link: Option<InlineLink>,
    pub footnote: Option<InlineFootnoteReference>,
    pub escaped: bool,
}

impl InlineFragment {
    pub fn new(text: impl Into<String>, style: InlineStyle) -> Self {
        Self {
            text: text.into(),
            style,
            html_style: None,
            link: None,
            footnote: None,
            escaped: false,
        }
    }

    pub fn with_meta(
        text: impl Into<String>,
        style: InlineStyle,
        html_style: Option<HtmlInlineStyle>,
        link: Option<InlineLink>,
        footnote: Option<InlineFootnoteReference>,
        escaped: bool,
    ) -> Self {
        Self {
            text: text.into(),
            style,
            html_style,
            link,
            footnote,
            escaped,
        }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text, InlineStyle::plain())
    }

    fn can_merge_with(&self, other: &Self) -> bool {
        self.footnote.is_none()
            && other.footnote.is_none()
            && self.style == other.style
            && self.html_style == other.html_style
            && self.link == other.link
            && self.escaped == other.escaped
    }
}

/// A collection of fragments representing the styled content of a block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlineTextTree {
    pub fragments: Vec<InlineFragment>,
}

impl InlineTextTree {
    pub fn new() -> Self {
        Self {
            fragments: Vec::new(),
        }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_empty() {
            Self::new()
        } else {
            Self {
                fragments: vec![InlineFragment::plain(text)],
            }
        }
    }

    pub fn from_fragments(fragments: Vec<InlineFragment>) -> Self {
        let mut tree = Self { fragments };
        tree.normalize_fragments();
        tree
    }

    /// Concatenates all fragment text into a single visible string.
    pub fn visible_text(&self) -> String {
        let mut out = String::with_capacity(self.visible_len());
        for fragment in &self.fragments {
            out.push_str(&fragment.text);
        }
        out
    }

    /// Returns total words across all fragments without allocating an intermediate string.
    pub fn word_count(&self) -> usize {
        let mut count = 0;
        let mut in_word = false;
        for frag in &self.fragments {
            for c in frag.text.chars() {
                if c.is_whitespace() {
                    in_word = false;
                } else if !in_word {
                    in_word = true;
                    count += 1;
                }
            }
        }
        count
    }

    /// Returns total length in bytes of visible text.
    pub fn visible_len(&self) -> usize {
        self.fragments.iter().map(|f| f.text.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.fragments.iter().all(|f| f.text.is_empty())
    }

    /// Looks up a resolved inline or reference/autolink destination at `visible_offset`.
    pub fn link_at(&self, visible_offset: usize) -> Option<&InlineLink> {
        let mut acc = 0usize;
        for frag in &self.fragments {
            let end = acc + frag.text.len();
            if visible_offset >= acc && visible_offset <= end && frag.link.is_some() {
                return frag.link.as_ref();
            }
            acc = end;
        }
        None
    }

    /// Looks up a footnote reference at `visible_offset`.
    pub fn footnote_at(&self, visible_offset: usize) -> Option<&InlineFootnoteReference> {
        let mut acc = 0usize;
        for frag in &self.fragments {
            let end = acc + frag.text.len();
            if visible_offset >= acc && visible_offset <= end && frag.footnote.is_some() {
                return frag.footnote.as_ref();
            }
            acc = end;
        }
        None
    }

    /// Resolves footnote ordinals onto rendered fragments (displaying `¹`, `²`, or raw `[^id]` when unresolved).
    pub fn apply_footnote_ordinals(
        &mut self,
        mut resolve: impl FnMut(&str) -> Option<(usize, usize)>,
    ) {
        for frag in &mut self.fragments {
            let Some(fn_ref) = frag.footnote.as_mut() else {
                continue;
            };
            if let Some((ordinal, occ_idx)) = resolve(&fn_ref.id) {
                fn_ref.ordinal = Some(ordinal);
                fn_ref.occurrence_index = occ_idx;
                frag.text = superscript_ordinal(ordinal);
            } else {
                fn_ref.ordinal = None;
                fn_ref.occurrence_index = 0;
                frag.text = fn_ref.raw_markdown();
            }
        }
    }

    /// Removes `prefix_len` bytes from the start of the visible text.
    pub fn remove_visible_prefix(&mut self, mut prefix_len: usize) {
        let mut remaining_fragments = Vec::new();
        for fragment in self.fragments.drain(..) {
            if prefix_len == 0 {
                remaining_fragments.push(fragment);
            } else if fragment.text.len() <= prefix_len {
                prefix_len -= fragment.text.len();
            } else {
                let (_, rest) = safe_split_at(&fragment.text, prefix_len);
                remaining_fragments.push(InlineFragment::with_meta(
                    rest.to_string(),
                    fragment.style,
                    fragment.html_style,
                    fragment.link,
                    None,
                    fragment.escaped,
                ));
                prefix_len = 0;
            }
        }
        self.fragments = remaining_fragments;
    }

    /// Splits the inline tree into two trees at a visible byte offset.
    pub fn split_at(&self, offset: usize) -> (Self, Self) {
        let mut left_fragments = Vec::new();
        let mut right_fragments = Vec::new();
        let mut current_offset = 0;

        for fragment in &self.fragments {
            let fragment_len = fragment.text.len();
            let next_offset = current_offset + fragment_len;

            if offset <= current_offset {
                right_fragments.push(fragment.clone());
            } else if offset >= next_offset {
                left_fragments.push(fragment.clone());
            } else {
                let split_idx = offset - current_offset;
                let (l_text, r_text) = safe_split_at(&fragment.text, split_idx);
                if !l_text.is_empty() {
                    left_fragments.push(InlineFragment::with_meta(
                        l_text,
                        fragment.style,
                        fragment.html_style,
                        fragment.link.clone(),
                        None,
                        fragment.escaped,
                    ));
                }
                if !r_text.is_empty() {
                    right_fragments.push(InlineFragment::with_meta(
                        r_text,
                        fragment.style,
                        fragment.html_style,
                        fragment.link.clone(),
                        None,
                        fragment.escaped,
                    ));
                }
            }
            current_offset = next_offset;
        }

        (
            InlineTextTree::from_fragments(left_fragments),
            InlineTextTree::from_fragments(right_fragments),
        )
    }

    /// Appends another inline tree to this one, merging adjacent identical styles/metadata.
    pub fn append_tree(&mut self, mut other: Self) {
        for frag in other.fragments.drain(..) {
            if frag.text.is_empty() {
                continue;
            }
            if let Some(last) = self.fragments.last_mut()
                && last.can_merge_with(&frag)
            {
                last.text.push_str(&frag.text);
                continue;
            }
            self.fragments.push(frag);
        }
    }

    /// Computes styled spans with byte ranges relative to `visible_text()`.
    pub fn spans(&self) -> Vec<InlineSpan> {
        let mut spans = Vec::new();
        let mut offset = 0;
        for frag in &self.fragments {
            let len = frag.text.len();
            if len > 0 {
                spans.push(InlineSpan {
                    range: offset..offset + len,
                    style: frag.style,
                    html_style: frag.html_style,
                    link: frag.link.clone(),
                    footnote: frag.footnote.clone(),
                });
                offset += len;
            }
        }
        spans
    }

    /// Returns the active style at a character offset.
    pub fn style_at(&self, offset: usize) -> InlineStyle {
        let mut acc = 0;
        for frag in &self.fragments {
            acc += frag.text.len();
            if offset < acc {
                return frag.style;
            }
        }
        self.fragments.last().map(|f| f.style).unwrap_or_default()
    }

    fn metadata_at(&self, offset: usize) -> (InlineStyle, Option<HtmlInlineStyle>, Option<InlineLink>) {
        let mut acc = 0;
        for frag in &self.fragments {
            acc += frag.text.len();
            if offset < acc && frag.footnote.is_none() {
                return (frag.style, frag.html_style, frag.link.clone());
            }
        }
        (InlineStyle::plain(), None, None)
    }

    /// Merges adjacent fragments with identical styles/metadata and removes empty fragments.
    pub fn normalize_fragments(&mut self) {
        let mut normalized: Vec<InlineFragment> = Vec::new();
        for frag in self.fragments.drain(..) {
            if frag.text.is_empty() {
                continue;
            }
            if let Some(last) = normalized.last_mut().filter(|last| last.can_merge_with(&frag)) {
                last.text.push_str(&frag.text);
                continue;
            }
            normalized.push(frag);
        }
        self.fragments = normalized;
    }

    /// Replaces visible text in `range` and re-normalizes inline Markdown syntax with exact coordinate mapping.
    pub fn replace_visible_range(&self, range: Range<usize>, new_text: &str) -> InlineEditResult {
        self.replace_visible_range_with_cursor(range, new_text, None)
    }

    /// Replaces visible text in `range` with cursor awareness.
    pub fn replace_visible_range_with_cursor(
        &self,
        range: Range<usize>,
        new_text: &str,
        cursor: Option<usize>,
    ) -> InlineEditResult {
        self.replace_visible_range_with_cursor_and_refs(
            range,
            new_text,
            cursor,
            &LinkReferenceDefinitions::default(),
        )
    }

    pub fn replace_visible_range_with_cursor_and_refs(
        &self,
        range: Range<usize>,
        new_text: &str,
        cursor: Option<usize>,
        refs: &LinkReferenceDefinitions,
    ) -> InlineEditResult {
        let total_len = self.visible_len();
        let clamped_start = range.start.min(total_len);
        let clamped_end = range.end.min(total_len);
        let (before, tail) = self.split_at(clamped_start);
        let actual_start = before.visible_len();
        let (_, after) = tail.split_at(clamped_end.saturating_sub(actual_start));

        let mut temp = before;
        if !new_text.is_empty() {
            let (style, html_style, link) = if new_text.chars().all(|c| c == ' ') {
                (InlineStyle::plain(), None, None)
            } else if clamped_end > actual_start {
                self.metadata_at(actual_start)
            } else if actual_start > 0 {
                self.metadata_at(actual_start - 1)
            } else {
                (InlineStyle::plain(), None, None)
            };
            temp.fragments.push(InlineFragment::with_meta(
                new_text,
                style,
                html_style,
                link,
                None,
                false,
            ));
        }
        temp.append_tree(after);
        temp.normalize_fragments();
        temp.normalize_inline_syntax_with_cursor_and_refs(cursor, refs)
    }

    /// Parses inline Markdown markers into styled fragments and builds a byte offset map.
    pub fn normalize_inline_syntax(&self) -> InlineEditResult {
        self.normalize_inline_syntax_with_cursor(None)
    }

    /// Parses inline Markdown markers while preserving delimiters when cursor sits inside them.
    pub fn normalize_inline_syntax_with_cursor(&self, cursor: Option<usize>) -> InlineEditResult {
        self.normalize_inline_syntax_with_cursor_and_refs(
            cursor,
            &LinkReferenceDefinitions::default(),
        )
    }

    pub fn normalize_inline_syntax_with_cursor_and_refs(
        &self,
        cursor: Option<usize>,
        refs: &LinkReferenceDefinitions,
    ) -> InlineEditResult {
        let tokens = flatten_tokens(&self.fragments);
        let mut builder = NormalizeBuilder::new(self.visible_len());
        parse_span(
            &tokens,
            0,
            tokens.len(),
            InlineStyle::plain(),
            None,
            None,
            &mut builder,
            false,
            cursor,
            refs,
        );
        InlineEditResult {
            tree: InlineTextTree::from_fragments(builder.fragments),
            visible_to_normalized: builder.visible_to_normalized,
        }
    }

    /// Serializes formatted text back to standard Markdown syntax.
    pub fn to_markdown(&self) -> String {
        let mut out = String::with_capacity(self.visible_len());
        let mut idx = 0usize;
        while idx < self.fragments.len() {
            let frag = &self.fragments[idx];
            if frag.text.is_empty() {
                idx += 1;
                continue;
            }
            // Group contiguous fragments sharing the same InlineLink into one `[...](dest)`!
            if let Some(ref link) = frag.link {
                let mut group_inner = String::new();
                while idx < self.fragments.len() && self.fragments[idx].link.as_ref() == Some(link) {
                    let sub = InlineFragment {
                        link: None,
                        ..self.fragments[idx].clone()
                    };
                    let (sub_md, _, _) = fragment_markdown_text_and_affix_lens(&sub);
                    group_inner.push_str(&sub_md);
                    idx += 1;
                }
                match link {
                    InlineLink::Autolink { .. } => {
                        out.push('<');
                        out.push_str(&group_inner);
                        out.push('>');
                    }
                    _ => {
                        let (open, close) = link.format_affixes();
                        out.push_str(&open);
                        out.push_str(&group_inner);
                        out.push_str(&close);
                    }
                }
                continue;
            }

            let (chunk, _, _) = fragment_markdown_text_and_affix_lens(frag);
            out.push_str(&chunk);
            idx += 1;
        }
        out
    }

    /// Maps a visible text byte offset to its corresponding Markdown syntax byte offset.
    pub fn visible_to_markdown_offset(
        &self,
        visible_offset: usize,
        at_boundary_prefer_outside: bool,
    ) -> usize {
        let mut vis_acc = 0;
        let mut md_acc = 0;

        for (idx, frag) in self.fragments.iter().enumerate() {
            if frag.text.is_empty() {
                continue;
            }
            if frag.footnote.is_some() {
                let (full, _, _) = fragment_markdown_text_and_affix_lens(frag);
                let frag_len = frag.text.len();
                let frag_end = vis_acc + frag_len;
                if visible_offset <= frag_end {
                    return md_acc + if visible_offset == vis_acc { 0 } else { full.len() };
                }
                vis_acc = frag_end;
                md_acc += full.len();
                continue;
            }

            let (_, prefix_len, suffix_len) = fragment_markdown_text_and_affix_lens(frag);
            md_acc += prefix_len;

            let frag_len = frag.text.len();
            let frag_end = vis_acc + frag_len;

            if visible_offset < frag_end {
                let inside = visible_offset - vis_acc;
                return md_acc + inside;
            } else if visible_offset == frag_end {
                if at_boundary_prefer_outside && (suffix_len > 0 || idx == self.fragments.len() - 1) {
                    return md_acc + frag_len + suffix_len;
                } else {
                    return md_acc + frag_len;
                }
            }

            vis_acc += frag_len;
            md_acc += frag_len + suffix_len;
        }

        md_acc
    }

    /// Maps a Markdown syntax byte offset to its corresponding visible text byte offset.
    pub fn markdown_to_visible_offset(&self, md_offset: usize) -> usize {
        let mut vis_acc = 0;
        let mut md_acc = 0;

        for frag in &self.fragments {
            if frag.text.is_empty() {
                continue;
            }
            if frag.footnote.is_some() {
                let (full, _, _) = fragment_markdown_text_and_affix_lens(frag);
                let frag_end = md_acc + full.len();
                if md_offset < frag_end {
                    return vis_acc;
                }
                vis_acc += frag.text.len();
                md_acc = frag_end;
                continue;
            }

            let (_, prefix_len, suffix_len) = fragment_markdown_text_and_affix_lens(frag);
            let frag_len = frag.text.len();
            let prefix_end = md_acc + prefix_len;
            let content_end = prefix_end + frag_len;
            let frag_end = content_end + suffix_len;

            if md_offset < prefix_end {
                return vis_acc;
            } else if md_offset <= content_end {
                let inside = md_offset - prefix_end;
                return vis_acc + inside;
            } else if md_offset < frag_end {
                return vis_acc + frag_len;
            }

            vis_acc += frag_len;
            md_acc = frag_end;
        }

        vis_acc
    }

    /// Parses inline Markdown tokens into an `InlineTextTree`.
    pub fn parse_markdown(input: &str) -> Self {
        Self::parse_markdown_with_link_references(input, &LinkReferenceDefinitions::default())
    }

    /// Parses inline Markdown using document-wide link reference definitions.
    pub fn parse_markdown_with_link_references(
        input: &str,
        refs: &LinkReferenceDefinitions,
    ) -> Self {
        if input.is_empty() {
            return Self::new();
        }
        Self::plain(input)
            .normalize_inline_syntax_with_cursor_and_refs(None, refs)
            .tree
    }
}

/// Result of an inline edit containing the updated tree and an offset mapping table.
#[derive(Clone, Debug)]
pub struct InlineEditResult {
    pub tree: InlineTextTree,
    pub visible_to_normalized: Vec<usize>,
}

impl InlineEditResult {
    pub fn map_offset(&self, offset: usize) -> usize {
        if self.visible_to_normalized.is_empty() {
            return 0;
        }
        let clamped = offset.min(self.visible_to_normalized.len().saturating_sub(1));
        self.visible_to_normalized[clamped]
    }
}

#[derive(Clone)]
struct CharToken {
    ch: char,
    style: InlineStyle,
    html_style: Option<HtmlInlineStyle>,
    link: Option<InlineLink>,
    footnote: Option<InlineFootnoteReference>,
    escaped: bool,
    source_range: Range<usize>,
}

fn flatten_tokens(fragments: &[InlineFragment]) -> Vec<CharToken> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    for frag in fragments {
        if let Some(ref fn_ref) = frag.footnote {
            let len = frag.text.len();
            tokens.push(CharToken {
                ch: '\u{FFFC}',
                style: frag.style,
                html_style: frag.html_style,
                link: frag.link.clone(),
                footnote: Some(InlineFootnoteReference {
                    id: fn_ref.id.clone(),
                    ordinal: fn_ref.ordinal,
                    occurrence_index: fn_ref.occurrence_index,
                }),
                escaped: false,
                source_range: offset..offset + len,
            });
            offset += len;
            continue;
        }
        for ch in frag.text.chars() {
            let len = ch.len_utf8();
            tokens.push(CharToken {
                ch,
                style: frag.style,
                html_style: frag.html_style,
                link: frag.link.clone(),
                footnote: None,
                escaped: frag.escaped,
                source_range: offset..offset + len,
            });
            offset += len;
        }
    }
    tokens
}

struct NormalizeBuilder {
    fragments: Vec<InlineFragment>,
    visible_to_normalized: Vec<usize>,
    normalized_len: usize,
}

impl NormalizeBuilder {
    fn new(input_len: usize) -> Self {
        Self {
            fragments: Vec::new(),
            visible_to_normalized: vec![0; input_len + 1],
            normalized_len: 0,
        }
    }

    fn drop_token(&mut self, token: &CharToken) {
        for boundary in token.source_range.start..=token.source_range.end {
            if boundary < self.visible_to_normalized.len() {
                self.visible_to_normalized[boundary] = self.normalized_len;
            }
        }
    }

    fn emit_footnote(&mut self, token: &CharToken, fn_ref: InlineFootnoteReference, text: String) {
        let start = self.normalized_len;
        for boundary in token.source_range.start..=token.source_range.end {
            if boundary < self.visible_to_normalized.len() {
                self.visible_to_normalized[boundary] =
                    start + (boundary - token.source_range.start).min(text.len());
            }
        }
        self.normalized_len += text.len();
        self.fragments.push(InlineFragment::with_meta(
            text,
            token.style,
            token.html_style,
            token.link.clone(),
            Some(fn_ref),
            false,
        ));
    }

    fn emit_synthetic_text(
        &mut self,
        source_tokens: &[CharToken],
        text: &str,
        style: InlineStyle,
        html_style: Option<HtmlInlineStyle>,
        link: Option<InlineLink>,
        escaped: bool,
    ) {
        let start = self.normalized_len;
        if let (Some(first), Some(last)) = (source_tokens.first(), source_tokens.last()) {
            for b in first.source_range.start..last.source_range.end {
                if b < self.visible_to_normalized.len() {
                    self.visible_to_normalized[b] = start;
                }
            }
            if last.source_range.end < self.visible_to_normalized.len() {
                self.visible_to_normalized[last.source_range.end] = start + text.len();
            }
        }
        self.normalized_len += text.len();
        let frag = InlineFragment::with_meta(text, style, html_style, link, None, escaped);
        if let Some(last) = self.fragments.last_mut().filter(|l| l.can_merge_with(&frag)) {
            last.text.push_str(text);
        } else {
            self.fragments.push(frag);
        }
    }

    fn emit_token(
        &mut self,
        token: &CharToken,
        extra_style: InlineStyle,
        extra_html_style: Option<HtmlInlineStyle>,
        extra_link: Option<&InlineLink>,
        force_escaped: bool,
    ) {
        if let Some(ref fn_ref) = token.footnote {
            let text = fn_ref
                .ordinal
                .map(superscript_ordinal)
                .unwrap_or_else(|| fn_ref.raw_markdown());
            self.emit_footnote(token, fn_ref.clone(), text);
            return;
        }

        let mut style = token.style;
        if extra_style.bold {
            style.bold = true;
        }
        if extra_style.italic {
            style.italic = true;
        }
        if extra_style.code {
            style.code = true;
        }
        if extra_style.strikethrough {
            style.strikethrough = true;
        }
        if extra_style.underline {
            style.underline = true;
        }
        if extra_style.script != InlineScript::Normal {
            style.script = extra_style.script;
        }

        let html_style = extra_html_style.or(token.html_style);
        let link = extra_link.cloned().or_else(|| token.link.clone());
        let escaped = force_escaped || token.escaped;

        let text = token.ch.to_string();
        let start = self.normalized_len;
        for boundary in token.source_range.start..=token.source_range.end {
            if boundary < self.visible_to_normalized.len() {
                self.visible_to_normalized[boundary] = start + (boundary - token.source_range.start);
            }
        }
        self.normalized_len += text.len();

        let frag = InlineFragment::with_meta(text, style, html_style, link, None, escaped);
        if let Some(last) = self.fragments.last_mut().filter(|l| l.can_merge_with(&frag)) {
            last.text.push_str(&frag.text);
        } else {
            self.fragments.push(frag);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delimiter {
    Bold,
    Italic,
    Code(usize),
    Strikethrough,
}

impl Delimiter {
    fn close_str(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Code(_) => "`",
            Self::Strikethrough => "~~",
        }
    }

    fn token_len(self) -> usize {
        match self {
            Self::Bold | Self::Strikethrough => 2,
            Self::Italic => 1,
            Self::Code(len) => len,
        }
    }

    fn apply(self, mut style: InlineStyle) -> InlineStyle {
        match self {
            Self::Bold => style.bold = true,
            Self::Italic => style.italic = true,
            Self::Code(_) => style.code = true,
            Self::Strikethrough => style.strikethrough = true,
        }
        style
    }
}

fn is_plain_parseable(token: &CharToken) -> bool {
    !token.style.code && !token.escaped && token.footnote.is_none() && token.link.is_none()
}

fn matches_seq(tokens: &[CharToken], index: usize, end: usize, seq: &str) -> bool {
    let seq_len = seq.chars().count();
    if index + seq_len > end {
        return false;
    }
    for (i, sc) in seq.chars().enumerate() {
        if !is_plain_parseable(&tokens[index + i]) || tokens[index + i].ch != sc {
            return false;
        }
    }
    true
}

fn backtick_run_len(tokens: &[CharToken], start: usize, end: usize) -> usize {
    let mut run = 0;
    while start + run < end
        && tokens[start + run].ch == '`'
        && is_plain_parseable(&tokens[start + run])
    {
        run += 1;
    }
    run
}

fn match_open_delimiter(tokens: &[CharToken], index: usize, end: usize) -> Option<Delimiter> {
    if !is_plain_parseable(&tokens[index]) {
        return None;
    }
    if index + 2 <= end && matches_seq(tokens, index, end, "~~") {
        return Some(Delimiter::Strikethrough);
    }
    if index + 2 <= end && matches_seq(tokens, index, end, "**") {
        return Some(Delimiter::Bold);
    }
    if tokens[index].ch == '*' {
        return Some(Delimiter::Italic);
    }
    if tokens[index].ch == '`' {
        if index > 0 && tokens[index - 1].ch == '`' && is_plain_parseable(&tokens[index - 1]) {
            return None;
        }
        let run_len = backtick_run_len(tokens, index, end);
        if run_len > 0 {
            return Some(Delimiter::Code(run_len));
        }
    }
    None
}

fn find_closing_delimiter(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    delimiter: Delimiter,
) -> Option<(usize, usize)> {
    let skip = delimiter.token_len();
    match delimiter {
        Delimiter::Code(len) => {
            let mut cursor = index + skip;
            while cursor < end {
                if is_plain_parseable(&tokens[cursor]) && tokens[cursor].ch == '`' {
                    let run = backtick_run_len(tokens, cursor, end);
                    if run == len && cursor > index + skip {
                        return Some((cursor, len));
                    }
                    cursor += run;
                    continue;
                }
                cursor += 1;
            }
            None
        }
        _ => {
            let close = delimiter.close_str();
            let mut cursor = index + skip;
            while cursor < end {
                if !is_plain_parseable(&tokens[cursor]) {
                    cursor += 1;
                    continue;
                }
                if tokens[cursor].ch == '\\' && cursor + 1 < end {
                    cursor += 2;
                    continue;
                }
                if tokens[cursor].ch == '`' {
                    let run = backtick_run_len(tokens, cursor, end);
                    if let Some((code_close, close_len)) =
                        find_closing_delimiter(tokens, cursor, end, Delimiter::Code(run))
                    {
                        cursor = code_close + close_len;
                        continue;
                    }
                    cursor += run;
                    continue;
                }
                if cursor + skip <= end && matches_seq(tokens, cursor, end, close) && cursor > index + skip {
                    return Some((cursor, skip));
                }
                cursor += 1;
            }
            None
        }
    }
}

fn tokens_to_string(tokens: &[CharToken]) -> String {
    let mut s = String::with_capacity(tokens.len());
    for t in tokens {
        s.push(t.ch);
    }
    s
}

fn cursor_is_inside_range(cursor: Option<usize>, tokens: &[CharToken], start: usize, close_end_idx: usize) -> bool {
    cursor.is_some_and(|c| {
        let open_start = tokens[start].source_range.start;
        let close_end = tokens[close_end_idx].source_range.end;
        c > open_start && c < close_end
    })
}

fn try_parse_footnote_ref(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    cursor: Option<usize>,
    builder: &mut NormalizeBuilder,
) -> Option<usize> {
    if index + 3 >= end || tokens[index].ch != '[' || tokens[index + 1].ch != '^' {
        return None;
    }
    if index > 0 && tokens[index - 1].ch == '!' && is_plain_parseable(&tokens[index - 1]) {
        return None;
    }
    let mut close = index + 2;
    while close < end {
        if !is_plain_parseable(&tokens[close]) || tokens[close].ch == '\n' || tokens[close].ch == '[' {
            return None;
        }
        if tokens[close].ch == ']' {
            break;
        }
        close += 1;
    }
    if close >= end || tokens[close].ch != ']' {
        return None;
    }
    let id = tokens_to_string(&tokens[index + 2..close]);
    if !is_valid_footnote_id(&id) {
        return None;
    }
    if cursor_is_inside_range(cursor, tokens, index, close) {
        return None;
    }
    let fn_ref = InlineFootnoteReference {
        id: id.clone(),
        ordinal: None,
        occurrence_index: 0,
    };
    let raw = fn_ref.raw_markdown();
    for tok in &tokens[index..close] {
        builder.drop_token(tok);
    }
    builder.emit_footnote(&tokens[close], fn_ref, raw);
    Some(close + 1)
}

fn find_unescaped_close_bracket(tokens: &[CharToken], start: usize, end: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut pos = start;
    while pos < end {
        let tok = &tokens[pos];
        if !is_plain_parseable(tok) || tok.ch == '\n' {
            pos += 1;
            continue;
        }
        if tok.ch == '\\' && pos + 1 < end {
            pos += 2;
            continue;
        }
        if tok.ch == '[' {
            depth += 1;
        } else if tok.ch == ']' {
            depth -= 1;
            if depth == 0 {
                return Some(pos);
            }
        }
        pos += 1;
    }
    None
}

fn find_balanced_close_paren(tokens: &[CharToken], start: usize, end: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut pos = start;
    while pos < end {
        let tok = &tokens[pos];
        if !is_plain_parseable(tok) || tok.ch == '\n' {
            return None;
        }
        if tok.ch == '\\' && pos + 1 < end {
            pos += 2;
            continue;
        }
        if tok.ch == '(' {
            depth += 1;
        } else if tok.ch == ')' {
            depth -= 1;
            if depth == 0 {
                return Some(pos);
            }
        }
        pos += 1;
    }
    None
}

fn try_preserve_image_syntax(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    extra_style: InlineStyle,
    extra_html_style: Option<HtmlInlineStyle>,
    extra_link: Option<&InlineLink>,
    builder: &mut NormalizeBuilder,
) -> Option<usize> {
    if index + 1 >= end
        || tokens[index].ch != '!'
        || tokens[index + 1].ch != '['
        || !is_plain_parseable(&tokens[index])
        || !is_plain_parseable(&tokens[index + 1])
    {
        return None;
    }
    let alt_end = find_unescaped_close_bracket(tokens, index + 2, end)?;
    let close_idx = if alt_end + 1 < end
        && tokens[alt_end + 1].ch == '('
        && is_plain_parseable(&tokens[alt_end + 1])
    {
        let close_paren = find_balanced_close_paren(tokens, alt_end + 2, end)?;
        let target_raw = tokens_to_string(&tokens[alt_end + 2..close_paren]);
        parse_link_target(&target_raw)?;
        close_paren
    } else if alt_end + 1 < end
        && tokens[alt_end + 1].ch == '['
        && is_plain_parseable(&tokens[alt_end + 1])
    {
        find_unescaped_close_bracket(tokens, alt_end + 2, end)?
    } else {
        alt_end
    };

    for tok in &tokens[index..=close_idx] {
        builder.emit_token(tok, extra_style, extra_html_style, extra_link, false);
    }
    Some(close_idx + 1)
}

#[allow(clippy::too_many_arguments)]
fn try_parse_link(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    extra_style: InlineStyle,
    extra_html_style: Option<HtmlInlineStyle>,
    builder: &mut NormalizeBuilder,
    cursor: Option<usize>,
    refs: &LinkReferenceDefinitions,
) -> Option<usize> {
    if tokens[index].ch != '[' || !is_plain_parseable(&tokens[index]) {
        return None;
    }
    if index > 0 && tokens[index - 1].ch == '!' && is_plain_parseable(&tokens[index - 1]) {
        return None;
    }
    if index + 1 < end && tokens[index + 1].ch == '^' {
        return None;
    }

    // Find closing `]` respecting backslash escapes, code spans, and nested `![...]`
    let mut bracket_depth = 1usize;
    let mut close_bracket = index + 1;
    while close_bracket < end {
        let tok = &tokens[close_bracket];
        if !is_plain_parseable(tok) || tok.ch == '\n' {
            close_bracket += 1;
            continue;
        }
        if tok.ch == '\\' && close_bracket + 1 < end {
            close_bracket += 2;
            continue;
        }
        if tok.ch == '[' {
            bracket_depth += 1;
        } else if tok.ch == ']' {
            bracket_depth -= 1;
            if bracket_depth == 0 {
                break;
            }
        }
        close_bracket += 1;
    }
    if close_bracket >= end || bracket_depth != 0 {
        return None;
    }
    if close_bracket == index + 1 {
        return None;
    }

    // Check `[label](dest)` vs `[label][ref]` vs `[label][]` vs shortcut `[label]`
    if close_bracket + 1 < end
        && tokens[close_bracket + 1].ch == '('
        && is_plain_parseable(&tokens[close_bracket + 1])
    {
        let mut paren_depth = 1usize;
        let mut close_paren = close_bracket + 2;
        while close_paren < end {
            let tok = &tokens[close_paren];
            if !is_plain_parseable(tok) || tok.ch == '\n' {
                return None;
            }
            if tok.ch == '\\' && close_paren + 1 < end {
                close_paren += 2;
                continue;
            }
            if tok.ch == '(' {
                paren_depth += 1;
            } else if tok.ch == ')' {
                paren_depth -= 1;
                if paren_depth == 0 {
                    break;
                }
            }
            close_paren += 1;
        }
        if close_paren >= end || paren_depth != 0 {
            return None;
        }
        if cursor_is_inside_range(cursor, tokens, index, close_paren) {
            return None;
        }
        let target_raw = tokens_to_string(&tokens[close_bracket + 2..close_paren]);
        let (destination, title) = parse_link_target(&target_raw)?;
        let link = InlineLink::Inline { destination, title };

        builder.drop_token(&tokens[index]);
        parse_span(
            tokens,
            index + 1,
            close_bracket,
            extra_style,
            extra_html_style,
            Some(&link),
            builder,
            false,
            cursor,
            refs,
        );
        for tok in &tokens[close_bracket..=close_paren] {
            builder.drop_token(tok);
        }
        return Some(close_paren + 1);
    }

    // Reference links `[label][ref]` / `[collapsed][]`
    if close_bracket + 1 < end
        && tokens[close_bracket + 1].ch == '['
        && is_plain_parseable(&tokens[close_bracket + 1])
    {
        let mut close_ref = close_bracket + 2;
        while close_ref < end && tokens[close_ref].ch != ']' {
            if !is_plain_parseable(&tokens[close_ref]) || tokens[close_ref].ch == '\n' {
                return None;
            }
            close_ref += 1;
        }
        if close_ref >= end || tokens[close_ref].ch != ']' {
            return None;
        }
        if cursor_is_inside_range(cursor, tokens, index, close_ref) {
            return None;
        }
        let raw_ref = tokens_to_string(&tokens[close_bracket + 2..close_ref]);
        let label_raw = if raw_ref.is_empty() {
            tokens_to_string(&tokens[index + 1..close_bracket])
        } else {
            raw_ref
        };
        let norm_key = normalize_reference_label(&label_raw)?;
        let def = refs.get(&norm_key)?;
        let link = InlineLink::Reference {
            label: label_raw,
            destination: def.destination.clone(),
        };

        builder.drop_token(&tokens[index]);
        parse_span(
            tokens,
            index + 1,
            close_bracket,
            extra_style,
            extra_html_style,
            Some(&link),
            builder,
            false,
            cursor,
            refs,
        );
        for tok in &tokens[close_bracket..=close_ref] {
            builder.drop_token(tok);
        }
        return Some(close_ref + 1);
    }

    // Shortcut reference `[label]`
    if cursor_is_inside_range(cursor, tokens, index, close_bracket) {
        return None;
    }
    let label_raw = tokens_to_string(&tokens[index + 1..close_bracket]);
    let norm_key = normalize_reference_label(&label_raw)?;
    let def = refs.get(&norm_key)?;
    let link = InlineLink::Reference {
        label: label_raw,
        destination: def.destination.clone(),
    };

    builder.drop_token(&tokens[index]);
    parse_span(
        tokens,
        index + 1,
        close_bracket,
        extra_style,
        extra_html_style,
        Some(&link),
        builder,
        false,
        cursor,
        refs,
    );
    builder.drop_token(&tokens[close_bracket]);
    Some(close_bracket + 1)
}

fn try_parse_autolink(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    extra_style: InlineStyle,
    extra_html_style: Option<HtmlInlineStyle>,
    builder: &mut NormalizeBuilder,
    cursor: Option<usize>,
) -> Option<usize> {
    if tokens[index].ch != '<' || !is_plain_parseable(&tokens[index]) {
        return None;
    }
    let mut close = index + 1;
    while close < end {
        let ch = tokens[close].ch;
        if !is_plain_parseable(&tokens[close]) || ch.is_whitespace() || ch == '<' {
            return None;
        }
        if ch == '>' {
            break;
        }
        close += 1;
    }
    if close >= end || tokens[close].ch != '>' {
        return None;
    }
    let target = tokens_to_string(&tokens[index + 1..close]);
    if !is_supported_autolink_target(&target) {
        return None;
    }
    if cursor_is_inside_range(cursor, tokens, index, close) {
        return None;
    }
    let link = InlineLink::Autolink {
        target: target.clone(),
    };
    builder.drop_token(&tokens[index]);
    for tok in &tokens[index + 1..close] {
        builder.emit_token(tok, extra_style, extra_html_style, Some(&link), false);
    }
    builder.drop_token(&tokens[close]);
    Some(close + 1)
}

#[allow(clippy::too_many_arguments)]
fn try_parse_inline_html(
    tokens: &[CharToken],
    index: usize,
    end: usize,
    extra_style: InlineStyle,
    extra_html_style: Option<HtmlInlineStyle>,
    extra_link: Option<&InlineLink>,
    builder: &mut NormalizeBuilder,
    cursor: Option<usize>,
    refs: &LinkReferenceDefinitions,
) -> Option<usize> {
    if tokens[index].ch != '<' || !is_plain_parseable(&tokens[index]) {
        return None;
    }
    // Scan `<...>` opening tag
    let mut tag_close = index + 1;
    let mut quote: Option<char> = None;
    while tag_close < end {
        if !is_plain_parseable(&tokens[tag_close]) {
            return None;
        }
        let ch = tokens[tag_close].ch;
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '>' {
            break;
        }
        tag_close += 1;
    }
    if tag_close >= end || tokens[tag_close].ch != '>' || quote.is_some() {
        return None;
    }

    let tag_inner = tokens_to_string(&tokens[index + 1..tag_close]);
    let trimmed = tag_inner.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('!') || trimmed.starts_with('?') {
        return None;
    }

    let self_closing = trimmed.ends_with('/');
    let name_len = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    if name_len == 0 {
        return None;
    }
    let tag_name = trimmed[..name_len].to_ascii_lowercase();
    let attrs_str = trimmed[name_len..].trim_end_matches('/');

    // `<br>` / `<br/>` line break
    if tag_name == "br" {
        if cursor_is_inside_range(cursor, tokens, index, tag_close) {
            return None;
        }
        builder.emit_synthetic_text(
            &tokens[index..=tag_close],
            "\n",
            extra_style,
            extra_html_style,
            extra_link.cloned(),
            false,
        );
        return Some(tag_close + 1);
    }

    if self_closing {
        return None;
    }

    let supported = matches!(
        tag_name.as_str(),
        "b" | "strong"
            | "i"
            | "em"
            | "u"
            | "ins"
            | "s"
            | "del"
            | "code"
            | "kbd"
            | "sup"
            | "sub"
            | "span"
            | "a"
            | "mark"
    );
    if !supported {
        return None;
    }

    let attrs = parse_html_attrs(attrs_str);
    if has_dangerous_attrs(&attrs) {
        return None;
    }

    // Find matching `</tag>`
    let close_needle = format!("</{}>", tag_name);
    let mut scan = tag_close + 1;
    let mut close_start = None;
    while scan + close_needle.len() <= end {
        let slice = tokens_to_string(&tokens[scan..scan + close_needle.len()]);
        if slice.eq_ignore_ascii_case(&close_needle)
            && tokens[scan..scan + close_needle.len()]
                .iter()
                .all(is_plain_parseable)
        {
            close_start = Some(scan);
            break;
        }
        scan += 1;
    }
    let close_start = close_start?;
    let close_end = close_start + close_needle.len() - 1;
    if cursor_is_inside_range(cursor, tokens, index, close_end) {
        return None;
    }

    let mut next_style = extra_style;
    let mut next_html_style = extra_html_style;
    let mut next_link_storage = extra_link.cloned();
    let mut next_inside_code = false;

    match tag_name.as_str() {
        "b" | "strong" => next_style.bold = true,
        "i" | "em" => next_style.italic = true,
        "u" | "ins" => next_style.underline = true,
        "s" | "del" => next_style.strikethrough = true,
        "code" | "kbd" => {
            next_style.code = true;
            next_inside_code = true;
        }
        "sup" => next_style.script = InlineScript::Superscript,
        "sub" => next_style.script = InlineScript::Subscript,
        "span" | "mark" => {
            if let Some(style_attr) = attrs.iter().find(|a| a.name == "style").and_then(|a| a.value.as_deref()) {
                let parsed = parse_inline_style(style_attr);
                if !parsed.is_empty() {
                    next_html_style = Some(parsed);
                }
            }
        }
        "a" => {
            if let Some(href) = attrs.iter().find(|a| a.name == "href").and_then(|a| a.value.as_deref()) {
                let title = attrs.iter().find(|a| a.name == "title").and_then(|a| a.value.clone());
                next_link_storage = Some(InlineLink::Inline {
                    destination: href.to_string(),
                    title,
                });
            }
        }
        _ => {}
    }

    for tok in &tokens[index..=tag_close] {
        builder.drop_token(tok);
    }
    parse_span(
        tokens,
        tag_close + 1,
        close_start,
        next_style,
        next_html_style,
        next_link_storage.as_ref(),
        builder,
        next_inside_code,
        cursor,
        refs,
    );
    for tok in &tokens[close_start..=close_end] {
        builder.drop_token(tok);
    }
    Some(close_end + 1)
}

#[allow(clippy::too_many_arguments)]
fn parse_span(
    tokens: &[CharToken],
    mut index: usize,
    end: usize,
    extra_style: InlineStyle,
    extra_html_style: Option<HtmlInlineStyle>,
    extra_link: Option<&InlineLink>,
    builder: &mut NormalizeBuilder,
    inside_code: bool,
    cursor: Option<usize>,
    refs: &LinkReferenceDefinitions,
) {
    while index < end {
        if inside_code || !is_plain_parseable(&tokens[index]) {
            builder.emit_token(&tokens[index], extra_style, extra_html_style, extra_link, false);
            index += 1;
            continue;
        }

        // Backslash punctuation escape: `\*` -> escaped `*`
        if tokens[index].ch == '\\'
            && index + 1 < end
            && is_plain_parseable(&tokens[index + 1])
            && tokens[index + 1].ch.is_ascii_punctuation()
            && !cursor_is_inside_range(cursor, tokens, index, index + 1)
        {
            builder.drop_token(&tokens[index]);
            builder.emit_token(&tokens[index + 1], extra_style, extra_html_style, extra_link, true);
            index += 2;
            continue;
        }

        // HTML entities: `&amp;`, `&copy;`, `&#39;`, `&#x2764;`
        if tokens[index].ch == '&' {
            let max_scan = (index + 36).min(end);
            if let Some(semi_idx) = (index + 2..max_scan)
                .find(|&k| is_plain_parseable(&tokens[k]) && tokens[k].ch == ';')
                && !cursor_is_inside_range(cursor, tokens, index, semi_idx)
            {
                let candidate = tokens_to_string(&tokens[index..=semi_idx]);
                if let Some(decoded) = decode_html_entity(&candidate) {
                    let is_escaped_punct = decoded.len() == 1
                        && decoded.chars().next().is_some_and(|c| c.is_ascii_punctuation());
                    builder.emit_synthetic_text(
                        &tokens[index..=semi_idx],
                        &decoded,
                        extra_style,
                        extra_html_style,
                        extra_link.cloned(),
                        is_escaped_punct,
                    );
                    index = semi_idx + 1;
                    continue;
                }
            }
        }

        // Preserve image syntax `![alt](src)`, `![alt][ref]`, `![alt][]` before inline link/emphasis parsing
        if tokens[index].ch == '!'
            && let Some(next_idx) = try_preserve_image_syntax(
                tokens,
                index,
                end,
                extra_style,
                extra_html_style,
                extra_link,
                builder,
            )
        {
            index = next_idx;
            continue;
        }

        // Footnote reference `[^id]`
        if tokens[index].ch == '['
            && let Some(next_idx) = try_parse_footnote_ref(tokens, index, end, cursor, builder)
        {
            index = next_idx;
            continue;
        }

        // Inline / reference links `[label](url)` / `[label][ref]` / `[shortcut]`
        if tokens[index].ch == '['
            && extra_link.is_none()
            && let Some(next_idx) = try_parse_link(
                tokens,
                index,
                end,
                extra_style,
                extra_html_style,
                builder,
                cursor,
                refs,
            )
        {
            index = next_idx;
            continue;
        }

        // Autolinks `<https://...>` / `<mailto:...>`
        if tokens[index].ch == '<'
            && extra_link.is_none()
            && let Some(next_idx) =
                try_parse_autolink(tokens, index, end, extra_style, extra_html_style, builder, cursor)
        {
            index = next_idx;
            continue;
        }

        // Inline HTML spans `<b>`, `<em>`, `<u>`, `<span>`, `<a>`, `<br>`, `<sup>`, `<sub>`
        if tokens[index].ch == '<'
            && let Some(next_idx) = try_parse_inline_html(
                tokens,
                index,
                end,
                extra_style,
                extra_html_style,
                extra_link,
                builder,
                cursor,
                refs,
            )
        {
            index = next_idx;
            continue;
        }

        if let Some(delimiter) = match_open_delimiter(tokens, index, end) {
            let closing_info = find_closing_delimiter(tokens, index, end, delimiter);
            let cursor_is_inside = cursor.is_some_and(|c| {
                if let Some((close_idx, close_len)) = closing_info {
                    let open_start = tokens[index].source_range.start;
                    let close_end = tokens[close_idx + close_len - 1].source_range.end;
                    c > open_start && c < close_end
                } else {
                    false
                }
            });

            if !cursor_is_inside && let Some((close_idx, close_len)) = closing_info {
                for token in &tokens[index..index + delimiter.token_len()] {
                    builder.drop_token(token);
                }
                let inner_start = index + delimiter.token_len();
                let is_code = matches!(delimiter, Delimiter::Code(_));
                parse_span(
                    tokens,
                    inner_start,
                    close_idx,
                    delimiter.apply(extra_style),
                    extra_html_style,
                    extra_link,
                    builder,
                    is_code,
                    cursor,
                    refs,
                );
                for token in &tokens[close_idx..close_idx + close_len] {
                    builder.drop_token(token);
                }
                index = close_idx + close_len;
                continue;
            } else if delimiter.token_len() > 1 {
                for token in &tokens[index..index + delimiter.token_len()] {
                    builder.emit_token(token, extra_style, extra_html_style, extra_link, false);
                }
                index += delimiter.token_len();
                continue;
            }
        }

        builder.emit_token(&tokens[index], extra_style, extra_html_style, extra_link, false);
        index += 1;
    }
}
