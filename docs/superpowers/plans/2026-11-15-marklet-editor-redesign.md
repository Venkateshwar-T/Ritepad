# Marklet Minimalist UI & Hybrid Live Markdown Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Transform Marklet from an append-only raw text view into a modern, minimalist, Typora-style hybrid live Markdown editor with precise cursor navigation, rich formatting, and warm monochrome editorial UI.

**Architecture:** A pure-Rust line buffer (`src/buffer.rs`) manages document state and cursor navigation independently of GPUI. An enhanced parser (`src/parser.rs`) categorizes CommonMark blocks and inline spans. A minimalist theme module (`src/theme.rs`) specifies warm monochrome palettes and metrics. The main GPUI app (`src/main.rs`) drives the event loop, keyboard/mouse input, top bar chrome, active-line syntax reveal with precision caret, and inactive rich block rendering.

**Tech Stack:** Rust (2021 edition), GPUI 0.2.2, pulldown-cmark 0.13, rfd 0.17, genpdf 0.2.

**Spec:** `docs/superpowers/specs/2026-11-15-marklet-editor-redesign.md`

## Global Constraints
- Tech stack remains Rust + GPUI (`gpui = "0.2.2"`).
- Zero `unwrap()` or `expect()` in runtime code; use `Option` or `anyhow::Result`.
- All cursor boundary operations must be clamped safely without panicking.
- Design strictly enforces Minimalist Editorial UI protocol (warm monochrome `#FBFBFA` / `#121214`, 1px borders, no generic heavy drop shadows, no emojis).

## Review Focus
1. **Empty line / empty document navigation**: Arrow keys or backspace on line 0 column 0 must be no-ops, not index out of bounds.
2. **Cursor column clamping across varying line lengths**: Moving from a long line to a short line clamps `cursor_col` safely to `line.len()`.
3. **Smart Enter on empty list marker**: Pressing Enter on `- [ ] ` (with no text) clears the list marker instead of creating an infinite series of empty checkboxes.
4. **UTF-8 multi-byte characters**: Insertion, deletion, and cursor navigation must treat multi-byte characters (or `char` indices) properly without slicing inside UTF-8 code point boundaries.
5. **Interactive Task Checkbox Toggling**: Clicking a checkbox in rich mode directly mutates `- [ ] ` to `- [x] ` or vice versa in the underlying buffer at that line.

---

### Task 1: Buffer Core & Cursor Navigation Engine (`src/buffer.rs`)

**Files:**
- Create: `src/buffer.rs`
- Modify: `src/main.rs` (add `mod buffer;`)

**Interfaces:**
- Consumes: Standard Rust library (`std::cmp`, `std::fmt`)
- Produces: `EditorBuffer` with:
  - `pub fn new(initial_text: &str) -> Self`
  - `pub fn insert_char(&mut self, c: char)`
  - `pub fn insert_str(&mut self, s: &str)`
  - `pub fn backspace(&mut self)`
  - `pub fn delete(&mut self)`
  - `pub fn new_line(&mut self)`
  - `pub fn move_left(&mut self)`
  - `pub fn move_right(&mut self)`
  - `pub fn move_up(&mut self)`
  - `pub fn move_down(&mut self)`
  - `pub fn move_home(&mut self)`
  - `pub fn move_end(&mut self)`
  - `pub fn set_cursor(&mut self, row: usize, col: usize)`
  - `pub fn toggle_task(&mut self, row: usize)`
  - `pub fn word_count(&self) -> usize`
  - `pub fn char_count(&self) -> usize`
  - `pub fn to_string(&self) -> String`

- [ ] **Step 1: Write comprehensive unit tests for `EditorBuffer`**
  - Test insertion of characters and strings.
  - Test backspace at start of line joining with previous line.
  - Test delete at end of line joining with next line.
  - Test smart enter list continuation (bullets `- `, task `- [ ] `, blockquote `> `).
  - Test smart enter clearing empty list marker.
  - Test cursor navigation boundaries and clamping.
  - Test toggle task list check state.

- [ ] **Step 2: Run test to verify it fails**
  - Run `cargo test buffer::tests` -> FAIL ("cannot find module `buffer`")

- [ ] **Step 3: Implement `EditorBuffer` in `src/buffer.rs`**
  - Implement struct with `lines: Vec<String>`, `cursor_row: usize`, `cursor_col: usize`, `preferred_col: usize`.
  - Implement all navigation and editing methods using char-boundary safe string slicing.
  - Expose `mod buffer;` in `src/main.rs`.

- [ ] **Step 4: Run test to verify it passes**
  - Run `cargo test buffer::tests` -> PASS

---

### Task 2: Markdown Tokenizer & Span Parser Enhancements (`src/parser.rs`)

**Files:**
- Modify: `src/parser.rs`

**Interfaces:**
- Consumes: `&str` lines
- Produces:
  - `InlineSpan`: `Plain(String)`, `Bold(String)`, `Italic(String)`, `Code(String)`, `Strikethrough(String)`
  - `BlockKind`: `Heading(u8, Vec<InlineSpan>)`, `Blockquote(Vec<InlineSpan>)`, `TaskList(bool, Vec<InlineSpan>)`, `BulletList(Vec<InlineSpan>)`, `NumberedList(usize, Vec<InlineSpan>)`, `CodeFenceStart(String)`, `CodeLine(String)`, `CodeFenceEnd`, `HorizontalRule`, `Paragraph(Vec<InlineSpan>)`
  - `parse_blocks(raw: &str) -> Vec<(usize, BlockKind)>`
  - `parse_inline_spans(line: &str) -> Vec<InlineSpan>`

