//! Markdown image syntax, reference definitions, and local/remote source resolution.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use gpui::{SharedUri, http_client::Uri};

use super::link::{LinkReferenceDefinitions, parse_link_target};
use super::str_util::{
    find_unescaped_byte, is_escaped_byte, normalize_reference_label, unescape_ascii_punctuation,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageTarget {
    Direct {
        src: String,
        title: Option<String>,
    },
    Reference {
        label: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageSyntax {
    pub alt: String,
    pub target: ImageTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlContainerImage {
    pub syntax: ImageSyntax,
    pub link_target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedImageTarget {
    pub src: String,
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageResolvedSource {
    Local(PathBuf),
    Remote(SharedUri),
}

pub type ImageReferenceDefinitions = HashMap<String, ResolvedImageTarget>;

impl ImageSyntax {
    pub fn resolve_target(&self, refs: &LinkReferenceDefinitions) -> Option<ResolvedImageTarget> {
        match &self.target {
            ImageTarget::Direct { src, title } => Some(ResolvedImageTarget {
                src: src.clone(),
                title: title.clone(),
            }),
            ImageTarget::Reference { label } => {
                let def = refs.get(label)?;
                Some(ResolvedImageTarget {
                    src: def.destination.clone(),
                    title: def.title.clone(),
                })
            }
        }
    }
}

/// Checks whether an image source is a remote HTTP(S) URI.
pub fn is_remote_image_source(source: &str) -> bool {
    Uri::from_str(source.trim())
        .ok()
        .and_then(|uri| uri.scheme_str().map(str::to_owned))
        .is_some_and(|scheme| matches!(scheme.as_str(), "http" | "https"))
}

/// Classifies an image source as remote URI or resolved local path relative to `base_dir`.
pub fn resolve_image_source(source: &str, base_dir: Option<&Path>) -> ImageResolvedSource {
    if is_remote_image_source(source) {
        return ImageResolvedSource::Remote(SharedUri::from(source.trim().to_string()));
    }
    let trimmed = source.trim();
    let stripped = trimmed
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or(trimmed);
    let path = Path::new(stripped);
    if path.is_absolute() {
        return ImageResolvedSource::Local(path.to_path_buf());
    }
    let resolved = base_dir
        .map(|dir| dir.join(path))
        .unwrap_or_else(|| path.to_path_buf());
    ImageResolvedSource::Local(resolved)
}

/// Parses a trimmed single-line standalone Markdown image (`![alt](src)` or `![alt][ref]`).
pub fn parse_standalone_image(markdown: &str) -> Option<ImageSyntax> {
    if markdown.contains('\n') || markdown.contains('\r') {
        return None;
    }
    let markdown = markdown.trim();
    if !markdown.starts_with("![") {
        return None;
    }

    let bytes = markdown.as_bytes();
    let alt_end = find_unescaped_byte(markdown, 2, b']')?;
    let alt = unescape_ascii_punctuation(&markdown[2..alt_end]);
    match bytes.get(alt_end + 1) {
        Some(b'(') if markdown.ends_with(')') => {
            let inner = &markdown[alt_end + 2..markdown.len() - 1];
            let (src, title) = parse_image_target(inner)?;
            Some(ImageSyntax {
                alt,
                target: ImageTarget::Direct { src, title },
            })
        }
        Some(b'[') if markdown.ends_with(']') => {
            let raw_label = &markdown[alt_end + 2..markdown.len() - 1];
            let label_source = if raw_label.is_empty() {
                alt.as_str()
            } else {
                raw_label
            };
            let label = normalize_reference_label(label_source)?;
            Some(ImageSyntax {
                alt,
                target: ImageTarget::Reference { label },
            })
        }
        None if alt_end + 1 == markdown.len() => {
            let label = normalize_reference_label(&alt)?;
            Some(ImageSyntax {
                alt,
                target: ImageTarget::Reference { label },
            })
        }
        _ => None,
    }
}

/// Parses an inline image line inside an HTML container (`![alt](url)` or `[![alt](url)](href)`).
pub fn parse_html_container_image_line(line: &str) -> Option<HtmlContainerImage> {
    let line = line.trim();
    if let Some(syntax) = parse_standalone_image(line) {
        return Some(HtmlContainerImage {
            syntax,
            link_target: None,
        });
    }
    let inner = line.strip_prefix('[')?;
    if !inner.starts_with("![") {
        return None;
    }
    let alt_end = find_unescaped_byte(inner, 2, b']')?;
    if inner.as_bytes().get(alt_end + 1) != Some(&b'(') {
        return None;
    }
    let img_close = find_unescaped_byte(inner, alt_end + 2, b')')?;
    let syntax = parse_standalone_image(&inner[..img_close + 1])?;
    let tail = inner.get(img_close + 1..)?;
    let href_inner = tail.strip_prefix("](")?.strip_suffix(')')?;
    let (link_target, _) = parse_link_target(href_inner)?;
    Some(HtmlContainerImage {
        syntax,
        link_target: Some(link_target),
    })
}

fn parse_image_target(inner: &str) -> Option<(String, Option<String>)> {
    let (dest, title) = parse_link_target(inner)?;
    if dest.is_empty() || is_escaped_byte(&dest, dest.len()) {
        return None;
    }
    Some((dest, title))
}
