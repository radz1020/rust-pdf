# Rust PDF

**A crazy fast Windows PDF, Slides, Translator & Study app built in Rust — because why is Adobe eating 2 GB of RAM just to open a 3-page lecture PDF LOL** 😭

[![Version](https://img.shields.io/badge/v6.2.0-live-ea580c?style=flat-square)](https://github.com/radz1020/rust-pdf/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-x64-0078d4?style=flat-square)](https://github.com/radz1020/rust-pdf/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-10b981?style=flat-square)](LICENSE)
[![Built in Rust](https://img.shields.io/badge/Rust%20%2B%20PDFium%20%2B%20egui-zero%20bloat-18181b?style=flat-square)](https://www.rust-lang.org/)

![Rust PDF Studio Preview](docs/screenshots/rust-pdf-studio.png)

No cap, most PDF apps either charge you a subscription just to highlight a sentence, freeze when you open a 400-page textbook, or look like Windows 98 💀. So we built **Rust PDF** — a native ~10 MB Windows app powered by **Rust + PDFium + egui** that opens instantly, looks clean af, and actually has all the stuff students and normal humans wish PDF apps came with.

---

## Grab It (Windows x64)

1. Download **`RustPDF-Setup-6.2.0-x64.exe`** from [**Latest Release**](https://github.com/radz1020/rust-pdf/releases/latest).
2. Run it (no admin popups, takes like 2 seconds fr).
3. Whenever a new version drops, just hit **`Updates`** in the top bar — it downloads and restarts straight inside the app, zero browser tabs needed.

---

## What It Actually Does (It Kinda Cooks ngl)

### Reading & Slides Without the Lag
- **Opens way more than PDFs:** Drag & drop **PDF**, **PowerPoint (`.pptx`)**, **`.odp`**, **Word (`.docx`)**, **Markdown (`.md`)**, and **`.txt`** right into tabs.
- **Middle-mouse tap autoscroll** (just like Chrome/Edge, with the little compass icon + middle-drag pan) plus Vim keys if you're built like that.
- **Multiple themes & Night Mode that doesn't fry your eyes at 3 AM** — Dracula, Rust Forge, Sepia, Smart Hue-Preserving Dark Mode, the whole vibe.
- **Focus tools:** **Zen Mode (`F9`)** to hide all clutter, **Focus Reading Ruler**, **Hold `Z` Magnifier Loupe**, **Reflow Text Mode**, **Pin Page Portal**, **Presenter Slideshow (`F5`)** with a laser pointer, and **Auto-Reload** when your LaTeX compiler updates a file.

### Student Survival Kit (Exam Week Lifesaver LOL)
- **Active Recall Study Tape:** Slap tape over definitions or formulas on your slides and click to peek while quizzing yourself. Goated for cramming.
- **Flashcard Studio + Anki Export:** Turn highlighted lines into flashcards on the spot and export straight to Anki (`.tsv`).
- **Per-PDF Cornell / Markdown Scratchpad:** Every PDF gets its own auto-saved notes space so you never lose your work if your laptop dies.
- **Search an Entire Course Folder:** Forgot which lecture slide mentioned a term? Search all PDFs in the folder at once.
- **Instant Citations & Dictionary:** Hover `[12]` references inline, copy **APA 7 / MLA 9 / IEEE / Chicago / BibTeX**, and look up terms on Dictionary + Wikipedia without leaving the app.
- **Blank / Lined / Dotted / Grid Notebooks (`Ctrl+N`)** + a built-in **Pomodoro Timer** to keep you locked in.

### Translator That Doesn't Sound Like a Broken Robot
- **Auto Sentence-Reflow:** Normal PDF translators translate line-by-line and turn everything into literal word salad LOL. Rust PDF stitches broken PDF lines and hyphenated words back into real sentences first.
- **Real Arabic RTL Support:** Arabic text renders right-to-left properly while keeping English words and numbers in the right order.
- **Optional AI Modes:** Hook up Gemini, OpenAI, Groq, or local Ollama if you want **Academic / Medical**, **Natural**, or **Explain** translation styles.

### 33 Real Neural Accent Voices + Pinned Voice Notes
- **Actual distinct human voices (not the same robotic voice 30 times LOL):** Powered by 33 real Microsoft Neural voices named by their accent:
  - **Arabic:** Salman & Reem (Saudi), Nour (Egyptian), Hamdan (Emirati), Fahed (Kuwaiti), Taim (Jordanian), Rami (Lebanese), Omar (Libyan), Jamal (Moroccan).
  - **English:** Liam & Sophia (US), Oliver & Emma (UK), Rajesh & Priya (Indian), Jack (Australian), Connor (Irish), Chidi (Nigerian), Thabo (South African).
  - **World:** Spanish (Spain & Mexico), French (France & Canada), German, Turkish, Italian, Brazilian Portuguese, Russian, Hindi, Urdu, Japanese, Korean, Mandarin Chinese + offline Windows fallback voices.
- **Read original OR translated text aloud** with separate voices + your own **Default Voice**.
- **Pinned Voice Notes:** Click anywhere on a page, hit record on your mic, and drop a clickable `> 0:14` audio note right on that diagram.

### Pro Pen Studio, Editing & Power Tools
- **Pro Pen Studio:** 5 real pen types (**Ballpoint**, **Fountain calligraphy nib**, **Marker**, **Highlighter Pen**, **Pencil**), color swatches + custom RGB wheel, live **Width (1–28 pt)** preview, and **Opacity (10–100%)** slider.
- **Full PDF Edit & Sign:** Drawn/typed **Signature Studio**, text edits, **Paste Images (`Ctrl+V`)**, **QR Code stamps**, **True Redaction** (+ Regex *"Redact All"*), merge/split/reorder pages, **N-Up / Booklet Maker**, crop, watermarks, headers/footers, password lock, flatten, strip metadata, and compress.
- **Extra Power Stuff:** Built-in **Windows OCR** (copy text from scanned PDFs!), **Table → Excel/CSV Extractor**, **Blueprint Distance Measure**, **Visual PDF Diff**, **Batch Studio**, **Extract Embedded Images**, **Named Workspaces**, and **Command Palette (`Ctrl+K`)**.

---

## Shortcuts Worth Remembering

| Shortcut | What it does |
|---|---|
| `Ctrl+K` | Command Palette (search literally any tool) |
| `Ctrl+O` / `Ctrl+N` | Open file / Create blank or lined notebook |
| `Ctrl+S` / `Ctrl+P` | Save edits / Print |
| `A` | Pop open the floating Annotate & Pro Pen dock |
| `F9` / `F5` | Zen Mode / Presenter Slideshow |
| `Hold Z` | Zoom Magnifier Loupe |
| `Middle-Click Tap` | Smooth Autoscroll |
| `Ctrl+V` | Paste an image straight onto the page |

---

## Want to Build It Yourself?

You'll need **Rust (stable, Windows x64)** and optionally [Inno Setup 7](https://jrsoftware.org/isinfo.php) if you want to package the `.exe` installer.

```powershell
# Run locally
cargo run

# Build optimized release binary
cargo build --release

# Build + package installer + generate SHA256SUMS.txt
.\scripts\sign-and-release.ps1
```

Peep [CHANGELOG.md](CHANGELOG.md) to see how far this app has come (spoiler: it escalated fast LOL).

---

## License & Security

- Released under the [MIT License](LICENSE).
- Official releases are published directly through this repository's GitHub Releases with SHA-256 checksums (`SHA256SUMS.txt`) verified automatically before in-app updates install.
