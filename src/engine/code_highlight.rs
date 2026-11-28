//! Fast streaming syntax highlighter for popular programming languages.
//!
//! Provides lightweight, sub-microsecond syntax highlighting without heavy
//! tree-sitter or syntect dependencies, preserving minimal binary size and
//! zero CPU latency.

use gpui::{FontWeight, TextRun};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CodeLanguage {
    #[default]
    Rust,
    Python,
    Java,
    Cpp,
    C,
    JavaScript,
    TypeScript,
    Go,
    CSharp,
    Html,
    Css,
    Shell,
    Sql,
    Php,
    Ruby,
    Kotlin,
    Swift,
    Dart,
    Yaml,
    Toml,
    Lua,
    R,
    Json,
    Other,
}

impl CodeLanguage {
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "py" | "pyw" => Self::Python,
            "java" => Self::Java,
            "cpp" | "cc" | "cxx" | "hpp" | "hxx" => Self::Cpp,
            "c" | "h" => Self::C,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "mts" | "cts" | "tsx" => Self::TypeScript,
            "go" => Self::Go,
            "cs" => Self::CSharp,
            "html" | "htm" | "xml" | "svg" => Self::Html,
            "css" | "scss" | "less" => Self::Css,
            "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" => Self::Shell,
            "sql" => Self::Sql,
            "php" | "phtml" | "php3" | "php4" | "php5" | "phps" => Self::Php,
            "rb" | "rbw" | "rake" | "gemspec" => Self::Ruby,
            "kt" | "kts" => Self::Kotlin,
            "swift" => Self::Swift,
            "dart" => Self::Dart,
            "yaml" | "yml" => Self::Yaml,
            "toml" => Self::Toml,
            "lua" => Self::Lua,
            "r" | "rmd" => Self::R,
            "json" | "jsonc" | "jsonl" | "json5" => Self::Json,
            _ => Self::Other,
        }
    }

    /// Resolves a Markdown fenced code-block info string (e.g. `"rust"`, `"python"`, `"c++"`) to a `CodeLanguage`.
    pub fn from_info(info: &str) -> Self {
        let token = info
            .trim()
            .split(|c: char| c.is_ascii_whitespace() || c == ',' || c == '{')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match token.as_str() {
            "rust" => Self::Rust,
            "python" | "py3" => Self::Python,
            "javascript" | "node" => Self::JavaScript,
            "typescript" => Self::TypeScript,
            "c++" | "cplusplus" => Self::Cpp,
            "csharp" | "c#" => Self::CSharp,
            "golang" => Self::Go,
            "shell" | "bash" | "zsh" | "sh" | "fish" | "powershell" | "pwsh" | "console" => Self::Shell,
            "ruby" => Self::Ruby,
            "kotlin" => Self::Kotlin,
            _ => Self::from_extension(&token),
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Rust => "RUST",
            Self::Python => "PYTHON",
            Self::Java => "JAVA",
            Self::Cpp => "C++",
            Self::C => "C",
            Self::JavaScript => "JAVASCRIPT",
            Self::TypeScript => "TYPESCRIPT",
            Self::Go => "GO",
            Self::CSharp => "C#",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Shell => "SHELL",
            Self::Sql => "SQL",
            Self::Php => "PHP",
            Self::Ruby => "RUBY",
            Self::Kotlin => "KOTLIN",
            Self::Swift => "SWIFT",
            Self::Dart => "DART",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Lua => "LUA",
            Self::R => "R",
            Self::Json => "JSON",
            Self::Other => "CODE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    Type,
    String,
    Number,
    Comment,
    Function,
    Operator,
    Punctuation,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightToken {
    pub range: Range<usize>,
    pub kind: TokenKind,
}

#[inline]
fn supports_c_block_comment(lang: CodeLanguage) -> bool {
    matches!(
        lang,
        CodeLanguage::Rust
            | CodeLanguage::Cpp
            | CodeLanguage::C
            | CodeLanguage::Java
            | CodeLanguage::CSharp
            | CodeLanguage::Go
            | CodeLanguage::JavaScript
            | CodeLanguage::TypeScript
            | CodeLanguage::Php
            | CodeLanguage::Kotlin
            | CodeLanguage::Swift
            | CodeLanguage::Dart
            | CodeLanguage::Css
            | CodeLanguage::Sql
            | CodeLanguage::Other
    )
}

#[inline]
fn starts_comment_at(bytes: &[u8], i: usize, lang: CodeLanguage) -> bool {
    let len = bytes.len();
    let b = bytes[i];
    if matches!(
        lang,
        CodeLanguage::Rust
            | CodeLanguage::Cpp
            | CodeLanguage::C
            | CodeLanguage::Java
            | CodeLanguage::CSharp
            | CodeLanguage::Go
            | CodeLanguage::JavaScript
            | CodeLanguage::TypeScript
            | CodeLanguage::Php
            | CodeLanguage::Kotlin
            | CodeLanguage::Swift
            | CodeLanguage::Dart
            | CodeLanguage::Other
    ) && b == b'/'
        && i + 1 < len
        && bytes[i + 1] == b'/'
    {
        return true;
    }
    if supports_c_block_comment(lang)
        && b == b'/'
        && i + 1 < len
        && bytes[i + 1] == b'*'
    {
        return true;
    }
    if matches!(
        lang,
        CodeLanguage::Python
            | CodeLanguage::Shell
            | CodeLanguage::Ruby
            | CodeLanguage::Yaml
            | CodeLanguage::Toml
            | CodeLanguage::R
            | CodeLanguage::Php
    ) && b == b'#'
    {
        return true;
    }
    if matches!(lang, CodeLanguage::Sql | CodeLanguage::Lua)
        && b == b'-'
        && i + 1 < len
        && bytes[i + 1] == b'-'
    {
        return true;
    }
    if lang == CodeLanguage::Html
        && i + 4 <= len
        && &bytes[i..i + 4] == b"<!--"
    {
        return true;
    }
    false
}

/// Tokenizes a single line of source code into syntax tokens.
pub fn tokenize_code_line(text: &str, lang: CodeLanguage) -> Vec<HighlightToken> {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];

        // 1. Comments (single-line block comments `/* ... */` / `<!-- ... -->` and line comments)
        if b == b'/'
            && i + 1 < len
            && bytes[i + 1] == b'*'
            && supports_c_block_comment(lang)
        {
            let start = i;
            i += 2;
            while i + 1 < len {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                i += 1;
            }
            if i + 1 == len {
                i = len;
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Comment,
            });
            continue;
        }

        if lang == CodeLanguage::Html && i + 4 <= len && &bytes[i..i + 4] == b"<!--" {
            let start = i;
            i += 4;
            while i + 3 <= len {
                if &bytes[i..i + 3] == b"-->" {
                    i += 3;
                    break;
                }
                i += 1;
            }
            if i + 3 > len {
                i = len;
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Comment,
            });
            continue;
        }

        if starts_comment_at(bytes, i, lang) {
            tokens.push(HighlightToken {
                range: i..len,
                kind: TokenKind::Comment,
            });
            break;
        }

        // 2. Whitespace
        if b.is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Plain,
            });
            continue;
        }

        // 2b. Rust lifetimes ('a, 'static, '_) vs char literals ('x', '\n')
        if lang == CodeLanguage::Rust && b == b'\'' {
            let start = i;
            if i + 1 < len && bytes[i + 1] == b'\\' {
                i += 2;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                    } else if bytes[i] == b'\'' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                tokens.push(HighlightToken {
                    range: start..i,
                    kind: TokenKind::String,
                });
                continue;
            }
            if let Some(ch) = text[i + 1..].chars().next() {
                let after_ch = i + 1 + ch.len_utf8();
                if after_ch < len && bytes[after_ch] == b'\'' {
                    i = after_ch + 1;
                    tokens.push(HighlightToken {
                        range: start..i,
                        kind: TokenKind::String,
                    });
                    continue;
                }
            }
            if i + 1 < len && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                tokens.push(HighlightToken {
                    range: start..i,
                    kind: TokenKind::Type,
                });
                continue;
            }
            i += 1;
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Operator,
            });
            continue;
        }

        // 3. String literals ("...", '...', `...`)
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == quote {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::String,
            });
            continue;
        }

        // 3b. CSS hex colors (#abc, #aabbcc)
        if lang == CodeLanguage::Css
            && b == b'#'
            && i + 1 < len
            && bytes[i + 1].is_ascii_hexdigit()
        {
            let start = i;
            i += 1;
            while i < len && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Number,
            });
            continue;
        }

        // 4. Numbers (strict `.` bounds so `1..10` and `tuple.0` are split properly)
        let is_leading_dot_float = b == b'.'
            && i + 1 < len
            && bytes[i + 1].is_ascii_digit()
            && !(i > 0
                && (bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b')'
                    || bytes[i - 1] == b']'));
        if b.is_ascii_digit() || is_leading_dot_float {
            let start = i;
            if b == b'0'
                && i + 1 < len
                && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
            {
                i += 2;
                while i < len && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                    i += 1;
                }
            } else {
                let mut seen_dot = is_leading_dot_float;
                if is_leading_dot_float {
                    i += 1;
                }
                while i < len {
                    if bytes[i].is_ascii_digit() || bytes[i] == b'_' {
                        i += 1;
                    } else if bytes[i] == b'.'
                        && !seen_dot
                        && i + 1 < len
                        && bytes[i + 1].is_ascii_digit()
                    {
                        seen_dot = true;
                        i += 1;
                    } else if matches!(bytes[i], b'e' | b'E')
                        && i + 1 < len
                        && (bytes[i + 1].is_ascii_digit()
                            || (matches!(bytes[i + 1], b'+' | b'-')
                                && i + 2 < len
                                && bytes[i + 2].is_ascii_digit()))
                    {
                        i += 1;
                        if matches!(bytes[i], b'+' | b'-') {
                            i += 1;
                        }
                    } else if bytes[i].is_ascii_alphabetic() {
                        // Type suffixes (10u32) or CSS units (12px, 2rem)
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Number,
            });
            continue;
        }

        // 5. Identifiers, Keywords, Types, Functions
        let allow_dash_ident = matches!(
            lang,
            CodeLanguage::Css | CodeLanguage::Html | CodeLanguage::Shell
        );
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let preceded_by_html_tag = lang == CodeLanguage::Html
                && ((i > 0 && bytes[i - 1] == b'<')
                    || (i > 1 && bytes[i - 2] == b'<' && bytes[i - 1] == b'/'));
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (allow_dash_ident
                        && bytes[i] == b'-'
                        && i + 1 < len
                        && (bytes[i + 1].is_ascii_alphanumeric() || bytes[i + 1] == b'-')))
            {
                i += 1;
            }
            let word = &text[start..i];

            // Check if function call (lookahead for '(' skipping whitespace)
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let is_fn_call = j < len && bytes[j] == b'(';

            let kind = if preceded_by_html_tag {
                TokenKind::Keyword
            } else if is_builtin_type(word, lang) {
                TokenKind::Type
            } else if is_keyword(word, lang) {
                TokenKind::Keyword
            } else if is_pascal_case_type(word) {
                TokenKind::Type
            } else if is_fn_call {
                TokenKind::Function
            } else {
                TokenKind::Plain
            };

            tokens.push(HighlightToken {
                range: start..i,
                kind,
            });
            continue;
        }

        // 6. Operators and Punctuation
        let start = i;
        if matches!(
            b,
            b'{' | b'}' | b'(' | b')' | b'[' | b']' | b';' | b',' | b'<' | b'>'
        ) && (lang == CodeLanguage::Html
            || matches!(
                b,
                b'{' | b'}' | b'(' | b')' | b'[' | b']' | b';' | b','
            ))
        {
            i += 1;
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Punctuation,
            });
        } else {
            // Operator chars stop cleanly at comment starts, strings, punctuation, whitespace, or identifiers
            while i < len {
                let ch = bytes[i];
                if ch.is_ascii_whitespace()
                    || ch.is_ascii_alphanumeric()
                    || matches!(
                        ch,
                        b'_' | b'"' | b'\'' | b'`' | b'{' | b'}' | b'(' | b')' | b'[' | b']' | b';' | b','
                    )
                    || (i > start && starts_comment_at(bytes, i, lang))
                    || (lang == CodeLanguage::Html && matches!(ch, b'<' | b'>'))
                {
                    break;
                }
                if ch.is_ascii() {
                    i += 1;
                } else if let Some(u) = text[i..].chars().next() {
                    i += u.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(HighlightToken {
                range: start..i,
                kind: TokenKind::Operator,
            });
        }
    }

    tokens
}

