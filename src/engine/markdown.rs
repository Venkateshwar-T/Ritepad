//! Markdown source tokenization and syntax highlighting for Source mode.

use gpui::{Font, FontStyle, FontWeight, Hsla, StrikethroughStyle, TextRun, UnderlineStyle};

/// High-performance source line syntax highlighter for Markdown mode.
/// Produces accurate GPUI `TextRun`s preserving exact byte lengths (`sum(run.len) == line.len()`).
pub fn highlight_markdown_source_runs(
    line: &str,
    font: Font,
    is_dark: bool,
    palette_text: Hsla,
    palette_muted: Hsla,
    palette_accent: Hsla,
) -> Vec<TextRun> {
    highlight_markdown_source_runs_with_fence(
        line,
        false,
        font,
        is_dark,
        palette_text,
        palette_muted,
        palette_accent,
    )
}

/// Fence-aware variant of [`highlight_markdown_source_runs`] so body lines inside ``` or ~~~ code
/// blocks are not mis-highlighted as Markdown headings, quotes, or lists.
pub fn highlight_markdown_source_runs_with_fence(
    line: &str,
    inside_fence: bool,
    font: Font,
    is_dark: bool,
    palette_text: Hsla,
    palette_muted: Hsla,
    palette_accent: Hsla,
) -> Vec<TextRun> {
    if line.is_empty() {
        return vec![TextRun {
            len: 0,
            font,
            color: palette_text,
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
    }

    let code_color = if is_dark {
        gpui::hsla(0.48, 0.7, 0.65, 1.0)
    } else {
        gpui::hsla(0.48, 0.8, 0.3, 1.0)
    };
    let link_color = if is_dark {
        gpui::hsla(0.58, 0.75, 0.7, 1.0)
    } else {
        gpui::hsla(0.58, 0.8, 0.4, 1.0)
    };
    let check_color = if is_dark {
        gpui::hsla(0.38, 0.75, 0.6, 1.0)
    } else {
        gpui::hsla(0.38, 0.8, 0.35, 1.0)
    };

    // Strip any leading quote / indent prefix chain (`> `, `> > `, `  `) first so nested blocks highlight accurately.
    let mut prefix_len = 0usize;
    let mut prefix_runs = Vec::new();
    loop {
        let rem = &line[prefix_len..];
        let trimmed = rem.trim_start_matches(' ');
        let spaces = rem.len() - trimmed.len();
        if spaces <= 3 && trimmed.starts_with('>') {
            let marker_bytes = spaces + 1 + usize::from(trimmed[1..].starts_with(' '));
            prefix_runs.push(TextRun {
                len: marker_bytes,
                font: font.clone(),
                color: palette_accent,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            prefix_len += marker_bytes;
        } else if spaces > 0 {
            prefix_runs.push(TextRun {
                len: spaces,
                font: font.clone(),
                color: palette_text,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            prefix_len += spaces;
            break;
        } else {
            break;
        }
    }

    let body = &line[prefix_len..];

    // 1. Fenced Code Block: ```[lang] or ~~~[lang] (including inside quotes)
    if body.starts_with("```") || body.starts_with("~~~") {
        let fence_len = 3;
        prefix_runs.push(TextRun {
            len: fence_len,
            font: font.clone(),
            color: palette_muted,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        if body.len() > fence_len {
            prefix_runs.push(TextRun {
                len: body.len() - fence_len,
                font: Font {
                    weight: FontWeight::BOLD,
                    ..font
                },
                color: if is_dark {
                    gpui::hsla(0.12, 0.8, 0.7, 1.0)
                } else {
                    gpui::hsla(0.12, 0.8, 0.4, 1.0)
                },
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        return prefix_runs;
    }

    if inside_fence {
        if !body.is_empty() {
            prefix_runs.push(TextRun {
                len: body.len(),
                font,
                color: code_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        return prefix_runs;
    }

    if body.is_empty() {
        return if prefix_runs.is_empty() {
            vec![TextRun {
                len: 0,
                font,
                color: palette_text,
                background_color: None,
                underline: None,
                strikethrough: None,
            }]
        } else {
            prefix_runs
        };
    }

    // 2. HTML comments and standalone HTML tags
    if body.starts_with("<!--") {
        prefix_runs.push(TextRun {
            len: body.len(),
            font,
            color: palette_muted,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        return prefix_runs;
    }

    // 3. Horizontal Rule: ---, ***, ___
    let trimmed = body.trim();
    if trimmed == "---" || trimmed == "***" || trimmed == "___" {
        prefix_runs.push(TextRun {
            len: body.len(),
            font,
            color: palette_muted,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        return prefix_runs;
    }

    // 4. Headings: #..######
    if body.starts_with('#') {
        let hash_count = body.chars().take_while(|&c| c == '#').count();
        if hash_count <= 6 && body[hash_count..].starts_with(' ') {
            let marker_len = hash_count + 1;
            prefix_runs.push(TextRun {
                len: marker_len,
                font: Font {
                    weight: FontWeight::BOLD,
                    ..font.clone()
                },
                color: palette_accent,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            if body.len() > marker_len {
                prefix_runs.push(TextRun {
                    len: body.len() - marker_len,
                    font: Font {
                        weight: FontWeight::BOLD,
                        ..font
                    },
                    color: palette_text,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            return prefix_runs;
        }
    }

    // 5. Footnote definition `[^id]: body` or link reference def `[id]: dest`
    if body.starts_with("[^")
        && let Some(colon_end) = body.find("]:")
    {
        let marker_len = colon_end + 2;
        prefix_runs.push(TextRun {
            len: marker_len,
            font: font.clone(),
            color: link_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        if body.len() > marker_len {
            prefix_runs.append(&mut tokenize_inline_markdown(
                &body[marker_len..],
                font,
                is_dark,
                palette_text,
                palette_muted,
                code_color,
                link_color,
            ));
        }
        return prefix_runs;
    }

    // 6. Task List Item: - [ ] or - [x]
    if body.starts_with("- [ ] ") || body.starts_with("- [x] ") || body.starts_with("- [X] ") {
        let is_checked = body.starts_with("- [x] ") || body.starts_with("- [X] ");
        prefix_runs.push(TextRun {
            len: 3,
            font: font.clone(),
            color: palette_muted,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        prefix_runs.push(TextRun {
            len: 1,
            font: Font {
                weight: FontWeight::BOLD,
                ..font.clone()
            },
            color: if is_checked { check_color } else { palette_muted },
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        prefix_runs.push(TextRun {
            len: 2,
            font: font.clone(),
            color: palette_muted,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        if body.len() > 6 {
            prefix_runs.append(&mut tokenize_inline_markdown(
                &body[6..],
                font,
                is_dark,
                palette_text,
                palette_muted,
                code_color,
                link_color,
            ));
        }
        return prefix_runs;
    }

    // 7. Bulleted List: - , * , +
    if body.starts_with("- ") || body.starts_with("* ") || body.starts_with("+ ") {
        prefix_runs.push(TextRun {
            len: 2,
            font: font.clone(),
            color: palette_accent,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        if body.len() > 2 {
            prefix_runs.append(&mut tokenize_inline_markdown(
                &body[2..],
                font,
                is_dark,
                palette_text,
                palette_muted,
                code_color,
                link_color,
            ));
        }
        return prefix_runs;
    }

    // 8. Numbered List: 1. , 1) , 12.
    let num_split = body
        .find(". ")
        .filter(|&dot_idx| dot_idx > 0 && body[..dot_idx].bytes().all(|b| b.is_ascii_digit()))
        .or_else(|| {
            body.find(") ")
                .filter(|&p_idx| p_idx > 0 && body[..p_idx].bytes().all(|b| b.is_ascii_digit()))
        });
    if let Some(sep_idx) = num_split {
        let marker_len = sep_idx + 2;
        prefix_runs.push(TextRun {
            len: marker_len,
            font: font.clone(),
            color: palette_accent,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        if body.len() > marker_len {
            prefix_runs.append(&mut tokenize_inline_markdown(
                &body[marker_len..],
                font,
                is_dark,
                palette_text,
                palette_muted,
                code_color,
                link_color,
            ));
        }
        return prefix_runs;
    }

    // 9. General body with inline tokens
    prefix_runs.append(&mut tokenize_inline_markdown(
        body,
        font,
        is_dark,
        palette_text,
        palette_muted,
        code_color,
        link_color,
    ));
    prefix_runs
}

struct NextScanCache(Option<Option<usize>>);

impl NextScanCache {
    #[inline]
    fn new() -> Self {
        Self(None)
    }

    #[inline]
    fn find(&mut self, text: &str, needle: &str, from: usize) -> Option<usize> {
        if let Some(cached) = self.0 {
            match cached {
                None => return None,
                Some(pos) if pos >= from => return Some(pos),
                _ => {}
            }
        }
        let found = text[from..].find(needle).map(|rel| from + rel);
        self.0 = Some(found);
        found
    }
}

/// Tokenizes inline formatting (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[label](url)`) within text in O(L).
fn tokenize_inline_markdown(
    text: &str,
    font: Font,
    _is_dark: bool,
    text_color: Hsla,
    muted_color: Hsla,
    code_color: Hsla,
    link_color: Hsla,
) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut plain_start = 0;
    let mut code_cache = NextScanCache::new();
    let mut bold_cache = NextScanCache::new();
    let mut strike_cache = NextScanCache::new();
    let mut italic_cache = NextScanCache::new();
    let mut link_sep_cache = NextScanCache::new();
    let mut link_end_cache = NextScanCache::new();

    while i < len {
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(close_idx) = code_cache.find(text, "`", i + 1)
        {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // Opening delimiter
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            // Code content
            if close_idx > i + 1 {
                runs.push(TextRun {
                    len: close_idx - (i + 1),
                    font: font.clone(),
                    color: code_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // Closing delimiter
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i = close_idx + 1;
            plain_start = i;
            continue;
        }

        // Bold: **...**
        if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'*'
            && let Some(close_idx) = bold_cache.find(text, "**", i + 2)
        {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // Opening **
            runs.push(TextRun {
                len: 2,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            // Bold content
            if close_idx > i + 2 {
                runs.push(TextRun {
                    len: close_idx - (i + 2),
                    font: Font {
                        weight: FontWeight::BOLD,
                        ..font.clone()
                    },
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // Closing **
            runs.push(TextRun {
                len: 2,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i = close_idx + 2;
            plain_start = i;
            continue;
        }

        // Strikethrough: ~~...~~
        if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~'
            && let Some(close_idx) = strike_cache.find(text, "~~", i + 2)
        {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            runs.push(TextRun {
                len: 2,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            if close_idx > i + 2 {
                runs.push(TextRun {
                    len: close_idx - (i + 2),
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: Some(StrikethroughStyle {
                        thickness: gpui::px(1.0),
                        color: Some(text_color),
                    }),
                });
            }
            runs.push(TextRun {
                len: 2,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i = close_idx + 2;
            plain_start = i;
            continue;
        }

        // Italic: *...*
        if bytes[i] == b'*'
            && let Some(close_idx) = italic_cache.find(text, "*", i + 1)
        {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            if close_idx > i + 1 {
                runs.push(TextRun {
                    len: close_idx - (i + 1),
                    font: Font {
                        style: FontStyle::Italic,
                        ..font.clone()
                    },
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i = close_idx + 1;
            plain_start = i;
            continue;
        }

        // Link: [label](url)
        if bytes[i] == b'['
            && let Some(bracket_end_idx) = link_sep_cache.find(text, "](", i + 1)
            && let Some(paren_end_idx) = link_end_cache.find(text, ")", bracket_end_idx + 2)
        {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // "["
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            // Label
            if bracket_end_idx > i + 1 {
                runs.push(TextRun {
                    len: bracket_end_idx - (i + 1),
                    font: font.clone(),
                    color: link_color,
                    background_color: None,
                    underline: Some(UnderlineStyle {
                        thickness: gpui::px(1.0),
                        color: Some(link_color),
                        wavy: false,
                    }),
                    strikethrough: None,
                });
            }
            // "]("
            runs.push(TextRun {
                len: 2,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            // URL
            if paren_end_idx > bracket_end_idx + 2 {
                runs.push(TextRun {
                    len: paren_end_idx - (bracket_end_idx + 2),
                    font: font.clone(),
                    color: muted_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            // ")"
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i = paren_end_idx + 1;
            plain_start = i;
            continue;
        }

        // Table pipes: |
        if bytes[i] == b'|' {
            if i > plain_start {
                runs.push(TextRun {
                    len: i - plain_start,
                    font: font.clone(),
                    color: text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            runs.push(TextRun {
                len: 1,
                font: font.clone(),
                color: muted_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            i += 1;
            plain_start = i;
            continue;
        }

        // Advance to next char boundary
        let ch = text[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }

    if plain_start < len {
        runs.push(TextRun {
            len: len - plain_start,
            font,
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }

    runs
}

/// Finds an active link URL at the specified character byte offset in a markdown line.
///
/// Supports markdown links `[label](url)`, autolinks `<http...>`, and bare `http://`/`https://` URLs.
/// Only permits safe URL schemes (`http://`, `https://`, `mailto:`).
pub fn find_link_at(text: &str, offset: usize) -> Option<String> {
    if text.is_empty() || offset > text.len() {
        return None;
    }

    let links = find_all_links(text);
    for (range, url) in links {
        if offset >= range.start && offset <= range.end {
            return Some(url);
        }
    }

    None
}

/// Extracts all link ranges and their target URLs from a markdown text line in linear time.
pub fn find_all_links(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut links = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();

    // 1. Markdown links: [label](url)
    let mut link_sep_cache = NextScanCache::new();
    let mut link_end_cache = NextScanCache::new();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'['
            && let Some(after_label) = link_sep_cache.find(text, "](", i + 1)
        {
            let url_start = after_label + 2;
            if let Some(link_close) = link_end_cache.find(text, ")", url_start) {
                let link_end = link_close + 1;
                let raw_url = text[url_start..link_close].trim();
                let clean = clean_url(raw_url);
                if is_safe_url(&clean) {
                    links.push((i..link_end, clean));
                }
                i = link_end;
                continue;
            }
        }
        i += 1;
    }

    // 2. Autolinks: <http://...> or <https://...>
    let mut autolink_end_cache = NextScanCache::new();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'<'
            && let Some(end) = autolink_end_cache.find(text, ">", i + 1)
        {
            let candidate = text[i + 1..end].trim();
            if (candidate.starts_with("http://")
                || candidate.starts_with("https://")
                || candidate.starts_with("mailto:"))
                && is_safe_url(candidate)
            {
                links.push((i..end + 1, candidate.to_string()));
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }

    // 3. Bare URLs: https:// or http:// (avoiding already matched spans)
    for proto in &["https://", "http://", "mailto:"] {
        let mut search_from = 0;
        while let Some(proto_pos) = text[search_from..].find(proto) {
            let url_start = search_from + proto_pos;
            let rest = &text[url_start..];
            let url_len: usize = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != ')' && *c != ']' && *c != '>' && *c != '"' && *c != '\'')
                .map(|c| c.len_utf8())
                .sum();
            let url_end = url_start + url_len;
            let raw = text[url_start..url_end].trim_end_matches(&['.', ',', ';', ':'][..]);
            if is_safe_url(raw) {
                let actual_end = url_start + raw.len();
                let already_covered = links.iter().any(|(r, _)| r.start <= url_start && actual_end <= r.end);
                if !already_covered {
                    links.push((url_start..actual_end, raw.to_string()));
                }
            }
            search_from = url_end.max(url_start + proto.len());
        }
    }

    links
}

/// Validates that a URL uses a safe web scheme and contains no whitespace, control characters, quotes, or shell redirection metacharacters.
pub fn is_safe_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.len() != url.len() {
        return false;
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") && !trimmed.starts_with("mailto:") {
        return false;
    }
    !trimmed.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(
                c,
                '&' | '|' | ';' | '^' | '`' | '$' | '<' | '>' | '"' | '\'' | '\\' | '%'
            )
    })
}

fn clean_url(url: &str) -> String {
    url.trim_matches(|c| c == '<' || c == '>' || c == '"' || c == '\'').to_string()
}

/// Opens a validated web link or mailto URL in the default system browser, returning an error description on failure.
pub fn try_open_url_in_browser(url: &str) -> Result<(), String> {
    if !is_safe_url(url) {
        return Err("Blocked unsafe or malformed URL".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
        let wide_url: Vec<u16> = OsStr::new(url).encode_wide().chain(std::iter::once(0)).collect();
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                wide_url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (rc as usize) <= 32 {
            return Err(format!("Failed to open URL (Windows code {})", rc as usize));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err("Unsupported platform for URL launching".to_string())
    }
}

/// Opens a web link or mailto URL in the default system browser.
pub fn open_url_in_browser(url: &str) {
    let _ = try_open_url_in_browser(url);
}
