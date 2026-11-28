//! Rich GPUI element rendering for Marklet blocks powered by native text shaping.

use gpui::prelude::*;
use gpui::*;
use std::cell::RefCell;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use super::text_element::{build_text_runs, BlockTextElement, CachedBlockLayout};
use crate::engine::html::{attr_value, parse_html_image_block, style_for_node, HtmlCssColor, HtmlNode, HtmlNodeKind};
use crate::engine::image::{parse_standalone_image, resolve_image_source, ImageResolvedSource};
use crate::engine::link::LinkReferenceDefinitions;
use crate::engine::state::{BlockKind, BlockRecord};
use crate::theme::{mono_font, mono_font_family, ui_font, ui_font_family, ThemePalette};

fn bulleted_list_marker(depth: usize) -> &'static str {
    match depth % 3 {
        0 => "•",
        1 => "◦",
        _ => "▪",
    }
}

fn numbered_list_marker(depth: usize, ordinal: usize) -> String {
    match depth % 3 {
        0 => format!("{ordinal}."),
        1 => {
            let letter = ((ordinal.saturating_sub(1) % 26) as u8 + b'a') as char;
            format!("{letter}.")
        }
        _ => {
            let romans = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
            let sym = romans
                .get(ordinal.saturating_sub(1))
                .copied()
                .unwrap_or("x+");
            format!("{sym}.")
        }
    }
}

fn wrap_with_quote_guides(
    mut content: AnyElement,
    extra_quote_levels: usize,
    palette: &ThemePalette,
) -> AnyElement {
    for _ in 0..extra_quote_levels {
        content = div()
            .pl(px(12.0))
            .border_l(px(3.0))
            .border_color(palette.border_quote)
            .child(content)
            .into_any_element();
    }
    content
}

fn render_image_preview(
    resolved: ImageResolvedSource,
    alt: &str,
    title: Option<&str>,
    palette: &ThemePalette,
) -> AnyElement {
    let label = title.filter(|s| !s.is_empty()).unwrap_or(alt).to_string();
    let fallback_label = if label.is_empty() {
        "Image".to_string()
    } else {
        label.clone()
    };
    let border_col = palette.border;
    let muted_col = palette.text_muted;
    let surface_col = palette.bg_surface;
    let image_el: Img = match resolved {
        ImageResolvedSource::Local(path) => img(path),
        ImageResolvedSource::Remote(uri) => crate::net::remote_image(uri),
    };
    div()
        .my_1()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            image_el
                .max_w_full()
                .max_h(px(380.0))
                .object_fit(ObjectFit::Contain)
                .rounded(px(6.0))
                .border_1()
                .border_color(border_col)
                .with_fallback(move || {
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded(px(4.0))
                        .bg(surface_col)
                        .border_1()
                        .border_color(border_col)
                        .text_xs()
                        .text_color(muted_col)
                        .child(fallback_label.clone())
                        .into_any_element()
                }),
        )
        .when(!label.is_empty(), |el| {
            el.child(
                div()
                    .text_xs()
                    .text_color(palette.text_muted)
                    .child(label),
            )
        })
        .into_any_element()
}

fn render_html_img_node(
    node: &HtmlNode,
    palette: &ThemePalette,
    doc_dir: Option<&Path>,
    in_badge_row: bool,
) -> AnyElement {
    let parsed = parse_html_image_block(&node.raw_source);
    let src = parsed
        .as_ref()
        .map(|img| img.src.as_str())
        .or_else(|| attr_value(node, "src"))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(src) = src else {
        return div()
            .text_xs()
            .text_color(palette.text_muted)
            .child(node.raw_source.clone())
            .into_any_element();
    };
    let alt = parsed
        .as_ref()
        .map(|img| img.alt.clone())
        .unwrap_or_else(|| attr_value(node, "alt").unwrap_or_default().to_string());
    let fallback_text = if alt.is_empty() {
        src.to_string()
    } else {
        alt
    };
    let resolved = resolve_image_source(src, doc_dir);
    let mut image_el: Img = match resolved {
        ImageResolvedSource::Local(path) => img(path),
        ImageResolvedSource::Remote(uri) => crate::net::remote_image(uri),
    };
    image_el = image_el.object_fit(ObjectFit::Contain);
    if let Some(ref info) = parsed {
        if let Some(w) = info.width {
            image_el = image_el.w(px(w * info.zoom));
        } else if in_badge_row {
            image_el = image_el.max_w(px(260.0));
        } else {
            image_el = image_el.max_w_full();
        }
        if let Some(h) = info.height {
            image_el = image_el.h(px(h * info.zoom));
        } else if in_badge_row {
            image_el = image_el.h(px(22.0)).max_h(px(32.0));
        } else {
            image_el = image_el.max_h(px(380.0 * info.zoom));
        }
    } else if in_badge_row {
        image_el = image_el.max_w(px(260.0)).h(px(22.0)).max_h(px(32.0));
    } else {
        image_el = image_el.max_w_full().max_h(px(380.0));
    }

    let bg = palette.bg_code;
    let border = palette.border;
    let muted = palette.text_muted;
    image_el
        .with_fallback(move || {
            div()
                .px_2()
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(bg)
                .border_1()
                .border_color(border)
                .text_xs()
                .text_color(muted)
                .child(fallback_text.clone())
                .into_any_element()
        })
        .into_any_element()
}

