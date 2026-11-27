//! Safe HTML classification, attribute/CSS parsing, and entity decoding for Markdown HTML blocks and inline HTML.

use std::ops::Range;

use cssparser::color::{parse_hash_color, parse_named_color};

use super::str_util::decode_html_entities_in_text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HtmlSafetyClass {
    Semantic,
    RawTextBlock,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HtmlNodeKind {
    InlineSemantic,
    BlockSemantic,
    RawTextBlock,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlAttr {
    pub name: String,
    pub value: Option<String>,
    pub raw_source: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HtmlCssColor {
    CurrentColor,
    Rgba(HtmlCssRgba),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HtmlCssRgba {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HtmlCssFontSize {
    Px(f32),
    Em(f32),
    Rem(f32),
    Percent(f32),
    Keyword(HtmlCssFontSizeKeyword),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HtmlCssFontSizeKeyword {
    XxSmall,
    XSmall,
    Small,
    Medium,
    Large,
    XLarge,
    XxLarge,
    Smaller,
    Larger,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HtmlInlineStyle {
    pub color: Option<HtmlCssColor>,
    pub background_color: Option<HtmlCssColor>,
    pub font_size: Option<HtmlCssFontSize>,
}

impl Eq for HtmlInlineStyle {}

impl HtmlInlineStyle {
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.background_color.is_none() && self.font_size.is_none()
    }
}

impl HtmlCssFontSize {
    pub fn resolve(self, parent_px: f32, root_px: f32) -> f32 {
        let resolved = match self {
            Self::Px(value) => value,
            Self::Em(value) => parent_px * value,
            Self::Rem(value) => root_px * value,
            Self::Percent(value) => parent_px * value / 100.0,
            Self::Keyword(keyword) => match keyword {
                HtmlCssFontSizeKeyword::XxSmall => root_px * 0.6,
                HtmlCssFontSizeKeyword::XSmall => root_px * 0.75,
                HtmlCssFontSizeKeyword::Small => root_px * 0.875,
                HtmlCssFontSizeKeyword::Medium => root_px,
                HtmlCssFontSizeKeyword::Large => root_px * 1.125,
                HtmlCssFontSizeKeyword::XLarge => root_px * 1.5,
                HtmlCssFontSizeKeyword::XxLarge => root_px * 2.0,
                HtmlCssFontSizeKeyword::Smaller => parent_px * 0.833,
                HtmlCssFontSizeKeyword::Larger => parent_px * 1.2,
            },
        };
        if resolved.is_finite() {
            resolved.clamp(6.0, 96.0)
        } else {
            parent_px
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HtmlImageBlock {
    pub src: String,
    pub alt: String,
    pub zoom: f32,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlNode {
    pub kind: HtmlNodeKind,
    pub tag_name: String,
    pub attrs: Vec<HtmlAttr>,
    pub children: Vec<HtmlNode>,
    pub raw_source: String,
    pub source_range: Range<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlDocument {
    pub raw_source: String,
    pub nodes: Vec<HtmlNode>,
    pub safety: HtmlSafetyClass,
}

impl HtmlDocument {
    pub fn raw(raw_source: impl Into<String>) -> Self {
        let raw_source = raw_source.into();
        let len = raw_source.len();
        Self {
            nodes: vec![raw_node(&raw_source, 0..len)],
            safety: HtmlSafetyClass::RawTextBlock,
            raw_source,
        }
    }

    pub fn is_semantic(&self) -> bool {
        self.safety == HtmlSafetyClass::Semantic
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TagKind {
    Open,
    Close,
    CommentLike,
}

#[derive(Clone, Debug)]
struct TagToken {
    kind: TagKind,
    name: String,
    attrs: Vec<HtmlAttr>,
    self_closing: bool,
    source_range: Range<usize>,
}

/// Parses and classifies a raw HTML fragment using a pure-Rust allowlisted recursive descent parser.
pub fn parse_html_document(raw_source: &str) -> HtmlDocument {
    if raw_source.trim().is_empty() {
        return HtmlDocument::raw(raw_source);
    }

    let (nodes, index, ok) = parse_nodes(raw_source, 0, None);
    if !ok || index < raw_source.len() || nodes.is_empty() {
        return HtmlDocument::raw(raw_source);
    }
    if nodes.iter().all(|node| matches!(node.kind, HtmlNodeKind::RawTextBlock)) {
        return HtmlDocument::raw(raw_source);
    }

    HtmlDocument {
        raw_source: raw_source.to_string(),
        nodes,
        safety: HtmlSafetyClass::Semantic,
    }
}

/// Computes visual CSS overrides for a semantic HTML node.
pub fn style_for_node(node: &HtmlNode) -> HtmlInlineStyle {
    if node.kind == HtmlNodeKind::RawTextBlock {
        return HtmlInlineStyle::default();
    }
    let Some(style) = attr_value(node, "style") else {
        return HtmlInlineStyle::default();
    };
    parse_inline_style(style)
}

pub fn attr_value<'a>(node: &'a HtmlNode, name: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|attr| attr.name == name)
        .and_then(|attr| attr.value.as_deref())
}

pub fn has_dangerous_attrs(attrs: &[HtmlAttr]) -> bool {
    attrs.iter().any(|attr| {
        attr.name.starts_with("on")
            || attr.value.as_deref().is_some_and(|value| {
                let normalized: String = value
                    .chars()
                    .filter(|ch| !ch.is_whitespace() && *ch != '\0')
                    .collect::<String>()
                    .to_ascii_lowercase();
                matches!(
                    attr.name.as_str(),
                    "href" | "src" | "action" | "formaction" | "xlink:href"
                ) && normalized.starts_with("javascript:")
            })
    })
}

pub fn parse_html_image_block(raw_source: &str) -> Option<HtmlImageBlock> {
    let trimmed = raw_source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let token = parse_tag_token(trimmed, 0)?;
    if token.kind != TagKind::Open || token.name != "img" || token.source_range != (0..trimmed.len()) {
        return None;
    }
    if has_dangerous_attrs(&token.attrs) {
        return None;
    }
    let src = attr_value_in_attrs(&token.attrs, "src")?.trim().to_string();
    if src.is_empty() {
        return None;
    }
    let alt = attr_value_in_attrs(&token.attrs, "alt").unwrap_or_default().to_string();
    let zoom = attr_value_in_attrs(&token.attrs, "style")
        .and_then(parse_html_zoom)
        .unwrap_or(1.0);
    let width = attr_value_in_attrs(&token.attrs, "width").and_then(parse_html_length_attr);
    let height = attr_value_in_attrs(&token.attrs, "height").and_then(parse_html_length_attr);
    Some(HtmlImageBlock {
        src,
        alt,
        zoom,
        width,
        height,
    })
}

fn parse_html_length_attr(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    if trimmed.ends_with('%') {
        return None;
    }
    let numeric = trimmed
        .strip_suffix("px")
        .or_else(|| trimmed.strip_suffix("PX"))
        .unwrap_or(trimmed);
    let val = parse_css_number(numeric)?;
    (val > 0.0).then_some(val.clamp(4.0, 2000.0))
}

fn attr_value_in_attrs<'a>(attrs: &'a [HtmlAttr], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|attr| attr.name == name)
        .and_then(|attr| attr.value.as_deref())
}

fn parse_html_zoom(style: &str) -> Option<f32> {
    for decl in style.split(';') {
        let Some((prop, val)) = decl.split_once(':') else {
            continue;
        };
        if !prop.trim().eq_ignore_ascii_case("zoom") {
            continue;
        }
        let val = val.trim();
        let parsed = if let Some(pct) = val.strip_suffix('%') {
            parse_css_number(pct)? / 100.0
        } else {
            parse_css_number(val)?
        };
        return Some(parsed.clamp(0.1, 3.0));
    }
    None
}

pub fn parse_inline_style(style: &str) -> HtmlInlineStyle {
    let mut parsed = HtmlInlineStyle::default();
    for declaration in style.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let prop = property.trim().to_ascii_lowercase();
        let val = value.trim();
        match prop.as_str() {
            "color" => {
                if let Some(c) = parse_css_color(val) {
                    parsed.color = Some(c);
                }
            }
            "background-color" => {
                if let Some(c) = parse_css_color(val) {
                    parsed.background_color = Some(c);
                }
            }
            "font-size" => {
                if let Some(sz) = parse_css_font_size(val) {
                    parsed.font_size = Some(sz);
                }
            }
            _ => {}
        }
    }
    parsed
}

fn parse_nodes(raw: &str, mut index: usize, closing_tag: Option<&str>) -> (Vec<HtmlNode>, usize, bool) {
    let mut nodes = Vec::new();
    while index < raw.len() {
        let Some(tag_start_rel) = raw[index..].find('<') else {
            push_text_node(raw, index..raw.len(), &mut nodes);
            return (nodes, raw.len(), closing_tag.is_none());
        };

        let tag_start = index + tag_start_rel;
        if tag_start > index {
            push_text_node(raw, index..tag_start, &mut nodes);
        }

        let Some(token) = parse_tag_token(raw, tag_start) else {
            let next = raw[tag_start..]
                .chars()
                .next()
                .map(|c| tag_start + c.len_utf8())
                .unwrap_or(raw.len());
            push_text_node(raw, tag_start..next, &mut nodes);
            index = next;
            continue;
        };

        match token.kind {
            TagKind::Close => {
                if closing_tag == Some(token.name.as_str()) {
                    return (nodes, token.source_range.end, true);
                }
                nodes.push(raw_node(raw, token.source_range.clone()));
                index = token.source_range.end;
            }
            TagKind::CommentLike => {
                nodes.push(raw_node(raw, token.source_range.clone()));
                index = token.source_range.end;
            }
            TagKind::Open => {
                if !is_safe_tag(&token.name) || has_dangerous_attrs(&token.attrs) {
                    let raw_end = raw_region_end(raw, &token).unwrap_or(token.source_range.end);
                    nodes.push(raw_node(raw, token.source_range.start..raw_end));
                    index = raw_end;
                    continue;
                }
                if token.self_closing || is_void_tag(&token.name) {
                    let end = token.source_range.end;
                    nodes.push(semantic_node(raw, token, Vec::new()));
                    index = end;
                    continue;
                }

                let (children, child_end, closed) =
                    parse_nodes(raw, token.source_range.end, Some(&token.name));
                if !closed {
                    nodes.push(raw_node(raw, token.source_range.start..raw.len()));
                    return (nodes, raw.len(), closing_tag.is_none());
                }

                let mut node = semantic_node(raw, token, children);
                node.source_range.end = child_end;
                node.raw_source = raw[node.source_range.clone()].to_string();
                nodes.push(node);
                index = child_end;
            }
        }
    }

    (nodes, index, closing_tag.is_none())
}

fn parse_tag_token(raw: &str, start: usize) -> Option<TagToken> {
    let rest = raw.get(start..)?;
    if !rest.starts_with('<') {
        return None;
    }
    if rest.starts_with("<!--") {
        let end = rest.find("-->").map(|off| start + off + 3)?;
        return Some(TagToken {
            kind: TagKind::CommentLike,
            name: "#comment".into(),
            attrs: Vec::new(),
            self_closing: true,
            source_range: start..end,
        });
    }
    if rest.starts_with("<!") || rest.starts_with("<?") {
        let end = rest.find('>').map(|off| start + off + 1)?;
        return Some(TagToken {
            kind: TagKind::CommentLike,
            name: "#raw".into(),
            attrs: Vec::new(),
            self_closing: true,
            source_range: start..end,
        });
    }

    let mut index = start + 1;
    let closing = raw.as_bytes().get(index) == Some(&b'/');
    if closing {
        index += 1;
    }

    let name_start = index;
    while index < raw.len() {
        let ch = raw[index..].chars().next()?;
        if ch.is_ascii_alphanumeric() || ch == '-' {
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    if index == name_start {
        return None;
    }

    let name = raw[name_start..index].to_ascii_lowercase();
    let attrs_start = index;
    let mut quote: Option<char> = None;
    while index < raw.len() {
        let ch = raw[index..].chars().next()?;
        if let Some(active_quote) = quote {
            if ch == active_quote {
                quote = None;
            }
            index += ch.len_utf8();
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            index += ch.len_utf8();
            continue;
        }
        if ch == '>' {
            let source_range = start..index + 1;
            let attrs_source = &raw[attrs_start..index];
            let self_closing = attrs_source.trim_end().ends_with('/');
            return Some(TagToken {
                kind: if closing { TagKind::Close } else { TagKind::Open },
                name,
                attrs: if closing { Vec::new() } else { parse_html_attrs(attrs_source) },
                self_closing,
                source_range,
            });
        }
        index += ch.len_utf8();
    }
    None
}

pub fn parse_html_attrs(source: &str) -> Vec<HtmlAttr> {
    let mut attrs = Vec::new();
    let mut index = 0usize;
    while index < source.len() {
        while let Some(ch) = source[index..].chars().next().filter(|c| c.is_whitespace() || *c == '/') {
            index += ch.len_utf8();
        }
        if index >= source.len() {
            break;
        }
        let start = index;
        while let Some(ch) = source[index..].chars().next() {
            if ch.is_whitespace() || ch == '=' || ch == '/' {
                break;
            }
            index += ch.len_utf8();
        }
        let name_end = index;
        if name_end == start {
            if let Some(ch) = source[index..].chars().next() {
                index += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        while let Some(ch) = source[index..].chars().next().filter(|c| c.is_whitespace()) {
            index += ch.len_utf8();
        }
        let mut value = None;
        if source[index..].starts_with('=') {
            index += 1;
            while let Some(ch) = source[index..].chars().next().filter(|c| c.is_whitespace()) {
                index += ch.len_utf8();
            }
            if let Some(quote) = source[index..].chars().next().filter(|c| *c == '"' || *c == '\'') {
                index += quote.len_utf8();
                let value_start = index;
                while let Some(ch) = source[index..].chars().next() {
                    if ch == quote {
                        break;
                    }
                    index += ch.len_utf8();
                }
                value = Some(decode_html_entities_in_text(&source[value_start..index]));
                if index < source.len() {
                    index += quote.len_utf8();
                }
            } else if source[index..].chars().next().is_some() {
                let value_start = index;
                while let Some(ch) = source[index..].chars().next() {
                    if ch.is_whitespace() || ch == '/' {
                        break;
                    }
                    index += ch.len_utf8();
                }
                value = Some(decode_html_entities_in_text(&source[value_start..index]));
            }
        }
        attrs.push(HtmlAttr {
            name: source[start..name_end].to_ascii_lowercase(),
            value,
            raw_source: source[start..index].to_string(),
        });
    }
    attrs
}

fn semantic_node(raw: &str, token: TagToken, children: Vec<HtmlNode>) -> HtmlNode {
    HtmlNode {
        kind: if is_inline_tag(&token.name) {
            HtmlNodeKind::InlineSemantic
        } else {
            HtmlNodeKind::BlockSemantic
        },
        tag_name: token.name,
        attrs: token.attrs,
        children,
        raw_source: raw[token.source_range.clone()].to_string(),
        source_range: token.source_range,
    }
}

fn push_text_node(raw: &str, range: Range<usize>, nodes: &mut Vec<HtmlNode>) {
    if range.is_empty() {
        return;
    }
    nodes.push(HtmlNode {
        kind: HtmlNodeKind::InlineSemantic,
        tag_name: "#text".into(),
        attrs: Vec::new(),
        children: Vec::new(),
        raw_source: decode_html_entities_in_text(&raw[range.clone()]),
        source_range: range,
    });
}

fn raw_node(raw: &str, range: Range<usize>) -> HtmlNode {
    HtmlNode {
        kind: HtmlNodeKind::RawTextBlock,
        tag_name: "#raw".into(),
        attrs: Vec::new(),
        children: Vec::new(),
        raw_source: raw[range.clone()].to_string(),
        source_range: range,
    }
}

fn raw_region_end(raw: &str, token: &TagToken) -> Option<usize> {
    if token.self_closing || is_void_tag(&token.name) {
        return Some(token.source_range.end);
    }
    let close = format!("</{}>", token.name);
    let lower = raw[token.source_range.end..].to_ascii_lowercase();
    lower
        .find(&close)
        .map(|off| token.source_range.end + off + close.len())
        .or(Some(raw.len()))
}

fn parse_css_color(value: &str) -> Option<HtmlCssColor> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("currentcolor") {
        return Some(HtmlCssColor::CurrentColor);
    }
    if value.eq_ignore_ascii_case("transparent") {
        return Some(HtmlCssColor::Rgba(HtmlCssRgba {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0.0,
        }));
    }
    if let Some(hex) = value.strip_prefix('#')
        && let Ok((red, green, blue, alpha)) = parse_hash_color(hex.as_bytes())
    {
        return Some(HtmlCssColor::Rgba(HtmlCssRgba { red, green, blue, alpha }));
    }
    if value.chars().all(|ch| ch.is_ascii_alphabetic() || ch == '-')
        && let Ok((red, green, blue)) = parse_named_color(value)
    {
        return Some(HtmlCssColor::Rgba(HtmlCssRgba {
            red,
            green,
            blue,
            alpha: 1.0,
        }));
    }
    parse_rgb_color(value)
}

fn parse_rgb_color(value: &str) -> Option<HtmlCssColor> {
    let open = value.find('(')?;
    let close = value.rfind(')')?;
    if close <= open || !value[close + 1..].trim().is_empty() {
        return None;
    }
    let fn_name = value[..open].trim();
    if !fn_name.eq_ignore_ascii_case("rgb") && !fn_name.eq_ignore_ascii_case("rgba") {
        return None;
    }
    let args = &value[open + 1..close];
    let parts: Vec<&str> = if args.contains(',') {
        args.split(',').map(str::trim).filter(|p| !p.is_empty()).collect()
    } else {
        args.split_whitespace().filter(|p| *p != "/").collect()
    };
    if parts.len() < 3 {
        return None;
    }
    let parse_chan = |s: &str| -> Option<u8> {
        if let Some(pct) = s.strip_suffix('%') {
            Some((parse_css_number(pct)?.clamp(0.0, 100.0) * 2.55).round() as u8)
        } else {
            Some(parse_css_number(s)?.clamp(0.0, 255.0).round() as u8)
        }
    };
    let red = parse_chan(parts[0])?;
    let green = parse_chan(parts[1])?;
    let blue = parse_chan(parts[2])?;
    let alpha = parts
        .get(3)
        .and_then(|s| {
            if let Some(pct) = s.strip_suffix('%') {
                Some((parse_css_number(pct)? / 100.0).clamp(0.0, 1.0))
            } else {
                Some(parse_css_number(s)?.clamp(0.0, 1.0))
            }
        })
        .unwrap_or(1.0);
    Some(HtmlCssColor::Rgba(HtmlCssRgba { red, green, blue, alpha }))
}

fn parse_css_font_size(value: &str) -> Option<HtmlCssFontSize> {
    let trimmed = value.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "xx-small" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::XxSmall)),
        "x-small" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::XSmall)),
        "small" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::Small)),
        "medium" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::Medium)),
        "large" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::Large)),
        "x-large" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::XLarge)),
        "xx-large" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::XxLarge)),
        "smaller" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::Smaller)),
        "larger" => return Some(HtmlCssFontSize::Keyword(HtmlCssFontSizeKeyword::Larger)),
        _ => {}
    }
    if let Some(v) = trimmed.strip_suffix("rem") {
        let n = parse_css_number(v)?;
        return (n >= 0.0).then_some(HtmlCssFontSize::Rem(n));
    }
    if let Some(v) = trimmed.strip_suffix("em") {
        let n = parse_css_number(v)?;
        return (n >= 0.0).then_some(HtmlCssFontSize::Em(n));
    }
    if let Some(v) = trimmed.strip_suffix("px") {
        let n = parse_css_number(v)?;
        return (n >= 0.0).then_some(HtmlCssFontSize::Px(n));
    }
    if let Some(v) = trimmed.strip_suffix('%') {
        let n = parse_css_number(v)?;
        return (n >= 0.0).then_some(HtmlCssFontSize::Percent(n));
    }
    None
}

