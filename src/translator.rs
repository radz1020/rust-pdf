use crate::state::{TranslateProvider, TranslateStyle, TranslatorConfig};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic (العربية)"),
    ("en", "English"),
    ("fr", "French (Français)"),
    ("es", "Spanish (Español)"),
    ("de", "German (Deutsch)"),
    ("tr", "Turkish (Türkçe)"),
    ("zh-CN", "Chinese (中文)"),
    ("ja", "Japanese (日本語)"),
    ("ko", "Korean (한국어)"),
    ("ru", "Russian (Русский)"),
    ("it", "Italian (Italiano)"),
    ("pt", "Portuguese (Português)"),
    ("hi", "Hindi (हिन्दी)"),
    ("ur", "Urdu (اردو)"),
    ("nl", "Dutch (Nederlands)"),
    ("pl", "Polish (Polski)"),
];

pub fn language_name(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| *name)
        .unwrap_or("English")
}

pub struct TranslateRequest {
    pub req_id: u64,
    pub source_text: String,
    pub config: TranslatorConfig,
}

pub struct TranslateResponse {
    pub req_id: u64,
    pub translated: Result<String, String>,
    pub detected_lang: Option<String>,
}

pub struct TranslatorHandle {
    pub tx: Sender<TranslateRequest>,
    pub rx: Receiver<TranslateResponse>,
}

impl TranslatorHandle {
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (tx, req_rx) = mpsc::channel::<TranslateRequest>();
        let (res_tx, rx) = mpsc::channel::<TranslateResponse>();

        let _ = thread::Builder::new()
            .name("rust-pdf-translator".to_string())
            .spawn(move || {
                let mut cache: HashMap<
                    (String, String, TranslateProvider, TranslateStyle),
                    (String, Option<String>),
                > = HashMap::new();

                while let Ok(req) = req_rx.recv() {
                    let reflowed = clean_and_reflow_pdf_text(&req.source_text);
                    if reflowed.is_empty() {
                        let _ = res_tx.send(TranslateResponse {
                            req_id: req.req_id,
                            translated: Err("Nothing to translate on this selection/page.".into()),
                            detected_lang: None,
                        });
                        egui_ctx.request_repaint();
                        continue;
                    }

                    let eff_provider = if req.config.use_ollama
                        && req.config.provider == TranslateProvider::SmartFree
                    {
                        TranslateProvider::Ollama
                    } else {
                        req.config.provider
                    };

                    let cache_key = (
                        reflowed.clone(),
                        req.config.target_lang.clone(),
                        eff_provider,
                        req.config.style,
                    );
                    if let Some((cached_out, det)) = cache.get(&cache_key) {
                        let _ = res_tx.send(TranslateResponse {
                            req_id: req.req_id,
                            translated: Ok(cached_out.clone()),
                            detected_lang: det.clone(),
                        });
                        egui_ctx.request_repaint();
                        continue;
                    }

                    let outcome = match eff_provider {
                        TranslateProvider::SmartFree => {
                            translate_via_google_gtx(&reflowed, &req.config.target_lang)
                        }
                        TranslateProvider::Gemini => {
                            translate_via_gemini(&reflowed, &req.config).map(|s| (s, None))
                        }
                        TranslateProvider::OpenAiCompat => {
                            translate_via_openai_compat(&reflowed, &req.config).map(|s| (s, None))
                        }
                        TranslateProvider::Ollama => {
                            translate_via_ollama(&reflowed, &req.config).map(|s| (s, None))
                        }
                    };

                    match outcome {
                        Ok((translated, detected)) => {
                            if cache.len() > 256 {
                                cache.clear();
                            }
                            cache.insert(cache_key, (translated.clone(), detected.clone()));
                            let _ = res_tx.send(TranslateResponse {
                                req_id: req.req_id,
                                translated: Ok(translated),
                                detected_lang: detected,
                            });
                        }
                        Err(err) => {
                            let _ = res_tx.send(TranslateResponse {
                                req_id: req.req_id,
                                translated: Err(err),
                                detected_lang: None,
                            });
                        }
                    }
                    egui_ctx.request_repaint();
                }
            });

        Self { tx, rx }
    }
}