fn is_keyword(word: &str, lang: CodeLanguage) -> bool {
    match lang {
        CodeLanguage::Rust => matches!(
            word,
            "as" | "break"
                | "const"
                | "continue"
                | "crate"
                | "else"
                | "enum"
                | "extern"
                | "false"
                | "fn"
                | "for"
                | "if"
                | "impl"
                | "in"
                | "let"
                | "loop"
                | "match"
                | "mod"
                | "move"
                | "mut"
                | "pub"
                | "ref"
                | "return"
                | "self"
                | "Self"
                | "static"
                | "struct"
                | "super"
                | "trait"
                | "true"
                | "type"
                | "unsafe"
                | "use"
                | "where"
                | "while"
                | "async"
                | "await"
                | "dyn"
        ),
        CodeLanguage::Python => matches!(
            word,
            "and" | "as"
                | "assert"
                | "async"
                | "await"
                | "break"
                | "class"
                | "continue"
                | "def"
                | "del"
                | "elif"
                | "else"
                | "except"
                | "finally"
                | "for"
                | "from"
                | "global"
                | "if"
                | "import"
                | "in"
                | "is"
                | "lambda"
                | "nonlocal"
                | "not"
                | "or"
                | "pass"
                | "raise"
                | "return"
                | "try"
                | "while"
                | "with"
                | "yield"
                | "True"
                | "False"
                | "None"
        ),
        CodeLanguage::Java | CodeLanguage::CSharp => matches!(
            word,
            "abstract"
                | "assert"
                | "boolean"
                | "break"
                | "byte"
                | "case"
                | "catch"
                | "char"
                | "class"
                | "const"
                | "continue"
                | "default"
                | "do"
                | "double"
                | "else"
                | "enum"
                | "extends"
                | "final"
                | "finally"
                | "float"
                | "for"
                | "goto"
                | "if"
                | "implements"
                | "import"
                | "instanceof"
                | "int"
                | "interface"
                | "long"
                | "native"
                | "new"
                | "package"
                | "private"
                | "protected"
                | "public"
                | "return"
                | "short"
                | "static"
                | "strictfp"
                | "super"
                | "switch"
                | "synchronized"
                | "this"
                | "throw"
                | "throws"
                | "transient"
                | "try"
                | "void"
                | "volatile"
                | "while"
                | "true"
                | "false"
                | "null"
                | "var"
                | "using"
                | "namespace"
                | "async"
                | "await"
        ),
        CodeLanguage::Cpp | CodeLanguage::C => matches!(
            word,
            "auto" | "break"
                | "case"
                | "char"
                | "const"
                | "continue"
                | "default"
                | "do"
                | "double"
                | "else"
                | "enum"
                | "extern"
                | "float"
                | "for"
                | "goto"
                | "if"
                | "inline"
                | "int"
                | "long"
                | "register"
                | "restrict"
                | "return"
                | "short"
                | "signed"
                | "sizeof"
                | "static"
                | "struct"
                | "switch"
                | "typedef"
                | "union"
                | "unsigned"
                | "void"
                | "volatile"
                | "while"
                | "class"
                | "namespace"
                | "new"
                | "delete"
                | "this"
                | "public"
                | "private"
                | "protected"
                | "template"
                | "typename"
                | "virtual"
                | "friend"
                | "constexpr"
                | "override"
                | "final"
                | "noexcept"
                | "nullptr"
                | "true"
                | "false"
        ),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript => matches!(
            word,
            "break" | "case"
                | "catch"
                | "class"
                | "const"
                | "continue"
                | "debugger"
                | "default"
                | "delete"
                | "do"
                | "else"
                | "export"
                | "extends"
                | "finally"
                | "for"
                | "function"
                | "if"
                | "import"
                | "in"
                | "instanceof"
                | "new"
                | "return"
                | "super"
                | "switch"
                | "this"
                | "throw"
                | "try"
                | "typeof"
                | "var"
                | "void"
                | "while"
                | "with"
                | "yield"
                | "let"
                | "static"
                | "async"
                | "await"
                | "null"
                | "true"
                | "false"
                | "undefined"
                | "interface"
                | "type"
                | "enum"
                | "declare"
                | "as"
                | "abstract"
                | "implements"
                | "keyof"
                | "infer"
                | "namespace"
                | "module"
                | "readonly"
                | "override"
                | "satisfies"
                | "is"
                | "asserts"
                | "private"
                | "protected"
                | "public"
        ),
        CodeLanguage::Shell => matches!(
            word,
            "if" | "then"
                | "else"
                | "elif"
                | "fi"
                | "for"
                | "while"
                | "until"
                | "do"
                | "done"
                | "case"
                | "esac"
                | "in"
                | "function"
                | "return"
                | "exit"
                | "export"
                | "local"
                | "readonly"
                | "unset"
                | "echo"
                | "printf"
                | "source"
                | "true"
                | "false"
        ),
        CodeLanguage::Html => matches!(
            word,
            "html" | "head"
                | "body"
                | "div"
                | "span"
                | "p"
                | "a"
                | "img"
                | "ul"
                | "ol"
                | "li"
                | "table"
                | "tr"
                | "td"
                | "th"
                | "script"
                | "style"
                | "link"
                | "meta"
                | "title"
                | "section"
                | "header"
                | "footer"
                | "main"
                | "nav"
                | "button"
                | "input"
                | "form"
        ),
        CodeLanguage::Css => matches!(
            word,
            "display"
                | "position"
                | "color"
                | "background"
                | "background-color"
                | "margin"
                | "padding"
                | "width"
                | "height"
                | "border"
                | "border-radius"
                | "flex"
                | "grid"
                | "font-size"
                | "font-weight"
                | "font-family"
                | "align-items"
                | "justify-content"
                | "gap"
                | "top"
                | "left"
                | "right"
                | "bottom"
                | "none"
                | "auto"
                | "inherit"
                | "important"
        ),
        CodeLanguage::Go => matches!(
            word,
            "break" | "default"
                | "func"
                | "interface"
                | "select"
                | "case"
                | "defer"
                | "go"
                | "map"
                | "struct"
                | "chan"
                | "else"
                | "goto"
                | "package"
                | "switch"
                | "const"
                | "fallthrough"
                | "if"
                | "range"
                | "type"
                | "continue"
                | "for"
                | "import"
                | "return"
                | "var"
                | "nil"
                | "true"
                | "false"
        ),
        CodeLanguage::Sql => [
            "SELECT", "FROM", "WHERE", "INSERT", "INTO", "UPDATE", "DELETE", "CREATE", "TABLE",
            "DROP", "ALTER", "JOIN", "LEFT", "RIGHT", "INNER", "OUTER", "ON", "GROUP", "BY",
            "ORDER", "HAVING", "LIMIT", "OFFSET", "AND", "OR", "NOT", "NULL", "AS", "IN", "IS",
            "LIKE", "BETWEEN", "UNION", "ALL", "DISTINCT", "VALUES", "SET",
        ]
        .iter()
        .any(|kw| word.eq_ignore_ascii_case(kw)),
        CodeLanguage::Php => matches!(
            word,
            "echo" | "print"
                | "function"
                | "class"
                | "public"
                | "private"
                | "protected"
                | "static"
                | "extends"
                | "implements"
                | "interface"
                | "trait"
                | "use"
                | "namespace"
                | "new"
                | "return"
                | "if"
                | "else"
                | "elseif"
                | "while"
                | "for"
                | "foreach"
                | "as"
                | "break"
                | "continue"
                | "switch"
                | "case"
                | "default"
                | "try"
                | "catch"
                | "finally"
                | "throw"
                | "const"
                | "var"
                | "global"
                | "include"
                | "require"
                | "include_once"
                | "require_once"
                | "null"
                | "true"
                | "false"
                | "match"
                | "fn"
                | "yield"
                | "abstract"
                | "final"
                | "readonly"
        ),
        CodeLanguage::Ruby => matches!(
            word,
            "def" | "end"
                | "class"
                | "module"
                | "if"
                | "elsif"
                | "else"
                | "unless"
                | "while"
                | "until"
                | "for"
                | "in"
                | "do"
                | "begin"
                | "rescue"
                | "ensure"
                | "raise"
                | "return"
                | "yield"
                | "self"
                | "super"
                | "nil"
                | "true"
                | "false"
                | "and"
                | "or"
                | "not"
                | "case"
                | "when"
                | "then"
                | "break"
                | "next"
                | "redo"
                | "retry"
                | "include"
                | "extend"
                | "require"
        ),
        CodeLanguage::Kotlin => matches!(
            word,
            "fun" | "val"
                | "var"
                | "class"
                | "interface"
                | "object"
                | "package"
                | "import"
                | "if"
                | "else"
                | "when"
                | "for"
                | "while"
                | "do"
                | "return"
                | "break"
                | "continue"
                | "this"
                | "super"
                | "is"
                | "in"
                | "as"
                | "null"
                | "true"
                | "false"
                | "private"
                | "protected"
                | "public"
                | "internal"
                | "open"
                | "override"
                | "abstract"
                | "final"
                | "data"
                | "sealed"
                | "enum"
                | "suspend"
                | "companion"
                | "init"
                | "typealias"
        ),
        CodeLanguage::Swift => matches!(
            word,
            "func" | "let"
                | "var"
                | "class"
                | "struct"
                | "enum"
                | "protocol"
                | "extension"
                | "import"
                | "if"
                | "else"
                | "guard"
                | "switch"
                | "case"
                | "default"
                | "for"
                | "in"
                | "while"
                | "repeat"
                | "return"
                | "break"
                | "continue"
                | "self"
                | "Self"
                | "super"
                | "nil"
                | "true"
                | "false"
                | "private"
                | "fileprivate"
                | "internal"
                | "public"
                | "open"
                | "mutating"
                | "override"
                | "init"
                | "deinit"
                | "async"
                | "await"
                | "throws"
                | "rethrows"
                | "try"
                | "catch"
                | "where"
                | "some"
                | "any"
        ),
        CodeLanguage::Dart => matches!(
            word,
            "void" | "var"
                | "final"
                | "const"
                | "class"
                | "enum"
                | "mixin"
                | "extension"
                | "import"
                | "export"
                | "library"
                | "part"
                | "if"
                | "else"
                | "switch"
                | "case"
                | "default"
                | "for"
                | "in"
                | "while"
                | "do"
                | "return"
                | "break"
                | "continue"
                | "this"
                | "super"
                | "null"
                | "true"
                | "false"
                | "new"
                | "is"
                | "as"
                | "async"
                | "await"
                | "yield"
                | "try"
                | "catch"
                | "finally"
                | "throw"
                | "abstract"
                | "extends"
                | "implements"
                | "with"
                | "static"
                | "get"
                | "set"
                | "late"
                | "required"
        ),
        CodeLanguage::Yaml | CodeLanguage::Toml => matches!(
            word,
            "true" | "false" | "null" | "yes" | "no" | "on" | "off"
        ),
        CodeLanguage::Lua => matches!(
            word,
            "and" | "break"
                | "do"
                | "else"
                | "elseif"
                | "end"
                | "false"
                | "for"
                | "function"
                | "goto"
                | "if"
                | "in"
                | "local"
                | "nil"
                | "not"
                | "or"
                | "repeat"
                | "return"
                | "then"
                | "true"
                | "until"
                | "while"
        ),
        CodeLanguage::R => matches!(
            word,
            "if" | "else"
                | "repeat"
                | "while"
                | "function"
                | "for"
                | "in"
                | "next"
                | "break"
                | "TRUE"
                | "FALSE"
                | "NULL"
                | "Inf"
                | "NaN"
                | "NA"
                | "library"
                | "require"
        ),
        CodeLanguage::Json => matches!(word, "true" | "false" | "null"),
        _ => matches!(
            word,
            "fn" | "function"
                | "def"
                | "class"
                | "struct"
                | "enum"
                | "impl"
                | "trait"
                | "pub"
                | "match"
                | "let"
                | "const"
                | "var"
                | "if"
                | "else"
                | "for"
                | "while"
                | "return"
                | "import"
                | "export"
                | "from"
                | "as"
                | "async"
                | "await"
                | "try"
                | "catch"
                | "throw"
                | "new"
                | "true"
                | "false"
                | "null"
                | "nil"
                | "none"
                | "None"
                | "True"
                | "False"
        ),
    }
}

