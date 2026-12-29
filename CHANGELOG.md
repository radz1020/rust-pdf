# Changelog

Every single glow-up **Rust PDF** went through — from a tiny viewer to a full-blown study studio LOL.

---

## [6.2.0] — Direct In-App Auto-Updater (No More Manual Re-Downloading)
- **Built-in Software Updates:** Added a clean `Updates` button right in the top bar (and `Ctrl+K`) that checks for new releases, shows a live download progress bar, verifies integrity quietly in the background, and pops a green `Update vX.Y.Z` pill when a new drop is ready.
- **Zero-Click Silent Restart:** Clicking **Restart & Install Now** saves your open tabs, closes Rust PDF for like 2 seconds, updates silently with zero wizard popups, and reopens right where you left off.
- **Release & Code-Signing Pipeline:** Added automated Windows release packaging + `SHA256SUMS.txt` generation and signing hooks for future releases.

---

## [6.1.0] — 33 Real Neural Accent Voices (No More Same-Voice Scam LOL)
- **Genuine Microsoft Neural Voices:** Swapped out the old TTS (which lowkey made every accent sound like the exact same robot 💀) for **33 real Microsoft Neural human voice actors**:
  - **Arabic:** Salman & Reem (Saudi), Nour (Egyptian), Hamdan (Emirati), Fahed (Kuwaiti), Taim (Jordanian), Rami (Lebanese), Omar (Libyan), Jamal (Moroccan).
  - **English:** Liam & Sophia (American), Oliver & Emma (British), Rajesh & Priya (Indian), Jack (Australian), Connor (Irish), Chidi (Nigerian), Thabo (South African).
  - **World:** Spanish (Spain & Mexico), French (France & Canada), German, Turkish, Italian, Brazilian Portuguese, Russian, Hindi, Urdu, Japanese, Korean, Mandarin Chinese + offline Windows fallback voices.
- **Native Test Previews:** Hitting **Test** in Voice & Accent Studio now speaks a natural sample in that voice's own language/dialect, with automatic retry if a connection hiccups.

---

## [6.0.0] — Voice Studio, Pinned Voice Notes & Pro Pen Studio
- **Read Translated & Untranslated Text Aloud:** Pick different voices for original vs. translated text, plus save your favorite **Default Voice**.
- **Pinned Microphone Voice Notes:** Record quick audio explanations straight from your mic and pin a clickable `> 0:14` badge right onto any PDF page.
- **Pro Pen Studio:** Added 5 pen engines (**Ballpoint**, **Fountain** calligraphy nib, **Marker**, **Highlighter Pen**, **Pencil**), 10 color swatches + custom RGB wheel, live **Width (1–28 pt)** preview, and **Opacity (10–100%)** slider.

---

## [5.2.1] — Middle-Mouse Autoscroll & Pan
- **Middle-Click Tap Autoscroll:** Finally added smooth Windows-style middle-mouse tap scrolling (with the little compass anchor) + middle-drag pan + Hand tool pan. No more wrist pain scrolling 300-page slides LOL.

---

## [5.2.0] — Actual Arabic RTL Fix & Click-to-Clear Selection
- **Fixed Backwards Arabic Words:** Solved the annoying `egui` RTL word-order bug so Arabic translations actually read properly right-to-left while keeping English terms and numbers left-to-right.
- **Click Anywhere to Deselect:** Clicking outside highlighted text now clears the selection instantly like a normal app.
- Added `--new-instance` CLI flag for opening a separate window when needed.

---

## [5.1.0] — Non-Literal Translation & AI Modes
- **Fixed Literal Word-Salad Translations:** Added automatic PDF line-break sentence reflow and de-hyphenation before translating so translations actually make sense.
- **AI Translation Modes:** Hooked up optional Gemini, OpenAI, Groq, and local Ollama support with **Academic / Medical**, **Natural**, and **Explain** styles.

---

## [5.0.0] — Full Studio Redesign & 8 Student Survival Tools
- **Huge UI Glow-Up:** Cleaned up the messy 4-bar layout into 2 sleek bars, a slim Left Activity Rail (`Pg | TOC | Note | Mark | Find | Lib`), a floating Figma/GoodNotes-style **Annotate Dock (`A`)**, and a unified **Right Study Dock** (`Translate | Notes | Cards | Define`).
- **8 Student Features:**
  - **Active Recall Study Tape** (cover answers & click to peek)
  - **Flashcard Studio** + 1-click **Anki `.tsv` export**
  - **Per-PDF Cornell / Markdown Scratchpad** with crash-safe auto-save
  - **Course-Folder Multi-PDF Search**
  - **Smart Inline Citation Hover (`[12]`)** + APA 7 / MLA 9 / IEEE / Chicago / BibTeX generator
  - **Instant Academic Dictionary & Wikipedia Lookup**
  - **Custom Highlight Color Legend**

---

## [4.0.0] — Built-in Translator & Power-User Era
- Added the built-in **Bilingual Translator**, **Command Palette (`Ctrl+K`)**, **Zen Mode (`F9`)**, **Smart Hue-Preserving Night Mode**, **Hold `Z` Magnifier Loupe**, **Focus Reading Ruler**, **Reflow Reader**, and **Pin Page Portal**.
- Added **Highlights & Notes Hub** (Markdown export), **Multi-Select Pages**, **Paste Images (`Ctrl+V`)**, **QR Code Stamps**, **Table → CSV Extractor**, **Blueprint Measure**, **Regex Search + 1-Click "Redact All"**, **Visual PDF Diff**, **Batch Studio**, **N-Up / Booklet Maker**, **Blank/Lined/Dotted/Grid Notebook (`Ctrl+N`)**, **Extract Embedded Images**, **Font/Link Audit**, **Named Workspaces**, **Pomodoro Timer**, **Vim Keys**, and **Live Auto-Reload**.

---

## [3.0.0] — Presentations, Docs & Full PDF Editing
- **Way More File Types:** Added native viewing for **PowerPoint (`.pptx`)**, **`.odp`**, **Word (`.docx`)**, **Markdown (`.md`)**, and **`.txt`**, plus **Presenter Slideshow Mode (`F5`)** with a laser pointer and slide pen.
- **Edit, Sign & Lock PDFs:** Added text editing, drawn/typed **Signature Studio**, merge/split/reorder, crop, watermarks, headers/footers, form filling, password encryption, flatten, strip metadata, compress, and built-in **Windows OCR**.

---

## [2.0.0] — Custom Rust PDF Icon & Studio Themes
- Upgraded to the custom merged Rust + PDF icon, cleaner installer upgrade flow, and a whole lineup of built-in studio color themes.

---

## [1.0.0] — Day One
- First native Windows PDF reader built in **Rust** with **PDFium** + **egui** — instant startup, tabs, sidebar thumbnails & outline, bookmarks, search, native printing, and Windows installer.