/// Cleans raw PDF text so translation engines receive complete, natural sentences instead of
/// broken line-by-line fragments (which cause literal, chopped-up translations!).
pub fn clean_and_reflow_pdf_text(raw: &str) -> String {
    // 1. Normalize ligatures, smart dashes, and line endings
    let norm = raw
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{FB00}', "ff")
        .replace('\u{FB01}', "fi")
        .replace('\u{FB02}', "fl")
        .replace('\u{FB03}', "ffi")
        .replace('\u{FB04}', "ffl")
        .replace('\u{00AD}', ""); // soft hyphen

    let mut paragraphs: Vec<String> = Vec::new();
    let mut cur = String::new();

    for raw_line in norm.lines() {
        let line = collapse_spaces(raw_line.trim());
        if line.is_empty() {
            if !cur.is_empty() {
                paragraphs.push(std::mem::take(&mut cur));
            }
            continue;
        }

        let starts_bullet = is_bullet_or_numbered(&line);
        if starts_bullet && !cur.is_empty() {
            paragraphs.push(std::mem::take(&mut cur));
        }

        if cur.is_empty() {
            cur.push_str(&line);
        } else if cur.ends_with('-') && !cur.ends_with(" -") && !cur.ends_with("--") {
            // Rejoin hyphenated PDF word split across lines: "dehy-\ndration" -> "dehydration"
            cur.pop();
            cur.push_str(&line);
        } else if ends_with_hard_break(&cur) && line.len() < 70 && is_likely_heading(&line) {
            paragraphs.push(std::mem::take(&mut cur));
            cur.push_str(&line);
        } else {
            // Join soft-wrapped PDF line inside the same sentence/paragraph with a space!
            cur.push(' ');
            cur.push_str(&line);
        }
    }

    if !cur.is_empty() {
        paragraphs.push(cur);
    }

    paragraphs.join("\n\n")
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn is_bullet_or_numbered(line: &str) -> bool {
    let first = line.chars().next().unwrap_or(' ');
    if matches!(first, '•' | '▪' | '◦' | '●' | '○' | '■' | '□' | '–' | '—' | '→' | '➢') {
        return true;
    }
    if (line.starts_with("- ") || line.starts_with("* ")) && line.len() > 3 {
        return true;
    }
    // Match `1. `, `2) `, `a) `
    let mut it = line.chars();
    let mut digits = 0;
    while let Some(c) = it.next() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if digits > 0 && digits <= 3 && (c == '.' || c == ')') {
            return it.next() == Some(' ');
        } else {
            break;
        }
    }
    false
}

fn ends_with_hard_break(s: &str) -> bool {
    matches!(s.chars().last(), Some('.' | ':' | '?' | '!' | '؟'))
}

fn is_likely_heading(line: &str) -> bool {
    let letters: Vec<char> = line.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return false;
    }
    let upper = letters.iter().filter(|c| c.is_uppercase()).count();
    upper * 100 / letters.len() >= 70
}

fn build_ai_prompt(text: &str, cfg: &TranslatorConfig) -> String {
    let target_name = language_name(&cfg.target_lang);
    let instruction = match cfg.style {
        TranslateStyle::Academic => format!(
            "You are an expert academic and medical translator. Translate the following text into natural, fluent, high-quality {target_name}. \
DO NOT translate word-for-word or literally—capture the exact scientific meaning in idiomatic {target_name}. \
Keep important English scientific/medical/technical terms in parentheses next to their translation when helpful for a university student (e.g., الإماهة الفموية (Oral Rehydration)). \
Preserve bullet points and paragraph structure. Output ONLY the translation."
        ),
        TranslateStyle::Natural => format!(
            "You are a professional literary and technical translator. Translate the following text into smooth, natural, idiomatic {target_name}. \
Strictly avoid literal word-for-word phrasing; rewrite sentences so they read as if originally written by a native {target_name} speaker while staying 100% faithful to the meaning. \
Output ONLY the translation."
        ),
        TranslateStyle::Explain => format!(
            "You are a helpful university tutor. Read the following passage and explain its meaning clearly and concisely in simple, natural {target_name} for fast exam studying. \
Keep key English technical/medical terms in parentheses and use clean bullet points when helpful. Output ONLY the clear {target_name} explanation."
        ),
    };
    format!("{instruction}\n\n{text}")
}

fn translate_via_google_gtx(
    text: &str,
    target_lang: &str,
) -> Result<(String, Option<String>), String> {
    // Chunk on sentence/paragraph boundaries (<= 1400 chars) so sentences are never cut mid-clause
    let chunks = chunk_sentences(text, 1400);
    let mut out_parts = Vec::with_capacity(chunks.len());
    let mut detected: Option<String> = None;

    for chunk in chunks {
        let encoded = url_encode(&chunk);
        let path = format!(
            "/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
            url_encode(target_lang),
            encoded
        );
        let body = winhttp_request(
            "translate.googleapis.com",
            443,
            true,
            "GET",
            &path,
            None,
            &[],
        )?;
        let json: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("Unexpected translator response: {e}"))?;

        if detected.is_none() {
            if let Some(lang) = json.get(2).and_then(|v| v.as_str()) {
                detected = Some(lang.to_string());
            }
        }
        let mut piece = String::new();
        if let Some(arr) = json.get(0).and_then(|v| v.as_array()) {
            for seg in arr {
                if let Some(s) = seg.get(0).and_then(|v| v.as_str()) {
                    piece.push_str(s);
                }
            }
        }
        out_parts.push(piece.trim().to_string());
    }

    Ok((out_parts.join("\n\n"), detected))
}