fn is_builtin_type(word: &str, lang: CodeLanguage) -> bool {
    match lang {
        CodeLanguage::TypeScript => matches!(
            word,
            "string" | "number"
                | "boolean"
                | "symbol"
                | "bigint"
                | "object"
                | "any"
                | "unknown"
                | "never"
                | "void"
                | "Array"
                | "Record"
                | "Promise"
                | "Partial"
                | "Required"
                | "Readonly"
                | "Pick"
                | "Omit"
        ),
        CodeLanguage::Rust => matches!(
            word,
            "bool" | "char"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "i128"
                | "isize"
                | "u8"
                | "u16"
                | "u32"
                | "u64"
                | "u128"
                | "usize"
                | "f32"
                | "f64"
                | "str"
                | "String"
                | "Option"
                | "Result"
                | "Vec"
                | "Box"
                | "Rc"
                | "Arc"
        ),
        CodeLanguage::Python => matches!(
            word,
            "int" | "float" | "str" | "bool" | "list" | "dict" | "set" | "tuple" | "bytes" | "object"
        ),
        CodeLanguage::Java | CodeLanguage::CSharp => matches!(
            word,
            "int" | "float"
                | "double"
                | "char"
                | "byte"
                | "short"
                | "long"
                | "boolean"
                | "void"
                | "String"
                | "Integer"
                | "List"
                | "Map"
                | "Set"
                | "Object"
        ),
        CodeLanguage::Cpp | CodeLanguage::C => matches!(
            word,
            "int" | "float"
                | "double"
                | "char"
                | "bool"
                | "void"
                | "size_t"
                | "uint8_t"
                | "uint16_t"
                | "uint32_t"
                | "uint64_t"
                | "int8_t"
                | "int16_t"
                | "int32_t"
                | "int64_t"
                | "string"
                | "vector"
                | "map"
                | "unordered_map"
        ),
        CodeLanguage::Go => matches!(
            word,
            "bool" | "string"
                | "int"
                | "int8"
                | "int16"
                | "int32"
                | "int64"
                | "uint"
                | "uint8"
                | "uint16"
                | "uint32"
                | "uint64"
                | "uintptr"
                | "byte"
                | "rune"
                | "float32"
                | "float64"
                | "error"
        ),
        CodeLanguage::Php => matches!(
            word,
            "int" | "float" | "string" | "bool" | "array" | "object" | "callable" | "iterable" | "mixed" | "void"
        ),
        CodeLanguage::Kotlin => matches!(
            word,
            "Int" | "Long" | "Short" | "Byte" | "Double" | "Float" | "Boolean" | "Char" | "String" | "Array" | "List" | "Map" | "Set" | "Any" | "Unit"
        ),
        CodeLanguage::Swift => matches!(
            word,
            "Int" | "Double" | "Float" | "Bool" | "String" | "Character" | "Array" | "Dictionary" | "Set" | "Optional" | "Any"
        ),
        CodeLanguage::Dart => matches!(
            word,
            "int" | "double" | "num" | "bool" | "String" | "List" | "Map" | "Set" | "dynamic" | "Object" | "Future" | "Stream"
        ),
        CodeLanguage::R => matches!(
            word,
            "numeric" | "integer" | "character" | "logical" | "factor" | "list" | "vector" | "matrix" | "data.frame"
        ),
        _ => false,
    }
}

