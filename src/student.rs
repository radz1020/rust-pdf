use crate::annotations::AnnotationItem;
use crate::pdf_engine::CharBox;
use crate::translator::{url_encode, winhttp_request};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorLegend {
    pub yellow: String,
    pub green: String,
    pub cyan: String,
    pub pink: String,
    pub orange: String,
}

impl Default for ColorLegend {
    fn default() -> Self {
        Self {
            yellow: "Key Concept".to_string(),
            green: "Definition".to_string(),
            cyan: "Formula / Code".to_string(),
            pink: "Exam Trap".to_string(),
            orange: "Example".to_string(),
        }
    }
}

impl ColorLegend {
    pub fn label_for_rgba(&self, rgba: [u8; 4]) -> &str {
        match (rgba[0], rgba[1], rgba[2]) {
            (r, g, b) if r > 200 && g > 170 && b < 100 => &self.yellow,
            (r, g, _) if g > 150 && r < 120 => &self.green,
            (r, _, b) if b > 200 && r < 120 => &self.cyan,
            (r, _, b) if r > 200 && b > 80 => &self.pink,
            (r, g, _) if r > 200 && g > 80 => &self.orange,
            _ => "Highlight",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Flashcard {
    pub id: u64,
    pub front: String,
    pub back: String,
    pub page_index: usize,
    pub doc_title: String,
    /// Leitner box level: 0 = New/Again, 1 = Learning, 2 = Familiar, 3 = Mastered
    #[serde(default)]
    pub box_level: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StudyScratchpad {
    pub cornell_mode: bool,
    pub cues: String,
    pub notes: String,
    pub summary: String,
}

impl Default for StudyScratchpad {
    fn default() -> Self {
        Self {
            cornell_mode: true,
            cues: String::new(),
            notes: String::new(),
            summary: String::new(),
        }
    }
}

impl StudyScratchpad {
    pub fn is_empty(&self) -> bool {
        self.cues.trim().is_empty() && self.notes.trim().is_empty() && self.summary.trim().is_empty()
    }

    pub fn to_markdown(&self, doc_title: &str) -> String {
        if self.cornell_mode {
            format!(
                "# Study Notes — {doc_title}\n\n## Key Questions & Cues\n{}\n\n## Main Notes\n{}\n\n## Summary\n{}\n",
                self.cues.trim(),
                self.notes.trim(),
                self.summary.trim()
            )
        } else {
            format!("# Study Notes — {doc_title}\n\n{}\n", self.notes.trim())
        }
    }
}

/// Exports flashcards to Anki-ready UTF-8 TSV (`Front\tBack\tTags`).
pub fn export_anki_tsv(cards: &[Flashcard]) -> String {
    let mut out = String::from("#separator:tab\n#html:false\n");
    for c in cards {
        let front = sanitize_tsv(&c.front);
        let back = sanitize_tsv(&c.back);
        let tag_doc: String = c
            .doc_title
            .chars()
            .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
            .collect();
        let tag = format!("RustPDF {} page_{}", tag_doc.trim_matches('_'), c.page_index + 1);
        out.push_str(&format!("{front}\t{back}\t{tag}\n"));
    }
    out
}

fn sanitize_tsv(s: &str) -> String {
    s.trim()
        .replace('\t', "    ")
        .replace("\r\n", " / ")
        .replace('\n', " / ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitationStyle {
    Apa7,
    Mla9,
    Ieee,
    Chicago,
    BibTeX,
}

impl CitationStyle {
    pub const ALL: &'static [CitationStyle] = &[
        CitationStyle::Apa7,
        CitationStyle::Mla9,
        CitationStyle::Ieee,
        CitationStyle::Chicago,
        CitationStyle::BibTeX,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CitationStyle::Apa7 => "APA 7",
            CitationStyle::Mla9 => "MLA 9",
            CitationStyle::Ieee => "IEEE",
            CitationStyle::Chicago => "Chicago",
            CitationStyle::BibTeX => "BibTeX",
        }
    }
}

pub fn format_citation(
    style: CitationStyle,
    title: &str,
    author: &str,
    year: &str,
    publisher: &str,
    url: &str,
) -> String {
    let t = if title.trim().is_empty() {
        "Untitled Document"
    } else {
        title.trim()
    };
    let a = if author.trim().is_empty() {
        "Unknown Author"
    } else {
        author.trim()
    };
    let y = if year.trim().is_empty() {
        "n.d."
    } else {
        year.trim()
    };
    let p = publisher.trim();
    let u = url.trim();

    match style {
        CitationStyle::Apa7 => {
            let mut s = format!("{a} ({y}). {t}.");
            if !p.is_empty() {
                s.push_str(&format!(" {p}."));
            }
            if !u.is_empty() {
                s.push_str(&format!(" {u}"));
            }
            s
        }
        CitationStyle::Mla9 => {
            let mut s = format!("{a}. \"{t}.\"");
            if !p.is_empty() {
                s.push_str(&format!(" {p},"));
            }
            s.push_str(&format!(" {y}."));
            if !u.is_empty() {
                s.push_str(&format!(" {u}."));
            }
            s
        }
        CitationStyle::Ieee => {
            let mut s = format!("[1] {a}, \"{t},\"");
            if !p.is_empty() {
                s.push_str(&format!(" {p},"));
            }
            s.push_str(&format!(" {y}."));
            if !u.is_empty() {
                s.push_str(&format!(" [Online]. Available: {u}"));
            }
            s
        }
        CitationStyle::Chicago => {
            let mut s = format!("{a}. {y}. {t}.");
            if !p.is_empty() {
                s.push_str(&format!(" {p}."));
            }
            if !u.is_empty() {
                s.push_str(&format!(" {u}."));
            }
            s
        }
        CitationStyle::BibTeX => {
            let first_word: String = a
                .split_whitespace()
                .next()
                .unwrap_or("ref")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            let key = format!("{first_word}{}", y.replace('.', ""));
            let mut s = format!(
                "@misc{{{key},\n  author = {{{a}}},\n  title = {{{t}}},\n  year = {{{y}}}"
            );
            if !p.is_empty() {
                s.push_str(&format!(",\n  publisher = {{{p}}}"));
            }
            if !u.is_empty() {
                s.push_str(&format!(",\n  url = {{{u}}}"));
            }
            s.push_str("\n}");
            s
        }
    }
}

/// Parses bibliography/reference entries like `[1] Smith et al...` or `1. Smith et al...`
pub fn parse_references_map(text: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let lower = text.to_lowercase();
    let start_pos = lower
        .rfind("references")
        .or_else(|| lower.rfind("bibliography"))
        .unwrap_or(0);
    let slice = &text[start_pos..];

    let mut cur_num: Option<u32> = None;
    let mut cur_buf = String::new();

    for raw_line in slice.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((num, rest)) = parse_ref_line_start(line) {
            if let Some(prev_n) = cur_num.take() {
                let entry = cur_buf.trim().to_string();
                if entry.len() >= 12 {
                    map.insert(prev_n, entry);
                }
            }
            cur_num = Some(num);
            cur_buf = rest.to_string();
        } else if cur_num.is_some() && cur_buf.len() < 420 {
            if !cur_buf.is_empty() {
                cur_buf.push(' ');
            }
            cur_buf.push_str(line);
        }
    }
    if let Some(prev_n) = cur_num {
        let entry = cur_buf.trim().to_string();
        if entry.len() >= 12 {
            map.insert(prev_n, entry);
        }
    }
    map
}

fn parse_ref_line_start(line: &str) -> Option<(u32, &str)> {
    // Match `[12] ...`
    if let Some(rest) = line.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            if end >= 1 && end <= 3 {
                if let Ok(n) = rest[..end].trim().parse::<u32>() {
                    if n >= 1 && n <= 999 {
                        return Some((n, rest[end + 1..].trim()));
                    }
                }
            }
        }
    }
    // Match `12. Author...`
    if let Some(dot) = line.find('.') {
        if dot >= 1 && dot <= 3 {
            if let Ok(n) = line[..dot].parse::<u32>() {
                let after = line[dot + 1..].trim();
                if n >= 1 && n <= 300 && after.len() >= 6 {
                    return Some((n, after));
                }
            }
        }
    }
    None
}