fn is_html_img_or_linked_img(node: &HtmlNode) -> bool {
    if node.tag_name == "img" {
        return true;
    }
    node.tag_name == "a"
        && node
            .children
            .iter()
            .any(|c| c.tag_name == "img")
        && node
            .children
            .iter()
            .all(|c| c.tag_name == "img" || (c.tag_name == "#text" && c.raw_source.trim().is_empty()))
}

fn is_html_image_row_container(node: &HtmlNode) -> bool {
    let has_img = node.children.iter().any(is_html_img_or_linked_img);
    if !has_img {
        return false;
    }
    node.children.iter().all(|c| {
        is_html_img_or_linked_img(c)
            || c.tag_name == "br"
            || (c.tag_name == "#text" && c.raw_source.trim().is_empty())
    })
}

fn is_html_inline_flow_container(node: &HtmlNode) -> bool {
    node.children.iter().all(|c| {
        c.kind == HtmlNodeKind::InlineSemantic
            || c.tag_name == "br"
            || c.tag_name == "img"
    })
}

fn html_node_plain_text(node: &HtmlNode) -> String {
    if node.tag_name == "#text" {
        return node.raw_source.clone();
    }
    if node.tag_name == "br" {
        return "\n".to_string();
    }
    if node.children.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for ch in &node.children {
        out.push_str(&html_node_plain_text(ch));
    }
    out
}

fn css_color_to_hsla(color: HtmlCssColor, fallback: Hsla) -> Hsla {
    match color {
        HtmlCssColor::CurrentColor => fallback,
        HtmlCssColor::Rgba(c) => rgba(
            ((c.red as u32) << 24)
                | ((c.green as u32) << 16)
                | ((c.blue as u32) << 8)
                | ((c.alpha.clamp(0.0, 1.0) * 255.0).round() as u32),
        )
        .into(),
    }
}