fn is_pascal_case_type(word: &str) -> bool {
    if word.len() < 2 {
        return false;
    }
    let first = word.chars().next().unwrap();
    first.is_ascii_uppercase() && word.chars().any(|c| c.is_ascii_lowercase())
}

fn token_style(kind: TokenKind, palette: &crate::theme::Palette) -> (gpui::Rgba, FontWeight) {
    match kind {
        TokenKind::Keyword => (palette.syntax_keyword, FontWeight::SEMIBOLD),
        TokenKind::Type => (palette.syntax_type, FontWeight::NORMAL),
        TokenKind::String => (palette.syntax_string, FontWeight::NORMAL),
        TokenKind::Number => (palette.syntax_number, FontWeight::NORMAL),
        TokenKind::Comment => (palette.syntax_comment, FontWeight::NORMAL),
        TokenKind::Function => (palette.syntax_function, FontWeight::NORMAL),
        TokenKind::Operator => (palette.syntax_operator, FontWeight::NORMAL),
        TokenKind::Punctuation => (palette.text_muted, FontWeight::NORMAL),
        TokenKind::Plain => (palette.text_main, FontWeight::NORMAL),
    }
}

fn push_highlighted_runs(
    text: &str,
    tokens: &[HighlightToken],
    palette: &crate::theme::Palette,
    base_font: &gpui::Font,
    runs: &mut Vec<TextRun>,
) {
    if tokens.is_empty() {
        if !text.is_empty() {
            runs.push(TextRun {
                len: text.len(),
                font: base_font.clone(),
                color: palette.text_main.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        return;
    }

    for token in tokens {
        if token.range.is_empty() {
            continue;
        }
        let (color, weight) = token_style(token.kind, palette);
        let mut font = base_font.clone();
        font.weight = weight;
        runs.push(TextRun {
            len: token.range.len(),
            font,
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
}

/// Converts syntax tokens for a line into GPUI `TextRun`s.
pub fn highlight_code_line_runs(
    text: &str,
    lang: CodeLanguage,
    palette: &crate::theme::Palette,
) -> Vec<TextRun> {
    if text.is_empty() {
        return Vec::new();
    }

    let tokens = tokenize_code_line(text, lang);
    let mut runs = Vec::with_capacity(tokens.len().max(1));
    push_highlighted_runs(text, &tokens, palette, &gpui::Font::default(), &mut runs);
    runs
}

/// Converts multi-line fenced code block content into syntax-highlighted GPUI `TextRun`s,
/// tracking multi-line `/* ... */` and `<!-- ... -->` block comments across newlines.
pub fn highlight_code_block_runs(
    text: &str,
    lang: CodeLanguage,
    palette: &crate::theme::Palette,
    base_font: &gpui::Font,
) -> Vec<TextRun> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut runs = Vec::new();
    let mut block_comment_close: Option<&'static str> = None;

    for chunk in text.split_inclusive('\n') {
        let (line, has_nl) = match chunk.strip_suffix('\n') {
            Some(l) => (l, true),
            None => (chunk, false),
        };

        if !line.is_empty() {
            let mut cursor = 0usize;
            if let Some(close_delim) = block_comment_close {
                if let Some(close_pos) = line.find(close_delim) {
                    let comment_end = close_pos + close_delim.len();
                    runs.push(TextRun {
                        len: comment_end,
                        font: base_font.clone(),
                        color: palette.syntax_comment.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    });
                    block_comment_close = None;
                    cursor = comment_end;
                } else {
                    runs.push(TextRun {
                        len: line.len(),
                        font: base_font.clone(),
                        color: palette.syntax_comment.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    });
                    cursor = line.len();
                }
            }

            if cursor < line.len() {
                let rest = &line[cursor..];
                let tokens = tokenize_code_line(rest, lang);
                if let Some(last) = tokens.last()
                    && last.kind == TokenKind::Comment
                {
                    let tail = &rest[last.range.clone()];
                    if supports_c_block_comment(lang)
                        && tail.starts_with("/*")
                        && !tail[2..].contains("*/")
                    {
                        block_comment_close = Some("*/");
                    } else if lang == CodeLanguage::Html
                        && tail.starts_with("<!--")
                        && !tail[4..].contains("-->")
                    {
                        block_comment_close = Some("-->");
                    }
                }
                push_highlighted_runs(rest, &tokens, palette, base_font, &mut runs);
            }
        }

        if has_nl {
            runs.push(TextRun {
                len: 1,
                font: base_font.clone(),
                color: palette.text_main.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
    }

    runs
}