fn translate_via_gemini(text: &str, cfg: &TranslatorConfig) -> Result<String, String> {
    let key = cfg.gemini_api_key.trim();
    if key.is_empty() {
        return Err(
            "Enter your free Gemini API key in Engine settings (get one free at aistudio.google.com/apikey), or switch to Smart Free."
                .to_string(),
        );
    }
    let model = if cfg.gemini_model.trim().is_empty() {
        "gemini-2.5-flash"
    } else {
        cfg.gemini_model.trim()
    };
    let prompt = build_ai_prompt(text, cfg);
    let payload = serde_json::json!({
        "contents": [{
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "temperature": 0.25
        }
    })
    .to_string();

    let path = format!(
        "/v1beta/models/{}:generateContent?key={}",
        url_encode(model),
        url_encode(key)
    );
    let body = winhttp_request(
        "generativelanguage.googleapis.com",
        443,
        true,
        "POST",
        &path,
        Some(payload.as_bytes()),
        &[],
    )?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid Gemini response: {e}"))?;
    if let Some(err_msg) = json
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Gemini API error: {err_msg}"));
    }
    json.get("candidates")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(|p| p.get(0))
        .and_then(|p| p.get("text"))
        .and_then(|t| t.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Gemini returned no translation text.".to_string())
}

fn translate_via_openai_compat(text: &str, cfg: &TranslatorConfig) -> Result<String, String> {
    let key = cfg.openai_api_key.trim();
    if key.is_empty() {
        return Err(
            "Enter your API key (Groq / OpenAI / DeepSeek) in Engine settings, or switch to Smart Free."
                .to_string(),
        );
    }
    let host = if cfg.openai_host.trim().is_empty() {
        "api.groq.com"
    } else {
        cfg.openai_host.trim()
    };
    let path = if cfg.openai_path.trim().is_empty() {
        "/openai/v1/chat/completions"
    } else {
        cfg.openai_path.trim()
    };
    let model = if cfg.openai_model.trim().is_empty() {
        "llama-3.3-70b-versatile"
    } else {
        cfg.openai_model.trim()
    };

    let prompt = build_ai_prompt(text, cfg);
    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.25,
        "messages": [
            { "role": "user", "content": prompt }
        ]
    })
    .to_string();

    let auth_hdr = format!("Authorization: Bearer {key}");
    let body = winhttp_request(
        host,
        443,
        true,
        "POST",
        path,
        Some(payload.as_bytes()),
        &[&auth_hdr],
    )?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid API response: {e}"))?;
    if let Some(err_msg) = json
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("API error: {err_msg}"));
    }
    json.get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|t| t.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "API returned no translation text.".to_string())
}

fn translate_via_ollama(text: &str, cfg: &TranslatorConfig) -> Result<String, String> {
    let prompt = build_ai_prompt(text, cfg);
    let payload = serde_json::json!({
        "model": cfg.ollama_model,
        "prompt": prompt,
        "stream": false
    })
    .to_string();

    let body = winhttp_request(
        &cfg.ollama_host,
        cfg.ollama_port,
        false,
        "POST",
        "/api/generate",
        Some(payload.as_bytes()),
        &[],
    )?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid Ollama response: {e}"))?;
    json.get("response")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Ollama did not return a translation response.".to_string())
}