fn render_html_node_element(
    node: &HtmlNode,
    palette: &ThemePalette,
    doc_dir: Option<&Path>,
    inherited_centered: bool,
) -> AnyElement {
    if node.kind == HtmlNodeKind::RawTextBlock {
        return div()
            .px_2()
            .py_1()
            .rounded_sm()
            .bg(palette.bg_code)
            .font_family(mono_font_family())
            .text_xs()
            .text_color(palette.text_muted)
            .child(node.raw_source.clone())
            .into_any_element();
    }

    if node.tag_name == "img" {
        return render_html_img_node(node, palette, doc_dir, false);
    }

    if node.tag_name == "hr" {
        return div()
            .w_full()
            .h(px(1.0))
            .my_2()
            .bg(palette.separator_color)
            .into_any_element();
    }

    if node.tag_name == "br" {
        return div().h(px(10.0)).into_any_element();
    }

    if node.tag_name == "#text" {
        let trimmed = node.raw_source.trim();
        if trimmed.is_empty() {
            return div().into_any_element();
        }
        return div()
            .text_size(px(16.0))
            .line_height(px(25.0))
            .text_color(palette.text_main)
            .child(trimmed.to_string())
            .into_any_element();
    }

    let style = style_for_node(node);
    let centered = inherited_centered
        || attr_value(node, "align").is_some_and(|a| a.eq_ignore_ascii_case("center"));
    let mut text_color: Hsla = palette.text_main.into();
    if let Some(c) = style.color {
        text_color = css_color_to_hsla(c, text_color);
    }

    let has_only_text_leaf = node.children.iter().all(|c| c.tag_name == "#text");
    if has_only_text_leaf {
        let text = html_node_plain_text(node);
        let text = text.trim().to_string();
        if text.is_empty() {
            return div().into_any_element();
        }
        let mut el = div().text_color(text_color).text_size(px(16.0)).line_height(px(25.0));
        if centered {
            el = el.w_full().text_center();
        }
        if let Some(bg) = style.background_color {
            el = el.bg(css_color_to_hsla(bg, text_color)).px_1().rounded_sm();
        }
        if let Some(fs) = style.font_size {
            el = el.text_size(px(fs.resolve(16.0, 16.0)));
        }
        return match node.tag_name.as_str() {
            "h1" => el.text_size(px(28.0)).line_height(px(36.0)).font_weight(FontWeight::BOLD).child(text).into_any_element(),
            "h2" => el.text_size(px(22.0)).line_height(px(30.0)).font_weight(FontWeight::BOLD).child(text).into_any_element(),
            "h3" => el.text_size(px(18.0)).line_height(px(26.0)).font_weight(FontWeight::SEMIBOLD).child(text).into_any_element(),
            "h4" | "h5" | "h6" => el.text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).child(text).into_any_element(),
            "summary" => el.font_weight(FontWeight::SEMIBOLD).child(format!("▾ {text}")).into_any_element(),
            "blockquote" => div()
                .pl(px(12.0))
                .py_1()
                .border_l(px(3.0))
                .border_color(palette.border_quote)
                .text_color(palette.text_quote)
                .child(text)
                .into_any_element(),
            "pre" => div()
                .p_2()
                .rounded_sm()
                .bg(palette.bg_code)
                .font_family(mono_font_family())
                .text_size(px(14.0))
                .text_color(palette.text_code)
                .child(text)
                .into_any_element(),
            "code" | "kbd" => div()
                .px_1p5()
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(palette.bg_code)
                .border_1()
                .border_color(palette.border)
                .font_family(mono_font_family())
                .text_size(px(13.0))
                .text_color(palette.text_code)
                .child(text)
                .into_any_element(),
            "li" => div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(div().text_color(palette.text_muted).child("•"))
                .child(div().flex_1().child(el.child(text)))
                .into_any_element(),
            "b" | "strong" => el.font_weight(FontWeight::BOLD).child(text).into_any_element(),
            "i" | "em" => el.italic().child(text).into_any_element(),
            "u" | "ins" => el.underline().child(text).into_any_element(),
            "s" | "del" => el.line_through().child(text).into_any_element(),
            "a" => {
                let label = if let Some(href) = attr_value(node, "href") {
                    format!("{text} ({href})")
                } else {
                    text
                };
                el.text_color(palette.text_link).underline().child(label).into_any_element()
            }
            _ => el.child(text).into_any_element(),
        };
    }

    if is_html_image_row_container(node) {
        let mut badge_count = 0usize;
        let image_children: Vec<AnyElement> = node
            .children
            .iter()
            .filter(|c| is_html_img_or_linked_img(c))
            .map(|c| {
                badge_count += 1;
                if c.tag_name == "img" {
                    render_html_img_node(c, palette, doc_dir, false)
                } else {
                    let imgs: Vec<AnyElement> = c
                        .children
                        .iter()
                        .filter(|gc| gc.tag_name == "img")
                        .map(|gc| render_html_img_node(gc, palette, doc_dir, true))
                        .collect();
                    div().flex().items_center().gap_1().children(imgs).into_any_element()
                }
            })
            .collect();
        if badge_count > 1 {
            let image_row: Vec<AnyElement> = node
                .children
                .iter()
                .filter(|c| is_html_img_or_linked_img(c))
                .map(|c| {
                    if c.tag_name == "img" {
                        render_html_img_node(c, palette, doc_dir, true)
                    } else {
                        let imgs: Vec<AnyElement> = c
                            .children
                            .iter()
                            .filter(|gc| gc.tag_name == "img")
                            .map(|gc| render_html_img_node(gc, palette, doc_dir, true))
                            .collect();
                        div().flex().items_center().gap_1().children(imgs).into_any_element()
                    }
                })
                .collect();
            let mut row = div().w_full().flex().flex_row().flex_wrap().items_center().gap_1p5();
            if centered {
                row = row.justify_center();
            }
            return row.children(image_row).into_any_element();
        }
        let mut single_box = div().w_full().flex().flex_row().items_center().gap_1();
        if centered {
            single_box = single_box.justify_center();
        }
        return single_box.children(image_children).into_any_element();
    }

    if matches!(node.tag_name.as_str(), "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "summary")
        && is_html_inline_flow_container(node)
    {
        let inline_children: Vec<AnyElement> = node
            .children
            .iter()
            .filter(|c| !(c.tag_name == "#text" && c.raw_source.trim().is_empty()))
            .map(|child| render_html_node_element(child, palette, doc_dir, centered))
            .collect();
        let mut row = div().w_full().flex().flex_row().flex_wrap().items_center().gap_1();
        if centered {
            row = row.justify_center();
        }
        return match node.tag_name.as_str() {
            "h1" => row.text_size(px(28.0)).font_weight(FontWeight::BOLD).children(inline_children).into_any_element(),
            "h2" => row.text_size(px(22.0)).font_weight(FontWeight::BOLD).children(inline_children).into_any_element(),
            "h3" => row.text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).children(inline_children).into_any_element(),
            "summary" => row.font_weight(FontWeight::SEMIBOLD).children(inline_children).into_any_element(),
            _ => row.children(inline_children).into_any_element(),
        };
    }

    let rendered_children: Vec<AnyElement> = node
        .children
        .iter()
        .filter(|c| !(c.tag_name == "#text" && c.raw_source.trim().is_empty()))
        .map(|child| render_html_node_element(child, palette, doc_dir, centered))
        .collect();

    let mut container = div().w_full().flex().flex_col().gap_1();
    if centered {
        container = container.items_center().text_center();
    }
    if let Some(bg) = style.background_color {
        container = container.bg(css_color_to_hsla(bg, text_color));
    }
    match node.tag_name.as_str() {
        "details" => container
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_surface.opacity(0.6))
            .border_1()
            .border_color(palette.border)
            .children(rendered_children)
            .into_any_element(),
        "blockquote" => container
            .pl(px(12.0))
            .border_l(px(3.0))
            .border_color(palette.border_quote)
            .children(rendered_children)
            .into_any_element(),
        "figure" => container
            .p_2()
            .items_center()
            .children(rendered_children)
            .into_any_element(),
        _ => container.children(rendered_children).into_any_element(),
    }
}