/// Detects if the pointer is hovering an in-text bracketed citation like `[12]` or `[4, 5]`.
pub fn detect_citation_at(chars: &[CharBox], norm: [f32; 2]) -> Option<u32> {
    let mut hovered_idx: Option<usize> = None;
    for (i, c) in chars.iter().enumerate() {
        if norm[0] >= c.rect[0] - 0.004
            && norm[0] <= c.rect[2] + 0.004
            && norm[1] >= c.rect[1] - 0.004
            && norm[1] <= c.rect[3] + 0.004
        {
            hovered_idx = Some(i);
            break;
        }
    }
    let idx = hovered_idx?;
    // Scan left for `[` within 6 chars and right for `]` within 6 chars
    let left_start = idx.saturating_sub(6);
    let right_end = (idx + 6).min(chars.len());
    let mut open_pos = None;
    for i in (left_start..=idx).rev() {
        if chars[i].ch == '[' {
            open_pos = Some(i);
            break;
        }
        if chars[i].ch == ']' && i != idx {
            break;
        }
    }
    let open = open_pos?;
    let mut close_pos = None;
    for i in (open + 1)..right_end {
        if chars[i].ch == ']' {
            close_pos = Some(i);
            break;
        }
    }
    let close = close_pos?;
    let inner: String = chars[(open + 1)..close].iter().map(|c| c.ch).collect();
    // Extract first integer inside brackets (handles `[12]` or `[12, 14]`)
    let num_str: String = inner
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num_str.parse::<u32>().ok().filter(|&n| n >= 1 && n <= 999)
}