/// Splits text strictly on paragraph/sentence boundaries so clauses are never cut in half.
fn chunk_sentences(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();

    for para in text.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if !cur.is_empty() && cur.chars().count() + p.chars().count() + 2 > max_chars {
            chunks.push(std::mem::take(&mut cur));
        }
        if p.chars().count() > max_chars {
            // Split long paragraph on sentence endings `. ` / `? ` / `! `
            let mut sentence = String::new();
            for word in p.split_whitespace() {
                if !sentence.is_empty() {
                    sentence.push(' ');
                }
                sentence.push_str(word);
                let ends_sent = word.ends_with('.') || word.ends_with('?') || word.ends_with('!');
                if ends_sent || sentence.chars().count() >= max_chars - 80 {
                    if !cur.is_empty()
                        && cur.chars().count() + sentence.chars().count() + 1 > max_chars
                    {
                        chunks.push(std::mem::take(&mut cur));
                    }
                    if !cur.is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(&std::mem::take(&mut sentence));
                }
            }
            if !sentence.is_empty() {
                if !cur.is_empty()
                    && cur.chars().count() + sentence.chars().count() + 1 > max_chars
                {
                    chunks.push(std::mem::take(&mut cur));
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(&sentence);
            }
        } else {
            if !cur.is_empty() {
                cur.push_str("\n\n");
            }
            cur.push_str(p);
        }
    }
    if !cur.trim().is_empty() {
        chunks.push(cur);
    }
    chunks
}

pub fn contains_arabic(text: &str) -> bool {
    text.chars().any(|c| {
        ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{0750}'..='\u{077F}').contains(&c)
    })
}

/// Splits a logical line into visual-order tokens for egui 0.38 (`harfrust` shapes each Arabic word
/// natively right-to-left, but `epaint` lays out separate words left-to-right — egui issue #8576).
/// Keeping consecutive English/number words LTR while reversing the run order on RTL lines produces
/// 100% natural right-to-left Arabic with crisp connected glyphs and intact English terms!
pub fn reorder_rtl_line_for_egui(logical_line: &str) -> String {
    if !contains_arabic(logical_line) {
        return logical_line.to_string();
    }

    // Tokenize into words, separating leading/trailing punctuation so `للجفاف؟؟؟؟` becomes
    // `["للجفاف", "؟؟؟؟"]` and reverses cleanly to `"؟؟؟؟ للجفاف"` (putting `؟؟؟؟` on the left!)
    let mut raw_tokens: Vec<String> = Vec::new();
    for word in logical_line.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        let mut s = 0;
        let mut e = chars.len();
        let mut lead = String::new();
        while s < e && is_splittable_punct(chars[s]) {
            lead.push(mirror_punct(chars[s]));
            s += 1;
        }
        let mut trail = String::new();
        while e > s && is_splittable_punct(chars[e - 1]) {
            trail.push(mirror_punct(chars[e - 1]));
            e -= 1;
        }
        if !lead.is_empty() {
            raw_tokens.push(lead);
        }
        if s < e {
            raw_tokens.push(chars[s..e].iter().collect());
        }
        if !trail.is_empty() {
            let t: String = trail.chars().rev().collect();
            raw_tokens.push(t);
        }
    }

    // Group consecutive LTR tokens (English words / numbers) so `(Oral Rehydration Therapy)` stays LTR!
    let mut groups: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw_tokens.len() {
        if is_ltr_token(&raw_tokens[i]) {
            let mut ltr_phrase = raw_tokens[i].clone();
            i += 1;
            while i < raw_tokens.len() && is_ltr_token(&raw_tokens[i]) {
                ltr_phrase.push(' ');
                ltr_phrase.push_str(&raw_tokens[i]);
                i += 1;
            }
            groups.push(ltr_phrase);
        } else {
            groups.push(raw_tokens[i].clone());
            i += 1;
        }
    }

    groups.reverse();
    groups.join(" ")
}

fn is_splittable_punct(c: char) -> bool {
    matches!(
        c,
        '؟' | '?' | '!' | '.' | ',' | '،' | '؛' | ';' | ':' | '(' | ')' | '[' | ']' | '"' | '«' | '»'
    )
}

fn mirror_punct(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '«' => '»',
        '»' => '«',
        _ => c,
    }
}

