# Changelog

All notable changes to **Rust PDF** are documented in this file.

---

## [6.2.0] — Direct In-App Auto-Updater, Auto-Restart Installer & Signing Pipeline
- **Direct In-App Software Updates:** Added a clean, consumer-facing **Software Updates** window (`Updates` top-bar pill, `Tools → Check for Updates`, and `Ctrl+K`) with automatic startup checks, live download progress bar, silent SHA-256 integrity verification, and a glowing `Update vX.Y.Z` badge whenever a newer release is published.
- **Zero-Click Installer Auto-Restart:** Updated Inno Setup (`installer/RustPDF.iss`) with `CloseApplications=force` and an `/AUTOUPDATE` relaunch hook so Rust PDF saves your session, closes for ~2 seconds, installs silently without wizard prompts or UAC dialogs, and reopens automatically on the new version.
- **Windows SmartScreen & Release Automation:** Added `scripts/sign-and-release.ps1` and `.github/workflows/release.yml` supporting Microsoft Azure Trusted Signing and standard Authenticode `.pfx` certificates, automatic `SHA256SUMS.txt` generation, and one-step GitHub Releases publishing.

---

## [6.1.0] — 33 Genuine Microsoft Neural Accent Voices
- **Real Neural Voice Actors:** Replaced generic TTS with **Microsoft Edge Neural Voices** (`msedge-tts` v2 protocol), giving every accent its own genuinely distinct human voice actor:
  - **Arabic:** Salman (Saudi Male), Reem (Saudi Female), Nour (Egyptian), Hamdan (Emirati UAE), Fahed (Kuwaiti), Taim (Jordanian), Rami (Lebanese), Omar (Libyan), Jamal (Moroccan).
  - **English:** Liam & Sophia (American), Oliver & Emma (British), Rajesh & Priya (Indian), Jack (Australian), Connor (Irish), Chidi (Nigerian), Thabo (South African).
  - **World Languages:** Spanish (Spain & Mexico), French (France & Canada), German, Turkish, Italian, Brazilian Portuguese, Russian, Hindi, Urdu, Japanese, Korean, and Mandarin Chinese, plus offline Windows SAPI fallbacks (David & Zira).
- **Native Language Previews & Connection Resilience:** Each voice previews in its native language/dialect in **Voice & Accent Studio**, with shared WebSocket reuse and automatic retry on transient socket resets.

---

## [6.0.0] — Voice Studio, Pinned Microphone Voice Notes & Pro Pen Studio
- **Read Translated & Untranslated Text:** Added read-aloud controls for both original and translated text with per-role voice selectors, Default Voice selection, and the **Voice & Accent Studio** modal.
- **Pinned Microphone Voice Notes:** Native Windows `winmm.dll` MCI `waveaudio` recording saved locally and pinned directly onto PDF pages as clickable playback badges (`> 0:14`) with non-destructive auto-save and Notes Hub listing.
- **Pro Pen Studio:** Added 5 pen types (**Ballpoint**, **Fountain** calligraphy nib, **Marker**, **Highlighter Pen**, **Pencil**), 10 quick color swatches + custom RGB color wheel, live **Width (1–28 pt)** dot preview + slider, and **Opacity (10–100%)** slider.

---

## [5.2.1] — Windows Middle-Mouse Autoscroll & Pan
- **Middle-Mouse Tap Autoscroll:** Added native Windows-style middle-click tap autoscroll with on-canvas compass anchor, directional speed scaling, and `AllScroll` cursor, plus middle-drag smooth panning and Hand-tool pan.

---

## [5.2.0] — True Arabic RTL Engine & Selection UX
- **Native Arabic RTL Word Ordering:** Resolved upstream `egui 0.38` RTL word-placement issues via exact pixel-width logical line wrapping and per-line RTL token reordering while preserving inline English words and numbers left-to-right.
- **Click-Anywhere Selection Clear:** Clicking anywhere outside selected text clears the active text selection immediately.
- **Isolated Multi-Instance Flag:** Added `--new-instance` CLI flag alongside single-instance IPC tab forwarding.