// --- Auto-Save Crash Protection for Annotations ---

fn autosave_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("app", "RustPDF", "Rust PDF")
        .map(|d| d.data_local_dir().join("autosave"))
}

fn autosave_file_for(pdf_path: &Path) -> Option<PathBuf> {
    let dir = autosave_dir()?;
    let mut h: u64 = 14695981039346656037;
    for b in pdf_path.to_string_lossy().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    Some(dir.join(format!("draft_{h:016x}.json")))
}

pub fn save_autosave_draft(pdf_path: &Path, annotations: &[AnnotationItem]) {
    let Some(file) = autosave_file_for(pdf_path) else {
        return;
    };
    if annotations.is_empty() {
        let _ = std::fs::remove_file(file);
        return;
    }
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(annotations) {
        let _ = std::fs::write(file, json);
    }
}

pub fn load_autosave_draft(pdf_path: &Path) -> Vec<AnnotationItem> {
    let Some(file) = autosave_file_for(pdf_path) else {
        return Vec::new();
    };
    let Ok(json) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let mut items: Vec<AnnotationItem> = serde_json::from_str(&json).unwrap_or_default();
    // Re-decode RGBA previews for any restored ImageStamps whose RGBA wasn't serialized
    for item in &mut items {
        if let AnnotationItem::ImageStamp {
            png_bytes,
            width,
            height,
            rgba,
            ..
        } = item
        {
            if rgba.is_empty() && !png_bytes.is_empty() {
                if let Ok(img) = image::load_from_memory(png_bytes) {
                    let r = img.to_rgba8();
                    *width = r.width() as usize;
                    *height = r.height() as usize;
                    *rgba = r.into_raw();
                }
            }
        }
    }
    items
}

pub fn clear_autosave_draft(pdf_path: &Path) {
    if let Some(file) = autosave_file_for(pdf_path) {
        let _ = std::fs::remove_file(file);
    }
}

// --- Instant Academic Dictionary & Wikipedia Lookup Worker (Native WinHTTP) ---

pub struct DictRequest {
    pub req_id: u64,
    pub term: String,
}

pub struct DictResponse {
    pub req_id: u64,
    pub term: String,
    pub title: String,
    pub body: Result<String, String>,
    pub source: String,
}

pub struct DictionaryHandle {
    pub tx: Sender<DictRequest>,
    pub rx: Receiver<DictResponse>,
}

impl DictionaryHandle {
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (tx, req_rx) = mpsc::channel::<DictRequest>();
        let (res_tx, rx) = mpsc::channel::<DictResponse>();