fn is_ltr_token(tok: &str) -> bool {
    !contains_arabic(tok) && tok.chars().any(|c| c.is_ascii_alphanumeric())
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Zero-bloat HTTPS/HTTP binary client using native Windows WinHTTP (automatic TLS 1.3 & system proxy).
pub(crate) fn winhttp_request_bytes(
    host: &str,
    port: u16,
    https: bool,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    extra_headers: &[&str],
) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    unsafe {
        use std::ptr;
        use windows_sys::Win32::Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WinHttpCloseHandle,
            WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
            WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        };

        let ua = to_wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64) RustPDF/6.0");
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHTTP failed to initialize session.".to_string());
        }

        let host_w = to_wide(host);
        let h_connect = WinHttpConnect(h_session, host_w.as_ptr(), port, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {host}:{port}."));
        }

        let verb_w = to_wide(method);
        let path_w = to_wide(path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpOpenRequest(
            h_connect,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Failed opening HTTP request.".to_string());
        }

        let mut hdr_buf = String::new();
        if body.is_some() {
            hdr_buf.push_str("Content-Type: application/json\r\n");
        }
        for h in extra_headers {
            hdr_buf.push_str(h);
            hdr_buf.push_str("\r\n");
        }
        let headers_w = if !hdr_buf.is_empty() {
            Some(to_wide(&hdr_buf))
        } else {
            None
        };
        let (hdr_ptr, hdr_len) = match &headers_w {
            Some(h) => (h.as_ptr(), (h.len() - 1) as u32),
            None => (ptr::null(), 0),
        };
        let (body_ptr, body_len) = match body {
            Some(b) => (b.as_ptr() as *const _, b.len() as u32),
            None => (ptr::null(), 0),
        };

        let sent = WinHttpSendRequest(
            h_req,
            hdr_ptr,
            hdr_len,
            body_ptr as *mut _,
            body_len,
            body_len,
            0,
        );
        if sent == 0 || WinHttpReceiveResponse(h_req, ptr::null_mut()) == 0 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!(
                "Network request to {host} failed. Check your internet connection or API settings."
            ));
        }

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(h_req, chunk.as_mut_ptr() as *mut _, avail, &mut read) == 0
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..read as usize]);
            if out.len() > 4_000_000 {
                break;
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        Ok(out)
    }
    #[cfg(not(windows))]
    {
        let _ = (host, port, https, method, path, body, extra_headers);
        Err("Native WinHTTP client is available on Windows.".to_string())
    }
}

/// Zero-bloat HTTPS/HTTP UTF-8 client using native Windows WinHTTP.
pub(crate) fn winhttp_request(
    host: &str,
    port: u16,
    https: bool,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    extra_headers: &[&str],
) -> Result<String, String> {
    let bytes = winhttp_request_bytes(host, port, https, method, path, body, extra_headers)?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

fn english_word_score(text: &str) -> usize {
    const COMMON: &[&str] = &[
        "the", "and", "of", "to", "in", "is", "for", "that", "with", "as", "on", "are", "be",
        "by", "or", "from", "this", "an", "it", "not", "can", "will", "which", "their", "more",
        "well", "being", "body", "health", "mental", "social", "physical", "emotional", "proper",
        "process", "people", "education", "personal", "values", "purpose", "meaning", "society",
        "within", "effectively", "interact", "function", "functioning", "psychological", "beliefs",
        "spiritual", "skills", "knowledge", "attitudes", "behavior", "disease", "medical", "study",
    ];
    let mut score = 0usize;
    for raw in text.split(|c: char| !c.is_ascii_alphabetic()) {
        let w = raw.to_ascii_lowercase();
        if w.len() < 2 {
            continue;
        }
        if COMMON.contains(&w.as_str()) {
            score += 4;
        } else if w.ends_with("ing")
            || w.ends_with("tion")
            || w.ends_with("ment")
            || w.ends_with("ness")
            || w.ends_with("able")
            || w.ends_with("ical")
            || w.ends_with("ive")
            || w.ends_with("ly")
        {
            score += 2;
        }
    }
    score
}

/// Reverses each Latin line of backwards-exported PDF text (common in RTL PowerPoint exports).
pub fn fix_reversed_latin_text(text: &str) -> String {
    text.lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || contains_arabic(trimmed) {
                return line.to_string();
            }
            trimmed.chars().rev().collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Detects backwards-character Latin snippets like `"ydob eht fo gninoitcnuf reporP"`.
pub fn looks_reversed_latin(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 5 || contains_arabic(trimmed) {
        return false;
    }
    let latin_count = trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if latin_count < 4 {
        return false;
    }
    let fwd = english_word_score(trimmed);
    let rev_text = fix_reversed_latin_text(trimmed);
    let rev = english_word_score(&rev_text);
    let starts_punct_ends_cap = (trimmed.starts_with('.') || trimmed.starts_with('-'))
        && trimmed
            .chars()
            .rev()
            .find(|c| c.is_ascii_alphabetic())
            .is_some_and(|c| c.is_ascii_uppercase());
    rev > fwd + 1 || (rev > fwd && starts_punct_ends_cap)
}

#[cfg(test)]
mod reversed_tests {
    use super::*;

    #[test]
    fn detects_and_fixes_reversed_pdf_english() {
        let broken = "ydob eht fo gninoitcnuf reporP";
        assert!(looks_reversed_latin(broken));
        assert_eq!(fix_reversed_latin_text(broken), "Proper functioning of the body");
        assert!(!looks_reversed_latin("Proper functioning of the body"));
    }
}