---

## [5.1.0] — Smart Sentence-Reflow Translation & AI Modes
- **Non-Literal PDF Translation:** Added automatic PDF line-break sentence reflow and de-hyphenation before translating so broken PDF columns translate as natural sentences instead of literal word-by-word fragments.
- **AI Translation Providers & Styles:** Added optional Gemini, OpenAI, Groq, and local Ollama support with **Academic / Medical**, **Natural**, and **Explain** modes.

---

## [5.0.0] — Modern Studio UI Redesign & 8 Student Power Features
- **Complete Studio UI Overhaul:** Streamlined 4 top bars into 2 sleek bars with 4 grouped dropdown menus (`View`, `Pages`, `Edit & Sign`, `Tools`), a 54 px slim **Left Activity Rail** (`Pg | TOC | Note | Mark | Find | Lib`), a floating Figma/GoodNotes-style **Annotate Dock (`A`)**, and a unified **Right Study Dock** (`Translate | Notes | Cards | Define`).
- **Active Recall Study Tape:** Cover and peek formulas, definitions, or answers directly on PDF pages.
- **Flashcard Studio & Anki Export:** Built-in spaced-repetition deck with 1-click Anki `.tsv` export.
- **Per-PDF Cornell / Markdown Scratchpad** with crash-safe auto-save protection.
- **Course-Folder Multi-PDF Search:** Full-text search across an entire folder of PDFs.
- **Smart Inline Citation Hover & Generator:** Hover `[12]` citations and export **APA 7, MLA 9, IEEE, Chicago, or BibTeX**.
- **Instant Academic Dictionary & Wikipedia Lookup** + **Custom Highlight Color Legend**.

---

## [4.0.0] — Built-in Translator & Power-User Toolkit
- **Built-in Bilingual Translator** panel with instant selection and full-page translation.
- **Command Palette (`Ctrl+K`)**, **Zen Mode (`F9`)**, **Smart Hue-Preserving Night Mode**, **Hold `Z` Magnifier Loupe**, **Focus Reading Ruler**, **Reflow Reader**, and **Pin Page Portal**.
- **Highlights & Notes Hub** with Markdown export, **Multi-Select Pages (`Ctrl`/`Shift+Click`)**, **Paste Images (`Ctrl+V`)**, and **QR Code Vector Stamps**.
- **Table → CSV Extractor**, **Blueprint Distance Measure**, **Regex Search + 1-Click "Redact All"**, **Visual PDF Diff**, **Batch Studio**, **N-Up & Booklet Maker**, **Blank/Lined/Dotted/Grid Notebook (`Ctrl+N`)**, **Extract Embedded Images**, **Font/Link Audit + Win11 Unblock + Smart Rename**, **Named Workspaces**, **Pomodoro Timer**, **Vim Keys**, and **Live Auto-Reload**.

---

## [3.0.0] — Text Editing, Presentations & Multi-Format Documents
- **Presentation & Document Support:** Added native viewing for **PowerPoint (`.pptx`)**, **OpenDocument Presentations (`.odp`)**, **Word (`.docx`)**, **Markdown (`.md`)**, and **TXT** files, plus **Presenter Slideshow Mode (`F5`)** with laser pointer and slide pen.
- **PDF Editing, Signing & Security:** Added text editing, drawn & typed **Signature Studio**, merge/split/extract/reorder, crop, watermarks, headers/footers, form filling, password encryption, flattening, metadata stripping, compression, and built-in **Windows 10/11 OCR**.

---

## [2.0.0] — Rust PDF Rebrand & Multi-Theme Studio
- Rebranded from FolioPDF to **Rust PDF** with a custom merged Rust + PDF icon, automatic old-version cleanup in the installer, and multiple built-in studio color themes.

---

## [1.0.0] — Initial Native Windows Release
- Ultra-fast, lightweight native Windows PDF viewer built in **Rust** using **PDFium** + **egui/eframe** with tabbed viewing, thumbnail/outline sidebar, bookmarks, search, native Windows printing, single-instance IPC, and Inno Setup Windows installer.
