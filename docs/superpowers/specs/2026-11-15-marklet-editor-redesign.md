# Architectural Specification: Marklet Minimalist UI & Hybrid Live Markdown Editor

**Date**: 2026-11-15  
**Project**: Marklet (`md-notepad`)  
**Technology Stack**: Rust, GPUI (`gpui = "0.2.2"`), `pulldown-cmark`, `rfd`, `genpdf`  
**Design Reference**: Minimalist Editorial UI Protocol, Typora/Obsidian Live Preview Interaction Model  

---

## 1. Executive Summary & Goals

Marklet is an ultra-lightweight desktop Markdown application built with Rust and GPUI. The objective of this redesign is twofold:
1. **Hybrid Live Markdown Editing ("Typora Style")**: Transform the current append-only string view into a true, interactive in-place markdown editor. Inactive blocks render as formatted elements (headings, blockquotes, task lists, code fences, inline styling), while the active line containing the cursor smoothly reveals its markdown tokens and displays an accurate caret for seamless in-place editing.
2. **Minimalist Editorial UI**: Re-architect the window chrome, typography, spacing, and theming following warm monochrome principles (off-white / warm obsidian, refined borders, uncluttered top bar with segmented mode pills, floating menus, and live word/character statistics).

---

## 2. Architecture & Module Decomposition

The application is decomposed into decoupled, independently testable units following Apollo GraphQL Rust best practices:

```
src/
├── buffer.rs      # Pure data structure: line buffer, cursor coordinates, editing operations, undo/navigation
├── parser.rs      # Markdown block & span tokenization, prefix extraction, inline styling
├── theme.rs       # Warm monochrome palette, typography scale, styling definitions
├── main.rs        # GPUI Application, window setup, view state, keyboard/mouse event dispatch, rendering
```

### 2.1 Module: `buffer.rs` (Editor Buffer Core)
The buffer manages document content and cursor state without any GPUI dependencies, allowing complete unit testing.

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorBuffer {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub preferred_col: usize,
}
```

#### Core Capabilities:
- **Character Insertion**: `insert_char(&mut self, c: char)` and `insert_str(&mut self, s: &str)` at `(cursor_row, cursor_col)`.
- **Backspace**:
  - If `cursor_col > 0`: removes the character immediately preceding the cursor.
  - If `cursor_col == 0` and `cursor_row > 0`: joins the current line into `cursor_row - 1`, setting cursor at the junction point.
- **Delete**:
  - If `cursor_col < line.len()`: removes the character at the cursor.
  - If `cursor_col == line.len()` and `cursor_row + 1 < lines.len()`: merges line `cursor_row + 1` into the current line.
- **Smart Enter (`new_line`)**:
  - Splits current line at `cursor_col`.
  - Detects list/quote prefixes:
    - Task list `- [ ] ` or `- [x] `: continues with `- [ ] ` unless line is empty of content (in which case it clears the marker).
    - Bullet list `- ` or `* `: continues with bullet marker unless empty.
    - Numbered list `N. `: continues with `N+1. ` unless empty.
    - Blockquote `> `: continues with `> ` unless empty.
- **Cursor Navigation**:
  - `move_left(&mut self)` and `move_right(&mut self)` with cross-line wrapping.
  - `move_up(&mut self)` and `move_down(&mut self)` preserving `preferred_col`.
  - `move_home(&mut self)` and `move_end(&mut self)`.
  - `set_cursor(&mut self, row: usize, col: usize)` clamped safely to bounds.
- **Metrics**: `word_count(&self) -> usize`, `char_count(&self) -> usize`, `to_string(&self) -> String`.

---

### 2.2 Module: `parser.rs` (Markdown Tokenizer & Inline Parser)

Expands block parsing to standard CommonMark constructs:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    Code(String),
    Strikethrough(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8, Vec<InlineSpan>),
    Blockquote(Vec<InlineSpan>),
    TaskList(bool, Vec<InlineSpan>), // checked: bool
    BulletList(Vec<InlineSpan>),
    NumberedList(usize, Vec<InlineSpan>),
    CodeFenceStart(String),
    CodeLine(String),
    CodeFenceEnd,
    HorizontalRule,
    Paragraph(Vec<InlineSpan>),
}
```

#### In-Place Parsing Rules:
- Headings: `# ` through `###### ` (levels 1-6).
- Task items: `- [ ] ` (unchecked) and `- [x] ` or `- [X] ` (checked).
- Bullets: `- ` or `* `.
- Numbered: `1. `, `2. `, etc.
- Blockquotes: `> ` prefix.
- Horizontal rules: `---` or `***`.
- Code fences: ```` ```lang ```` to ```` ``` ````.
- Inline spans: `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`.