fn parse_css_number(value: &str) -> Option<f32> {
    let v = value.trim().parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}

pub fn is_safe_tag(name: &str) -> bool {
    is_inline_tag(name) || is_block_tag(name)
}

pub fn is_inline_tag(name: &str) -> bool {
    matches!(
        name,
        "a" | "strong"
            | "em"
            | "b"
            | "i"
            | "u"
            | "s"
            | "mark"
            | "del"
            | "ins"
            | "code"
            | "kbd"
            | "sup"
            | "sub"
            | "small"
            | "abbr"
            | "dfn"
            | "time"
            | "q"
            | "span"
    )
}

pub fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "div"
            | "p"
            | "blockquote"
            | "hr"
            | "br"
            | "details"
            | "summary"
            | "figure"
            | "figcaption"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "th"
            | "td"
            | "img"
            | "pre"
    )
}

pub fn is_void_tag(name: &str) -> bool {
    matches!(name, "br" | "hr" | "img")
}

/// Checks if a trimmed line begins a recognized HTML block (e.g. `<div>`, `<details>`, `<!--`).
pub fn is_html_block_opening_line(trimmed: &str) -> Option<(String, bool)> {
    if trimmed.starts_with("<!--") {
        let closed = trimmed.contains("-->");
        return Some(("<!--".to_string(), closed));
    }
    let after_lt = trimmed.strip_prefix('<')?;
    if after_lt.starts_with('/') {
        return None;
    }
    let name_len = after_lt
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .count();
    if name_len == 0 {
        return None;
    }
    let name = after_lt[..name_len].to_ascii_lowercase();
    if !is_block_tag(&name) {
        return None;
    }
    let next = after_lt[name_len..].chars().next()?;
    if !matches!(next, '>' | ' ' | '\t' | '/') {
        return None;
    }
    let close_tag = format!("</{name}>");
    let closed_same_line = is_void_tag(&name)
        || trimmed.ends_with("/>")
        || trimmed.to_ascii_lowercase().contains(&close_tag);
    Some((name, closed_same_line))
}
