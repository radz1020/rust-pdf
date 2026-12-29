# Rust PDF

**Ultra-fast, lightweight native Windows PDF, Presentation, Bilingual Translator & Student Study Studio — built in Rust.**

[![Version](https://img.shields.io/badge/version-6.2.0-ea580c?style=flat-square)](https://github.com/radz1020/rust-pdf/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078d4?style=flat-square)](https://github.com/radz1020/rust-pdf/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20PDFium%20%2B%20egui-000000?style=flat-square)](https://www.rust-lang.org/)

> **Rust PDF** combines Chromium's **PDFium** rendering engine with a native GPU-accelerated **Rust + egui** interface into a compact ~10 MB Windows installer — zero Electron, zero Chromium browser bloat, instant cold startup, and everything students and power users actually ask for in one cohesive studio.

---

## Download & Install (Windows x64)

1. Download **`RustPDF-Setup-6.2.0-x64.exe`** from the [**Latest Release**](https://github.com/radz1020/rust-pdf/releases/latest).
2. Run the installer (per-user install — no admin privileges required).
3. Future updates install **directly inside Rust PDF** with automatic restart (`Updates` in the top bar).

---

## Highlights & Features

### Studio Reading & Multi-Format Viewer
- **Multi-format native support:** Opens **PDF**, **PowerPoint (`.pptx`)**, **OpenDocument Presentations (`.odp`)**, **Word (`.docx`)**, **Markdown (`.md`)**, and **Plain Text (`.txt`)** seamlessly in tabbed workspaces.
- **Ultra-crisp GPU rendering** powered by PDFium with Continuous Scroll, Single Page, 2-Page Spread, and Book Cover views.
- **Windows-native Middle-Mouse Autoscroll** (middle-click tap with live compass anchor + middle-drag pan) plus Hand-tool pan and Vim navigation keys.
- **Smart Hue-Preserving Night Mode**, Sepia / Paper themes, and **multiple studio themes** (including *Rust Forge* and dark/light palettes).
- **Focus Tools:** Distraction-free **Zen Mode (`F9`)**, **Focus Reading Ruler**, **Hold `Z` Magnifier Loupe**, **Reflow Text Reader**, **Pin Page Portal**, **Presenter Slideshow Mode (`F5`)** with laser pointer & slide pen, and **Live Auto-Reload** when external tools (like LaTeX) rebuild a PDF.

### Student Study Studio
- **Unified Right Study Dock (`Translate | Notes | Cards | Define`)** and slim Left Activity Rail (`Pg | TOC | Note | Mark | Find | Lib`).
- **Active Recall Study Tape:** Cover formulas, terms, or answers on any PDF page and click to peek during exam prep.
- **Flashcard Studio + Anki Export:** Create cards straight from highlighted text, review with spaced-repetition boxes, and export directly to Anki (`.tsv`).
- **Per-PDF Cornell / Markdown Scratchpad** with crash-safe auto-save and Markdown export of all highlights & notes.
- **Course-Folder Multi-PDF Search:** Search across an entire folder of lecture slides and textbooks in one click.
- **Smart Inline Citation Hover & Generator:** Hover `[12]` references inline and copy formatted **APA 7, MLA 9, IEEE, Chicago, or BibTeX** citations.
- **Instant Academic Dictionary & Wikipedia Lookup**, **Custom Highlight Color Legend**, **Blank / Lined / Dotted / Grid Notebook Creator (`Ctrl+N`)**, and built-in **Pomodoro Study Timer**.

### Bilingual Translator & Native Arabic RTL Engine
- **Built-in Translator** with automatic PDF line-break sentence reflow & de-hyphenation (so translations are natural sentences instead of broken line-by-line literal fragments).
- **Optional AI Translation Modes** (Gemini, OpenAI, Groq, or local Ollama) with **Academic / Medical**, **Natural**, and **Explain** styles.
- **True Arabic RTL Shaping & Word Ordering** — renders Arabic translations cleanly right-to-left while keeping inline English terms and numbers left-to-right.

### 33 Real Neural Accent Voices & Pinned Voice Notes
- **33 Genuine Microsoft Neural Human Voice Actors** — every accent has its own distinct human voice and regional name:
  - **Arabic Accents:** Salman (Saudi Male), Reem (Saudi Female), Nour (Egyptian), Hamdan (Emirati UAE), Fahed (Kuwaiti), Taim (Jordanian), Rami (Lebanese), Omar (Libyan), Jamal (Moroccan).
  - **English Accents:** Liam & Sophia (US), Oliver & Emma (UK), Rajesh & Priya (Indian), Jack (Australian), Connor (Irish), Chidi (Nigerian), Thabo (South African).
  - **World Languages:** Spanish (Spain & Mexico), French (France & Canada), German, Turkish, Italian, Brazilian Portuguese, Russian, Hindi, Urdu, Japanese, Korean, Mandarin Chinese, plus offline Windows SAPI fallbacks.
- **Read Translated & Untranslated Text** with separate voice assignments + customizable **Default Voice**.
- **Pinned Microphone Voice Notes:** Click anywhere on a PDF page to record a voice explanation and pin a clickable playback badge (`> 0:14`) right onto your notes.

### Pro Pen Studio, PDF Editing & Power Tools
- **Pro Pen Studio:** 5 distinct ink engines (**Ballpoint**, **Fountain Calligraphy Nib**, **Marker**, **Highlighter Pen**, **Pencil**), 10 color swatches + custom RGB wheel, live **Width (1–28 pt)** preview, and **Opacity (10–100%)** control.
- **Full PDF Editing & Signing:** Drawn & typed **Signature Studio**, text editing/stamps, **Paste Images (`Ctrl+V`)**, **QR Code Vector Stamps**, **True Redaction** (+ Regex Search → 1-Click *Redact All*), merge/split/extract/reorder pages, **N-Up & Booklet Maker**, crop margins, watermarks, headers/footers, password encryption, flattening, metadata stripping, and compression.
- **Power Utilities:** Built-in **Windows 10/11 WinRT OCR**, **Table → CSV / Excel Extractor**, **Blueprint Distance Measure**, **Visual PDF Diff**, **Batch Studio**, **Extract Embedded Images**, **Font & Link Audit**, **Named Workspaces**, and **Command Palette (`Ctrl+K`)**.

### Direct In-App Auto-Updater
- Built-in **Software Updates** window checks for new releases automatically, downloads with a live progress bar, verifies SHA-256 integrity behind the scenes, and silently updates & restarts Rust PDF in ~2 seconds while preserving your open tabs and settings.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Open Command Palette |
| `Ctrl+O` / `Ctrl+N` | Open Document / Create Study Notebook PDF |
| `Ctrl+S` / `Ctrl+P` | Save Edits / Native Windows Print |
| `A` | Toggle Floating Annotate & Pro Pen Dock |
| `F9` / `F5` | Zen Mode / Presenter Slideshow Mode |
| `Hold Z` | Magnifier Loupe |
| `Middle-Click Tap` | Toggle Smooth Autoscroll |
| `Ctrl+V` | Paste Image from Clipboard onto Page |

---

## Building from Source (Windows)

**Prerequisites:** Rust (stable, x64 Windows) and [Inno Setup 7](https://jrsoftware.org/isinfo.php) (optional, for packaging the installer).

```powershell
# Run in debug mode
cargo run

# Build optimized release binary
cargo build --release

# Build, optionally Authenticode-sign, package installer, and generate SHA256SUMS.txt
.\scripts\sign-and-release.ps1
```

See [CHANGELOG.md](CHANGELOG.md) for the complete version history from v1.0.0 to v6.2.0.
