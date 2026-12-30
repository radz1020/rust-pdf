# Changelog

## 6.5.0
- Rebuilt the Pro Pen / Marker / Hi-Pen / Fountain renderer with non-folding ribbon geometry, seamless rounded caps, 1.15px GPU anti-aliasing fringe, and 3-pass Chaikin smoothing (eliminates dark stripes inside translucent highlighters and stair-step outer edges).
- Added true 45-degree italic calligraphy nib dynamics with smooth tapered tips for the Fountain pen, and theme-synced default ink color on startup.
- Added 5 Active Recall Study Tape styles right in the Annotate Dock: Classic, Washi (striped), Neon (dark glow card), Dotted, and Minimal.

## 6.4.0
- Smooth GPU ribbon mesh engine for Pro Pen, Marker, Highlighter, and Fountain strokes (no more jagged sawtooth edges or double-darkened overlap blotches).
- Made Active Recall Study Tape 100% opaque with auto-contrast PEEK pill text so hidden answers stay completely hidden.
- Redesigned the Right Study Dock with segmented vector-icon tabs, elevated cards, themed input surfaces (no harsh black boxes), and 1-click auto-fix for backwards-exported PowerPoint PDF text.
- Upgraded the bottom status bar with active tool pill badges, stat chips, and an animated Pomodoro timer pill.
- Replaced folded sticky note badges, toolbar steppers (`< > - +`), menu carets (`▾`), and arrows (`→`) with crisp vector icons and refined spacing.

## 6.3.0
- Redesigned the UI with crisp GPU-drawn vector icons across the top bars, left activity rail, floating selection bar, and Welcome screen.
- Added smooth micro-animations (150-200ms hover transitions, animated left-rail active indicator, sliding text-selection quick bar, and animated toast notifications).
- Fixed all hardcoded orange elements across dialogs, the text selection bar, selection highlights, loupe, reading ruler, and autoscroll compass so everything matches your chosen theme cleanly.

## 6.2.1
- Fixed in-app Software Updates failing to connect by switching to native Windows WinHTTP (TLS 1.3 + automatic system proxy and redirects).
- Updated header and status bar version labels to display the live version dynamically.

## 6.2.0
- Added in-app Software Updates with live download progress and silent auto-restart.
- Added automated release packaging and SHA-256 verification.

## 6.1.0
- Switched read-aloud to 33 distinct Microsoft Neural accent voices so every accent actually sounds different lol (Salman, Reem, Nour, Hamdan, Rajesh, Oliver, Liam, and more).

## 6.0.0
- Added voice studio for reading original and translated text with separate voices + default voice.
- Added pinned microphone voice notes on PDF pages.
- Added Pro Pen Studio (ballpoint, fountain, marker, highlighter, pencil + width and opacity).

## 5.2.1
- Added Windows middle-mouse tap autoscroll and middle-drag panning.

## 5.2.0
- Fixed backwards Arabic RTL word order in translations.
- Clicking outside selected text now clears the selection.

## 5.1.0
- Fixed literal line-by-line PDF translation using sentence reflow and added optional AI translation modes.

## 5.0.0
- Redesigned the UI into a cleaner studio layout (2 top bars, slim left rail, floating annotate dock, right study dock).
- Added study tape, flashcards with Anki export, per-PDF scratchpad, course-folder search, citations, and dictionary lookup.

## 4.0.0
- Added built-in translator, command palette (`Ctrl+K`), Zen mode, night mode, magnifier loupe, reading ruler, visual PDF diff, table extractor, batch studio, notebook creator, and Pomodoro timer.

## 3.0.0
- Added PPTX, ODP, DOCX, Markdown, and TXT support plus slideshow mode (`F5`).
- Added PDF editing, signature studio, merge/split, redaction, encryption, compression, and Windows OCR.

## 2.0.0
- New Rust PDF icon, cleaner installer upgrades, and multiple built-in themes.

## 1.0.0
- First Windows release built with Rust, PDFium, and egui.