/// Renders a full block using `BlockTextElement` with native GPUI text shaping and overlay caret.
#[allow(clippy::too_many_arguments)]
pub fn render_block(
    block: &BlockRecord,
    block_idx: usize,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    task_checkbox: Option<AnyElement>,
) -> AnyElement {
    render_block_with_context(
        block,
        block_idx,
        palette,
        is_active,
        cursor_offset,
        cursor_visible,
        selection_range,
        layout_receiver,
        task_checkbox,
        None,
        &LinkReferenceDefinitions::default(),
    )
}

/// Context-aware block renderer supporting relative/remote images, reference resolution, nested quotes, lists, footnotes, and HTML blocks.
#[allow(clippy::too_many_arguments)]
pub fn render_block_with_context(
    block: &BlockRecord,
    block_idx: usize,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    task_checkbox: Option<AnyElement>,
    doc_dir: Option<&Path>,
    link_refs: &LinkReferenceDefinitions,
) -> AnyElement {
    let visible_text = block.title.visible_text();
    let spans = block.title.spans();
    let cursor = if is_active { cursor_offset } else { None };

    let mut cursor_color: Hsla = palette.caret.into();
    if !cursor_visible {
        cursor_color.a = 0.0;
    }

    let mut base_font = ui_font(FontWeight::NORMAL);
    let code_font = mono_font();

    let (size_px, weight, line_h) = match &block.kind {
        BlockKind::Heading { level } => match level {
            1 => (px(32.0), FontWeight::BOLD, px(40.0)),
            2 => (px(24.0), FontWeight::BOLD, px(32.0)),
            3 => (px(20.0), FontWeight::SEMIBOLD, px(28.0)),
            4 => (px(18.0), FontWeight::SEMIBOLD, px(26.0)),
            5 => (px(16.0), FontWeight::SEMIBOLD, px(24.0)),
            _ => (px(14.0), FontWeight::SEMIBOLD, px(22.0)),
        },
        BlockKind::CodeBlock { .. } => (px(15.0), FontWeight::NORMAL, px(24.0)),
        _ => (px(17.0), FontWeight::NORMAL, px(27.2)),
    };

    base_font.weight = weight;

    let inline_code_spans = spans
        .iter()
        .filter(|s| s.style.code)
        .map(|s| s.range.clone())
        .collect::<Vec<_>>();

    let text_main_color = if block.kind == BlockKind::Quote {
        palette.text_quote.into()
    } else {
        palette.text_main.into()
    };

    let runs = if let BlockKind::CodeBlock { ref language } = block.kind {
        let lang = language
            .as_deref()
            .map(crate::engine::code_highlight::CodeLanguage::from_info)
            .unwrap_or(crate::engine::code_highlight::CodeLanguage::Other);
        crate::engine::code_highlight::highlight_code_block_runs(&visible_text, lang, palette, &code_font)
    } else {
        build_text_runs(
            &visible_text,
            &spans,
            base_font,
            code_font,
            crate::ui::text_element::TextRunStyles {
                text_color: text_main_color,
                code_color: palette.text_code.into(),
                link_color: palette.text_link.into(),
                underline_thickness: px(1.0),
            },
        )
    };

    let text_element = BlockTextElement::new(
        visible_text.clone().into(),
        runs,
        size_px,
        line_h,
        TextAlign::Left,
        cursor,
        selection_range,
        cursor_color,
        palette.selection.into(),
        px(1.5),
        inline_code_spans,
        palette.bg_code.into(),
        layout_receiver,
    );

    let mut rendered: AnyElement = match &block.kind {
        BlockKind::Heading { level: 1 } => div()
            .id(ElementId::NamedInteger("heading".into(), block_idx as u64))
            .pt(px(4.0))
            .pb(px(6.0))
            .mb(px(8.0))
            .border_b(px(1.0))
            .border_color(palette.border_h1)
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::Heading { level: 2 } => div()
            .id(ElementId::NamedInteger("heading".into(), block_idx as u64))
            .pt(px(4.0))
            .pb(px(6.0))
            .mb(px(8.0))
            .border_b(px(1.0))
            .border_color(palette.border_h2)
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::Heading { .. } => div()
            .id(ElementId::NamedInteger("heading".into(), block_idx as u64))
            .pt(px(4.0))
            .pb(px(4.0))
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::Quote => div()
            .id(ElementId::NamedInteger("quote".into(), block_idx as u64))
            .pl(px(12.0))
            .py(if block.title.is_empty() { px(2.0) } else { px(4.0) })
            .min_h(if block.title.is_empty() { px(20.0) } else { px(28.0) })
            .border_l(px(3.0))
            .border_color(palette.border_quote)
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::BulletedListItem => div()
            .id(ElementId::NamedInteger("bullet".into(), block_idx as u64))
            .flex()
            .items_start()
            .gap(px(8.0))
            .py(px(4.0))
            .min_h(px(28.0))
            .cursor_text()
            .child(
                div()
                    .min_w(px(12.0))
                    .text_color(palette.text_muted)
                    .line_height(line_h)
                    .child(bulleted_list_marker(block.indent_depth)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(text_element))
            .into_any_element(),
        BlockKind::TaskListItem { checked } => {
            let cb = task_checkbox.unwrap_or_else(|| {
                let is_checked = *checked;
                div()
                    .min_w(px(14.0))
                    .h(px(27.2))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id(ElementId::NamedInteger("task-cb-static".into(), block_idx as u64))
                            .size(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if is_checked { palette.caret } else { palette.text_muted })
                            .bg(if is_checked { palette.caret.opacity(0.15) } else { palette.caret.opacity(0.0) })
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.caret)
                            .child(if is_checked { "✓" } else { "" }),
                    )
                    .into_any_element()
            });

            div()
                .id(ElementId::NamedInteger("task".into(), block_idx as u64))
                .flex()
                .items_start()
                .gap(px(8.0))
                .py(px(4.0))
                .min_h(px(28.0))
                .cursor_text()
                .child(cb)
                .child(div().flex_1().min_w(px(0.0)).child(text_element))
                .into_any_element()
        }
        BlockKind::NumberedListItem { number } => div()
            .id(ElementId::NamedInteger("numbered".into(), block_idx as u64))
            .flex()
            .items_start()
            .gap(px(8.0))
            .py(px(4.0))
            .min_h(px(28.0))
            .cursor_text()
            .child(
                div()
                    .min_w(px(12.0))
                    .text_color(palette.text_muted)
                    .text_size(size_px)
                    .line_height(line_h)
                    .child(numbered_list_marker(block.indent_depth, *number)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(text_element))
            .into_any_element(),
        BlockKind::FootnoteDefinition { id } => div()
            .id(ElementId::NamedInteger("footnote-def".into(), block_idx as u64))
            .flex()
            .items_start()
            .gap(px(8.0))
            .py(px(4.0))
            .min_h(px(28.0))
            .cursor_text()
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(palette.bg_surface)
                    .border_1()
                    .border_color(palette.border)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_link)
                    .child(format!("[^{id}]:")),
            )
            .child(div().flex_1().min_w(px(0.0)).child(text_element))
            .into_any_element(),
        BlockKind::CodeBlock { .. } => div()
            .id(ElementId::NamedInteger("code".into(), block_idx as u64))
            .w_full()
            .bg(palette.bg_code)
            .rounded_sm()
            .px(px(12.0))
            .py(px(8.0))
            .cursor_text()
            .child(
                div()
                    .id(ElementId::NamedInteger("code-scroll".into(), block_idx as u64))
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_x_scroll()
                    .child(text_element),
            )
            .into_any_element(),
        BlockKind::Separator => div()
            .id(ElementId::NamedInteger("sep".into(), block_idx as u64))
            .w_full()
            .pl(px(40.0))
            .pr(px(52.0))
            .py(px(10.0))
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(px(1.0))
                    .bg(palette.separator_color)
                    .rounded(px(999.0)),
            )
            .into_any_element(),
        BlockKind::HtmlBlock => {
            if !is_active
                && let Some(ref html_doc) = block.html
                && html_doc.is_semantic()
            {
                div()
                    .id(ElementId::NamedInteger("html-semantic".into(), block_idx as u64))
                    .py_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(
                        html_doc
                            .nodes
                            .iter()
                            .map(|node| render_html_node_element(node, palette, doc_dir, false)),
                    )
                    .into_any_element()
            } else {
                div()
                    .id(ElementId::NamedInteger("html-raw".into(), block_idx as u64))
                    .w_full()
                    .bg(palette.bg_code)
                    .rounded_sm()
                    .border_1()
                    .border_color(palette.border)
                    .px(px(12.0))
                    .py(px(8.0))
                    .cursor_text()
                    .child(text_element)
                    .into_any_element()
            }
        }
        BlockKind::Comment => div()
            .id(ElementId::NamedInteger("html-comment".into(), block_idx as u64))
            .px_2()
            .py_1()
            .rounded_sm()
            .bg(palette.bg_surface.opacity(0.45))
            .text_color(palette.text_muted)
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::LinkReferenceDef { .. } => div()
            .id(ElementId::NamedInteger("link-ref-def".into(), block_idx as u64))
            .py(px(2.0))
            .text_color(palette.text_muted)
            .cursor_text()
            .child(text_element)
            .into_any_element(),
        BlockKind::Paragraph => {
            if let Some(img_syntax) = parse_standalone_image(&visible_text)
                && let Some(resolved_target) = img_syntax.resolve_target(link_refs)
            {
                let resolved_src = resolve_image_source(&resolved_target.src, doc_dir);
                let preview = render_image_preview(
                    resolved_src,
                    &img_syntax.alt,
                    resolved_target.title.as_deref(),
                    palette,
                );
                if is_active {
                    div()
                        .id(ElementId::NamedInteger("para-img-edit".into(), block_idx as u64))
                        .py(px(4.0))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(text_element)
                        .child(preview)
                        .into_any_element()
                } else {
                    div()
                        .id(ElementId::NamedInteger("para-img".into(), block_idx as u64))
                        .py(px(4.0))
                        .cursor_pointer()
                        .child(preview)
                        .into_any_element()
                }
            } else {
                div()
                    .id(ElementId::NamedInteger("para".into(), block_idx as u64))
                    .py(px(4.0))
                    .min_h(px(28.0))
                    .cursor_text()
                    .child(text_element)
                    .into_any_element()
            }
        }
        BlockKind::Table(table) => render_table_grid(table, block_idx, palette, None),
    };

    if block.indent_depth > 0 {
        rendered = div()
            .pl(px(block.indent_depth as f32 * 20.0))
            .child(rendered)
            .into_any_element();
    }
    if block.quote_depth > 0 {
        rendered = wrap_with_quote_guides(rendered, block.quote_depth, palette);
    }
    rendered
}

