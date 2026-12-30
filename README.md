# Rust PDF

A fast, lightweight Windows PDF and study app built in Rust. Got tired of Adobe eating 2GB of RAM just to open a 3-page lecture PDF lol so I made my own.

![Rust PDF](docs/screenshots/rust-pdf-studio.png)

## Download

Grab `RustPDF-Setup-6.2.1-x64.exe` from the [Releases](https://github.com/radz1020/rust-pdf/releases/latest) page and run it. No admin prompt needed, and future updates install right inside the app.

## What it does

- Opens PDF, PPTX, ODP, DOCX, Markdown, and TXT files in tabs without lagging
- Built-in translator with proper Arabic RTL support (plus optional Gemini/OpenAI/Groq/Ollama modes so translations dont sound like broken word salad lol)
- 33 real neural accent voices to read original or translated text out loud (Saudi, Egyptian, Emirati, British, American, Indian, etc.)
- Click anywhere on a page to record and pin voice notes
- Pro pen tools (ballpoint, fountain, marker, highlighter, pencil) with color, width, and opacity sliders
- Student tools: active recall study tape, flashcards with Anki export, per-PDF notes, multi-PDF folder search, citations, dictionary lookup, and Pomodoro timer
- Editing & signing: signatures, text edits, paste images (`Ctrl+V`), QR stamps, redaction, merge/split/reorder, compression, Windows OCR, and table to CSV export
- Dark themes, night mode, middle-mouse autoscroll, presenter slideshow mode (`F5`), and Zen mode (`F9`)

## Quick shortcuts

- `Ctrl+K` command palette
- `Ctrl+O` / `Ctrl+N` open file / new notebook
- `A` annotate & pen dock
- `F9` zen mode, `F5` slideshow
- `Hold Z` magnifier loupe

## Build from source

Requires Rust (Windows x64) and optionally Inno Setup 7 for the installer.

```powershell
cargo build --release
.\scripts\sign-and-release.ps1
```

See [CHANGELOG.md](CHANGELOG.md) for past updates. Licensed under [MIT](LICENSE) | [Code Signing & Privacy Policy](CODE_SIGNING_POLICY.md).