        let _ = thread::Builder::new()
            .name("rust-pdf-dictionary".to_string())
            .spawn(move || {
                let mut cache: HashMap<String, (String, String, String)> = HashMap::new();
                while let Ok(req) = req_rx.recv() {
                    let clean = req.term.trim().to_string();
                    if clean.is_empty() {
                        let _ = res_tx.send(DictResponse {
                            req_id: req.req_id,
                            term: clean,
                            title: String::new(),
                            body: Err("Type or select a word/concept to look up.".into()),
                            source: String::new(),
                        });
                        egui_ctx.request_repaint();
                        continue;
                    }

                    let key = clean.to_lowercase();
                    if let Some((title, body, src)) = cache.get(&key) {
                        let _ = res_tx.send(DictResponse {
                            req_id: req.req_id,
                            term: clean,
                            title: title.clone(),
                            body: Ok(body.clone()),
                            source: src.clone(),
                        });
                        egui_ctx.request_repaint();
                        continue;
                    }

                    // Try Dictionary API first for single words, then Wikipedia summary for concepts/phrases
                    let single_word = !clean.contains(' ') && clean.chars().all(|c| c.is_alphabetic() || c == '-');
                    let lookup = if single_word {
                        fetch_dictionary(&clean).or_else(|_| fetch_wikipedia(&clean))
                    } else {
                        fetch_wikipedia(&clean)
                    };

                    match lookup {
                        Ok((title, body, src)) => {
                            if cache.len() > 128 {
                                cache.clear();
                            }
                            cache.insert(key, (title.clone(), body.clone(), src.clone()));
                            let _ = res_tx.send(DictResponse {
                                req_id: req.req_id,
                                term: clean,
                                title,
                                body: Ok(body),
                                source: src,
                            });
                        }
                        Err(e) => {
                            let _ = res_tx.send(DictResponse {
                                req_id: req.req_id,
                                term: clean,
                                title: String::new(),
                                body: Err(e),
                                source: String::new(),
                            });
                        }
                    }
                    egui_ctx.request_repaint();
                }
            });

        Self { tx, rx }
    }
}

fn fetch_dictionary(word: &str) -> Result<(String, String, String), String> {
    let path = format!("/api/v2/entries/en/{}", url_encode(word));
    let raw = winhttp_request("api.dictionaryapi.dev", 443, true, "GET", &path, None, &[])?;
    let json: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| "Not found in English dictionary".to_string())?;
    let entry = json
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| "No dictionary entry found".to_string())?;
    let title = entry
        .get("word")
        .and_then(|v| v.as_str())
        .unwrap_or(word)
        .to_string();
    let phonetic = entry
        .get("phonetic")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let mut out = String::new();
    if !phonetic.is_empty() {
        out.push_str(&format!("{phonetic}\n\n"));
    }
    if let Some(meanings) = entry.get("meanings").and_then(|v| v.as_array()) {
        for m in meanings.iter().take(3) {
            let pos = m.get("partOfSpeech").and_then(|v| v.as_str()).unwrap_or("");
            if !pos.is_empty() {
                out.push_str(&format!("[{pos}]\n"));
            }
            if let Some(defs) = m.get("definitions").and_then(|v| v.as_array()) {
                for (i, d) in defs.iter().take(2).enumerate() {
                    if let Some(def_str) = d.get("definition").and_then(|v| v.as_str()) {
                        out.push_str(&format!("{}. {def_str}\n", i + 1));
                    }
                    if let Some(ex) = d.get("example").and_then(|v| v.as_str()) {
                        out.push_str(&format!("   Example: \"{ex}\"\n"));
                    }
                }
            }
            out.push('\n');
        }
    }
    if out.trim().is_empty() {
        return Err("No definition text returned".to_string());
    }
    Ok((title, out.trim().to_string(), "Free Dictionary API".to_string()))
}

fn fetch_wikipedia(term: &str) -> Result<(String, String, String), String> {
    let normalized = term.trim().replace(' ', "_");
    let path = format!("/api/rest_v1/page/summary/{}", url_encode(&normalized));
    let raw = winhttp_request("en.wikipedia.org", 443, true, "GET", &path, None, &[])?;
    let json: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| "Could not parse Wikipedia summary".to_string())?;
    let extract = json
        .get("extract")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("No dictionary or Wikipedia article found for \"{term}\"."))?;
    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(term)
        .to_string();
    let desc = json
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let body = if desc.is_empty() {
        extract.to_string()
    } else {
        format!("{desc}\n\n{extract}")
    };
    Ok((title, body, "Wikipedia".to_string()))
}