- [ ] **Step 1: Write failing unit tests for extended blocks & spans in `src/parser.rs`**
  - Test headings H1-H6 `# ` to `###### `.
  - Test task list items `- [ ] ` (false) and `- [x] ` (true).
  - Test bullet lists `- ` and `* `.
  - Test numbered lists `1. `.
  - Test horizontal rules `---`.
  - Test inline bold `**text**`, italic `*text*`, code `` `text` ``, and strikethrough `~~text~~`.

- [ ] **Step 2: Run test to verify it fails**
  - Run `cargo test parser::tests` -> FAIL

- [ ] **Step 3: Implement tokenizer & parser improvements in `src/parser.rs`**
  - Update `BlockKind` and `InlineSpan` enums.
  - Update `parse_blocks` and `parse_inline_spans` to parse all constructs cleanly.

- [ ] **Step 4: Run test to verify it passes**
  - Run `cargo test parser::tests` -> PASS

---

### Task 3: Minimalist Editorial Theme & Palette (`src/theme.rs`)

**Files:**
- Create: `src/theme.rs`
- Modify: `src/main.rs` (add `mod theme;`)

**Interfaces:**
- Consumes: `gpui::{rgb, rgba, Rgba}`
- Produces:
  - `pub enum ThemeMode { Dark, Light }`
  - `pub struct Palette` with `bg_canvas`, `bg_surface`, `bg_toolbar`, `bg_code`, `text_main`, `text_muted`, `text_code`, `border`, `accent`, `selection`, `caret`.
  - `impl ThemeMode { pub fn palette(&self) -> Palette }`

- [ ] **Step 1: Write unit test for palette color definitions**
  - Verify dark and light palette properties return valid RGBA colors.

- [ ] **Step 2: Implement `src/theme.rs`**
  - Define warm bone `#FBFBFA` / `#FFFFFF` for Light theme and warm obsidian `#121214` / `#18181C` for Dark theme.
  - Add border constants, typography sizes, and pill button styles.
  - Expose `mod theme;` in `src/main.rs`.

- [ ] **Step 3: Run cargo check to verify compilation**
  - Run `cargo test theme::tests` -> PASS

---

### Task 4: In-Place Live Preview & Editor UI Rendering (`src/main.rs`)

**Files:**
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `buffer::EditorBuffer`, `parser::{parse_blocks, BlockKind, InlineSpan}`, `theme::{ThemeMode, Palette}`
- Produces: Complete working GPUI App with:
  - `handle_key_down`: Full keyboard navigation (Arrows, Backspace, Delete, Enter, Home, End, Tab, typing).
  - `render_direct_blocks`:
    - If `line_idx == cursor_row`: renders active editable line with revealed syntax and precision caret `|` at `cursor_col`.
    - If `line_idx != cursor_row`: renders styled rich block.
    - Checkbox click listener toggling `buffer.toggle_task(line_idx)`.
    - Block click listener moving cursor to line.
  - Top Bar: 38px sleek bar with brand mark, document name, segmented mode switcher (`Live`, `Source`, `Split`), theme toggle, file and export triggers.
  - Floating popovers for File and Export actions.
  - Status Bar: 26px bar with word/char count and cursor line/column.

- [ ] **Step 1: Refactor `NotepadApp` state**
  - Replace `raw_text: String` with `buffer: EditorBuffer`.
  - Wire `handle_key_down` to dispatch all keys to `self.buffer`.
  - Add Ctrl+N (New), Ctrl+O (Open), Ctrl+S (Save) shortcuts.

- [ ] **Step 2: Implement Active-Line Syntax Reveal & Caret in `render_direct_blocks`**
  - For active line: split text at `cursor_col`, insert styled caret divider or pill caret, and render with monospace/subtle syntax styling.
  - For inactive lines: render rich headings, quotes, bullets, code blocks, task checkboxes.

- [ ] **Step 3: Implement Minimalist Window Chrome & Popovers**
  - Slim 38px top bar with segmented pill switcher.
  - Centered document sheet (`max-w-3xl`) with generous macro-whitespace.
  - Non-intrusive floating popover dropdowns for File/Export.
  - 26px status bar showing word count, char count, Ln/Col.

- [ ] **Step 4: Verify with `cargo test` and `cargo check`**
  - Run `cargo check` and `cargo test` -> PASS

---

### Task 5: End-to-End Verification & Walkthrough

- [ ] **Step 1: Run full test suite**
  - Run `cargo test` -> all tests pass.

- [ ] **Step 2: Run clippy lints**
  - Run `cargo clippy -- -D warnings` -> clean.

- [ ] **Step 3: Launch and test app interactively**
  - Run `cargo run` and verify:
    - Typing in Live Preview mode reveals active line with cursor.
    - Arrow keys move cursor smoothly.
    - Clicking other blocks folds the active line into rich formatted markdown and opens clicked block.
    - Task list `- [ ] ` checkbox can be clicked to toggle check mark.
    - Light / Dark theme toggle works instantly.
    - Source and Split modes render correctly.