---

### 2.3 Module: `theme.rs` (Minimalist UI Palette & Constants)

Adheres strictly to the Minimalist Editorial protocol:
- **Palette**:
  - Light:
    - Canvas Background: `rgb(0xfbfbfa)` (Warm bone off-white)
    - Editor Surface: `rgb(0xffffff)` (Pure sheet white)
    - Border / Divider: `rgba(0, 0, 0, 0.08)` (`#00000014`)
    - Text Primary: `rgb(0x1a1a1a)` (Off-black charcoal)
    - Text Muted: `rgb(0x787774)` (Editorial gray)
    - Code / Badge: `rgb(0xf4f4f2)` with text `rgb(0x0f766e)`
    - Accent: `rgb(0x111111)`
  - Dark:
    - Canvas Background: `rgb(0x121214)` (Warm obsidian)
    - Editor Surface: `rgb(0x18181c)` (Graphite sheet)
    - Border / Divider: `rgba(255, 255, 255, 0.08)`
    - Text Primary: `rgb(0xededed)` (Off-white)
    - Text Muted: `rgb(0x8e8d96)`
    - Code / Badge: `rgb(0x222226)` with text `rgb(0x38bdf8)`
    - Accent: `rgb(0xf4f4f5)`
- **Typography**:
  - H1: 26px font bold, tracking tight.
  - H2: 21px font bold.
  - H3: 18px font semibold.
  - Body: 15px font normal, line-height 1.6.
  - Monospace: 13.5px font for code blocks & inline tokens.

---

### 2.4 Module: `main.rs` (UI Layout & Interaction Engine)

#### Layout Structure:
1. **App Shell**: Full window container with theme background.
2. **Top Bar (38px height)**:
   - Left: Brand mark `Marklet` with subtle version / document title (`untitled.md`).
   - Center: Segmented pill mode switcher: `[ Live Preview | Source | Split ]`.
   - Right: Quick theme toggle (`Dark` / `Light`), File menu trigger, Export trigger.
3. **Floating Popover Layer**:
   - File actions (`New`, `Open...`, `Save...`) and Export actions (`HTML`, `PDF`) open as clean floating panels anchored below the toolbar rather than shoving down the editor.
4. **Editor Canvas**:
   - Centered document container (`max-width: 760px`, horizontal auto-margins, vertical padding).
   - In `EditorMode::Live`:
     - Renders blocks sequentially.
     - For `line_idx == cursor_row`: renders the active line in syntax-revealed mode with an explicit caret element `|` at `cursor_col`.
     - For `line_idx != cursor_row`: renders the formatted block.
     - Clicking on any block triggers `cx.listener` to move `cursor_row` to that line.
     - Clicking on a task list checkbox toggles `[ ]` <-> `[x]` directly in the buffer!
   - In `EditorMode::Source`:
     - Monospace clean text view with line numbers and cursor caret.
   - In `EditorMode::Split`:
     - Left pane: Source editor with caret.
     - Right pane: Full rich rendered document.
5. **Status Bar (26px height)**:
   - Subtle bottom bar showing:
     - Word count & character count.
     - Current line & column position: `Ln 1, Col 4`.
     - File format indicator: `Markdown (UTF-8)`.

---

## 3. Rust Idioms & Quality Standards (Apollo Handbook)

1. **Borrowing & Ownership**:
   - Use `&str` and slices for parser inspections; avoid allocating intermediate `String`s where slices suffice.
   - Buffer mutations modify lines in-place without rebuilding unaffected rows.
2. **Error Handling**:
   - File operations (I/O) use `anyhow::Result` with contextual messages; no `unwrap()` in user interactions.
3. **Zero Panics**:
   - All cursor boundary checks use safe clamping (`cursor_col.min(line.len())`).
4. **Unit Testing**:
   - Comprehensive unit test suite covering buffer operations: insertion, backspace merging, line splitting, list continuation, and cursor movement.

---

## 4. Verification & Validation Plan

- **Automated Tests**:
  - `cargo test` verifying buffer editing invariants and markdown block/span parsing.
- **Interactive Verification**:
  - Launch app (`cargo run`) and test:
    - Typing headings (`# Title`) and verifying in-place syntax reveal on active line and rich H1 on inactive lines.
    - Blockquote (`> Quote`) with left vertical accent bar.
    - Task list (`- [ ] task`) with interactive checkbox toggle.
    - Code fences (```` ```rust ````) with language tag.
    - Arrow key navigation, Backspace, Enter, Delete, Home, End.
    - Light / Dark theme switching.
    - Mode switching between Live, Source, and Split.
