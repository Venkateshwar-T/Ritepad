# Ritepad

A fast, lightweight, cross-platform desktop editor for **Markdown**, **JSON**, **Plain Text**, and **code** built with **Rust** and **GPUI**.

---

## Features

- **Three Markdown Editing Modes:** Switch cleanly between **Rendered** (live block-level preview), **Source** (syntax-highlighted Markdown with fence awareness), and synced **Split** view.
- **Rich CommonMark + GFM + Extensions:** Headings (`H1`–`H6`), nested bullet/numbered/task lists with clickable checkboxes and `Tab`/`Shift+Tab` indentation, nested blockquotes (`> > >`) with quoted lists and quoted code blocks, continuation paragraphs, GFM tables with interactive cell navigation and alignment, inline & reference links, autolinks, local/remote images, safe semantic HTML blocks & inline HTML, backslash escapes & HTML entities, and interactive footnotes (`[^id]` with `Ctrl+Click` jump).
- **JSON & 23 Code Languages:** Live JSON validation, foldable `{}`/`[]` regions, JSONPath inspection, pretty-format (`Ctrl+Shift+F`), minify, and fast streaming syntax highlighting across Rust, Python, TypeScript/JavaScript, Go, C/C++, Java, HTML, CSS, SQL, and more.
- **Minimal Multi-Tab Workspace:** Light/Dark themes, always-on-top window pin, Find & Replace (`Ctrl+F` / `Ctrl+H` with case, whole-word, and regex toggles), and built-in silent auto-updates.

---

## Installation

Download the latest package for your OS from [Releases](https://github.com/Venkateshwar-T/Ritepad/releases):

- **Windows (`x86_64`):** Run **`Ritepad-windows-x86_64-Setup.exe`** (per-user install into `%LOCALAPPDATA%\Ritepad`, no admin prompt required).
- **macOS (`Apple Silicon & Intel Universal`):** Open **`Ritepad-macos-universal.dmg`** and drag **Ritepad.app** into **Applications**.
- **Linux (`x86_64`):** Install **`Ritepad-linux-x86_64.deb`** (`sudo apt install ./Ritepad-linux-x86_64.deb`) or extract **`Ritepad-linux-x86_64.tar.gz`**.

Verify integrity with the release `SHA256SUMS.txt`.

---

## Building from Source

### Prerequisites
- **Rust** (stable, edition 2024)
- **Windows:** Visual Studio Build Tools (MSVC toolchain)
- **macOS:** Xcode Command Line Tools
- **Linux (Debian/Ubuntu):**
  ```bash
  sudo apt-get install -y pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
    libwayland-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libfontconfig1-dev libfreetype6-dev libssl-dev libvulkan-dev
  ```

### Build & Run
```bash
cargo build --release --locked --bin Ritepad
```

---

## License

Licensed under the [MIT License](LICENSE).