/// Renders a GFM table grid with aligned columns, subtle borders, and header styling.
pub fn render_table_grid(
    table: &crate::engine::table::TableData,
    block_idx: usize,
    palette: &ThemePalette,
    active_cell: Option<(usize, usize)>,
) -> AnyElement {
    let col_count = table.column_count();

    let mut header_cells = Vec::new();
    for col in 0..col_count {
        let text = table.headers.get(col).map(|s| s.as_str()).unwrap_or("");
        let align = table.alignments.get(col).copied().unwrap_or_default();
        let is_focused = active_cell == Some((0, col));

        let mut cell_div = div()
            .px(px(10.0))
            .py(px(8.0))
            .min_h(px(42.0))
            .flex_1()
            .min_w(px(80.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.text_main)
            .text_size(px(17.0))
            .line_height(px(27.2));

        cell_div = match crate::ui::components::table_view::table_align_to_gpui(align) {
            TextAlign::Left => cell_div.text_left(),
            TextAlign::Center => cell_div.text_center(),
            TextAlign::Right => cell_div.text_right(),
        };

        if col + 1 < col_count {
            cell_div = cell_div.border_r_1().border_color(palette.border);
        }
        if is_focused {
            cell_div = cell_div.bg(palette.caret.opacity(0.12));
        }

        let display_text = if text.is_empty() { " ".to_string() } else { text.to_string() };
        cell_div = cell_div.child(display_text);
        header_cells.push(cell_div.into_any_element());
    }

    let header_row = div()
        .flex()
        .bg(palette.bg_surface.opacity(0.85))
        .border_b_1()
        .border_color(palette.border)
        .children(header_cells);

    let mut body_rows = Vec::new();
    let total_data_rows = table.rows.len();

    for (row_idx, row) in table.rows.iter().enumerate() {
        let is_last_row = row_idx + 1 == total_data_rows;
        let mut row_cells = Vec::new();

        for col in 0..col_count {
            let text = row.get(col).map(|s| s.as_str()).unwrap_or("");
            let align = table.alignments.get(col).copied().unwrap_or_default();
            let is_focused = active_cell == Some((row_idx + 1, col));

            let mut cell_div = div()
                .px(px(10.0))
                .py(px(8.0))
                .min_h(px(42.0))
                .flex_1()
                .min_w(px(80.0))
                .text_color(palette.text_main)
                .text_size(px(17.0))
                .line_height(px(27.2));

            cell_div = match crate::ui::components::table_view::table_align_to_gpui(align) {
                TextAlign::Left => cell_div.text_left(),
                TextAlign::Center => cell_div.text_center(),
                TextAlign::Right => cell_div.text_right(),
            };

            if col + 1 < col_count {
                cell_div = cell_div.border_r_1().border_color(palette.border);
            }
            if is_focused {
                cell_div = cell_div.bg(palette.caret.opacity(0.12));
            }

            let display_text = if text.is_empty() { " ".to_string() } else { text.to_string() };
            cell_div = cell_div.child(display_text);
            row_cells.push(cell_div.into_any_element());
        }

        let mut row_container = div().flex();
        if !is_last_row {
            row_container = row_container.border_b_1().border_color(palette.border);
        }
        body_rows.push(row_container.children(row_cells).into_any_element());
    }

    div()
        .id(ElementId::NamedInteger("table-box".into(), block_idx as u64))
        .w_full()
        .overflow_x_scroll()
        .child(
            div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(palette.border)
                .rounded(px(5.0))
                .bg(palette.bg_sheet)
                .child(header_row)
                .children(body_rows),
        )
        .into_any_element()
}

/// Renders a raw markdown line in Source mode with line numbering gutter,
/// accurate selection highlighting, and non-shifting caret.
#[allow(clippy::too_many_arguments)]
pub fn render_source_line(
    line_number: usize,
    raw_text: &str,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    font_size: f32,
    is_dark: bool,
) -> AnyElement {
    render_source_line_with_fence(
        line_number,
        raw_text,
        false,
        palette,
        is_active,
        cursor_offset,
        cursor_visible,
        selection_range,
        layout_receiver,
        font_size,
        is_dark,
    )
}

/// Fence-aware variant of [`render_source_line`] respecting active fenced code block context.
#[allow(clippy::too_many_arguments)]
pub fn render_source_line_with_fence(
    line_number: usize,
    raw_text: &str,
    inside_fence: bool,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    font_size: f32,
    is_dark: bool,
) -> AnyElement {
    let cursor = if is_active { cursor_offset } else { None };

    let mut cursor_color: Hsla = palette.caret.into();
    if !cursor_visible {
        cursor_color.a = 0.0;
    }

    let source_font = ui_font(FontWeight::NORMAL);

    let runs = crate::engine::markdown::highlight_markdown_source_runs_with_fence(
        raw_text,
        inside_fence,
        source_font,
        is_dark,
        palette.text_main.into(),
        palette.text_muted.into(),
        palette.caret.into(),
    );

    let font_size_px = px(font_size);
    let line_height_px = px((font_size * 1.625).round());
    let gutter_w = px((font_size * 2.5).max(38.0));
    let line_num_font_size = px((font_size * 0.875).round());

    let text_element = BlockTextElement::new(
        raw_text.to_string().into(),
        runs,
        font_size_px,
        line_height_px,
        TextAlign::Left,
        cursor,
        selection_range,
        cursor_color,
        palette.selection.into(),
        px(1.5),
        vec![],
        palette.bg_code.into(),
        layout_receiver,
    );

    div()
        .flex()
        .items_start()
        .py(px(1.0))
        .w_full()
        .cursor_text()
        .child(
            div()
                .w(gutter_w)
                .flex_shrink_0()
                .text_color(palette.text_muted)
                .text_right()
                .pr_3()
                .text_size(line_num_font_size)
                .line_height(line_height_px)
                .font_family(ui_font_family())
                .child(format!("{line_number}")),
        )
        .child(div().flex_1().min_w(px(0.0)).child(text_element))
        .into_any_element()
}

/// Renders a plain text line without any line-number gutter (100% authentic Notepad behavior).
#[allow(clippy::too_many_arguments)]
pub fn render_plain_line(
    raw_text: &str,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    font_size: f32,
) -> AnyElement {
    let cursor = if is_active { cursor_offset } else { None };

    let mut cursor_color: Hsla = palette.caret.into();
    if !cursor_visible {
        cursor_color.a = 0.0;
    }

    let text_font = ui_font(FontWeight::NORMAL);

    let runs = vec![TextRun {
        len: raw_text.len(),
        font: text_font,
        color: palette.text_main.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }];

    let font_size_px = px(font_size);
    let line_height_px = px((font_size * 1.5).round());

    let text_element = BlockTextElement::new(
        raw_text.to_string().into(),
        runs,
        font_size_px,
        line_height_px,
        TextAlign::Left,
        cursor,
        selection_range,
        cursor_color,
        palette.selection.into(),
        px(1.5),
        vec![],
        palette.bg_code.into(),
        layout_receiver,
    );

    div()
        .flex()
        .items_start()
        .py(px(0.5))
        .w_full()
        .cursor_text()
        .child(div().flex_1().min_w(px(0.0)).child(text_element))
        .into_any_element()
}

/// Renders a syntax-highlighted code line with line numbering gutter.
#[allow(clippy::too_many_arguments)]
pub fn render_code_line(
    line_number: usize,
    raw_text: &str,
    lang: crate::engine::code_highlight::CodeLanguage,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    font_size: f32,
) -> AnyElement {
    let cursor = if is_active { cursor_offset } else { None };

    let mut cursor_color: Hsla = palette.caret.into();
    if !cursor_visible {
        cursor_color.a = 0.0;
    }

    let mut runs = crate::engine::code_highlight::highlight_code_line_runs(raw_text, lang, palette);
    let unified_family = SharedString::from(ui_font_family());
    for run in &mut runs {
        run.font.family = unified_family.clone();
    }

    let font_size_px = px(font_size);
    let line_height_px = px((font_size * 1.5).round());
    let gutter_w = px((font_size * 2.5).max(38.0));
    let line_num_font_size = px((font_size * 0.875).round());

    let text_element = BlockTextElement::new(
        raw_text.to_string().into(),
        runs,
        font_size_px,
        line_height_px,
        TextAlign::Left,
        cursor,
        selection_range,
        cursor_color,
        palette.selection.into(),
        px(1.5),
        vec![],
        palette.bg_code.into(),
        layout_receiver,
    );

    let gutter = div()
        .w(gutter_w)
        .flex_shrink_0()
        .mr(px(16.0))
        .text_color(if is_active { palette.text_main } else { palette.text_muted })
        .text_size(line_num_font_size)
        .line_height(line_height_px)
        .font_family(ui_font_family())
        .text_right()
        .child(format!("{}", line_number));

    div()
        .flex()
        .items_start()
        .py(px(0.5))
        .w_full()
        .cursor_text()
        .child(gutter)
        .child(div().flex_1().min_w(px(0.0)).child(text_element))
        .into_any_element()
}

/// Renders a JSON line with syntax highlighting, depth-colored brackets, line numbering gutter,
/// and interactive folding chevron (▼ / ▶).
#[allow(clippy::too_many_arguments)]
pub fn render_json_line(
    line_number: usize,
    raw_text: &str,
    fold_chevron: Option<AnyElement>,
    palette: &ThemePalette,
    is_active: bool,
    cursor_offset: Option<usize>,
    cursor_visible: bool,
    selection_range: Option<Range<usize>>,
    layout_receiver: Option<Rc<RefCell<Option<CachedBlockLayout>>>>,
    font_size: f32,
    start_depth: usize,
    is_dark: bool,
    has_error: bool,
    matched_bracket_cols: &[usize],
) -> AnyElement {
    let cursor = if is_active { cursor_offset } else { None };

    let mut cursor_color: Hsla = palette.caret.into();
    if !cursor_visible {
        cursor_color.a = 0.0;
    }

    let json_font = ui_font(FontWeight::NORMAL);

    let (mut runs, _) = crate::engine::json::highlight_json_line_runs(
        raw_text,
        start_depth,
        json_font,
        is_dark,
        palette.text_main.into(),
    );

    if !matched_bracket_cols.is_empty() {
        let mut curr_offset = 0;
        for run in &mut runs {
            let next_offset = curr_offset + run.len;
            if matched_bracket_cols.iter().any(|&col| curr_offset <= col && col < next_offset) {
                let bracket_bg = if is_dark {
                    hsla(0.6, 0.4, 0.5, 0.35)
                } else {
                    hsla(0.6, 0.5, 0.6, 0.25)
                };
                run.background_color = Some(bracket_bg);
                run.underline = Some(UnderlineStyle {
                    color: Some(if is_dark {
                        hsla(0.55, 0.8, 0.7, 0.9)
                    } else {
                        hsla(0.55, 0.8, 0.4, 0.9)
                    }),
                    thickness: px(1.5),
                    wavy: false,
                });
            }
            curr_offset = next_offset;
        }
    }

    let font_size_px = px(font_size);
    let line_height_px = px((font_size * 1.625).round());
    let gutter_w = px((font_size * 2.8).max(44.0));
    let line_num_font_size = px((font_size * 0.875).round());

    let text_element = BlockTextElement::new(
        raw_text.to_string().into(),
        runs,
        font_size_px,
        line_height_px,
        TextAlign::Left,
        cursor,
        selection_range,
        cursor_color,
        palette.selection.into(),
        px(1.5),
        vec![],
        palette.bg_code.into(),
        layout_receiver,
    );

    let line_num_color = if has_error {
        if is_dark {
            hsla(0.0, 0.85, 0.65, 1.0)
        } else {
            hsla(0.0, 0.75, 0.45, 1.0)
        }
    } else if is_active {
        palette.text_main.into()
    } else {
        palette.text_muted.into()
    };

    let error_badge = if has_error {
        Some(
            div()
                .w(px(5.0))
                .h(px(5.0))
                .rounded(px(2.5))
                .bg(if is_dark {
                    hsla(0.0, 0.85, 0.65, 1.0)
                } else {
                    hsla(0.0, 0.75, 0.45, 1.0)
                })
                .mr_1()
                .into_any_element(),
        )
    } else {
        None
    };

    let mut line_container = div()
        .flex()
        .items_start()
        .py(px(1.0))
        .w_full()
        .cursor_text();

    if is_active {
        line_container = line_container.bg(palette.bg_surface.opacity(0.6));
    }

    line_container
        .child(
            div()
                .w(gutter_w)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .pr_2()
                .children(error_badge)
                .child(
                    div()
                        .flex_1()
                        .text_right()
                        .text_color(line_num_color)
                        .text_size(line_num_font_size)
                        .line_height(line_height_px)
                        .font_family(ui_font_family())
                        .child(format!("{line_number}")),
                )
                .children(fold_chevron),
        )
        .child(div().flex_1().min_w(px(0.0)).child(text_element))
        .into_any_element()
}
