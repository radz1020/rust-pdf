use pdfium_render::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

const PAGE_W: f32 = 595.0; // A4 width in pt
const PAGE_H: f32 = 842.0; // A4 height in pt
const MARGIN_X: f32 = 54.0;
const MARGIN_TOP: f32 = 56.0;
const MARGIN_BOT: f32 = 54.0;

#[derive(Debug, Clone)]
enum DocBlock {
    Heading { level: u8, text: String },
    Paragraph { text: String, bold: bool, italic: bool, bullet: bool },
    CodeBlock(String),
    HorizontalRule,
    Image(Vec<u8>),
}

pub fn is_document_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            e.eq_ignore_ascii_case("docx")
                || e.eq_ignore_ascii_case("md")
                || e.eq_ignore_ascii_case("markdown")
                || e.eq_ignore_ascii_case("txt")
        })
        .unwrap_or(false)
}

pub fn load_document_as_pdf<'a>(
    pdfium: &'a Pdfium,
    path: &Path,
) -> Result<PdfDocument<'a>, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let blocks = match ext.as_str() {
        "docx" => parse_docx(path)?,
        "md" | "markdown" => parse_markdown(path)?,
        "txt" => parse_plain_text(path)?,
        _ => return Err(format!("Unsupported document format: .{ext}")),
    };

    render_blocks_to_pdfium(pdfium, &blocks)
}

fn parse_docx(path: &Path) -> Result<Vec<DocBlock>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open DOCX: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid DOCX archive: {e}"))?;

    let mut xml = String::new();
    {
        let mut entry = archive
            .by_name("word/document.xml")
            .map_err(|_| "Missing word/document.xml inside DOCX".to_string())?;
        entry
            .read_to_string(&mut xml)
            .map_err(|e| format!("Failed reading DOCX XML: {e}"))?;
    }

    // Load relationship map for embedded images (word/_rels/document.xml.rels)
    let mut rels = std::collections::HashMap::<String, String>::new();
    if let Ok(mut rel_entry) = archive.by_name("word/_rels/document.xml.rels") {
        let mut rel_xml = String::new();
        if rel_entry.read_to_string(&mut rel_xml).is_ok() {
            let mut r = Reader::from_str(&rel_xml);
            loop {
                match r.read_event() {
                    Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                        let ename = e.name();
                        if local_name(ename.as_ref()) == "Relationship" {
                            let mut id = None;
                            let mut target = None;
                            for a in e.attributes().flatten() {
                                let k = local_name(a.key.as_ref());
                                if k == "Id" {
                                    id = Some(a.value.into_owned());
                                } else if k == "Target" {
                                    target = Some(a.value.into_owned());
                                }
                            }
                            if let (Some(i), Some(t)) = (id, target) {
                                rels.insert(i, t);
                            }
                        }
                    }
                    Ok(Event::Eof) | Err(_) => break,
                    _ => {}
                }
            }
        }
    }

    let mut blocks = Vec::new();
    let mut reader = Reader::from_str(&xml);
    let mut in_p = false;
    let mut in_t = false;
    let mut cur_text = String::new();
    let mut cur_heading: Option<u8> = None;
    let mut cur_bold = false;
    let mut cur_italic = false;
    let mut cur_bullet = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ename = e.name();
                match local_name(ename.as_ref()) {
                    "p" => {
                        in_p = true;
                        cur_text.clear();
                        cur_heading = None;
                        cur_bold = false;
                        cur_italic = false;
                        cur_bullet = false;
                    }
                    "t" if in_p => in_t = true,
                    "numPr" if in_p => cur_bullet = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let ename = e.name();
                match local_name(ename.as_ref()) {
                    "pStyle" if in_p => {
                        for a in e.attributes().flatten() {
                            if local_name(a.key.as_ref()) == "val" {
                                let v = a.value.as_ref().to_ascii_lowercase();
                                if v.contains("heading1") || v == "title" {
                                    cur_heading = Some(1);
                                } else if v.contains("heading2") || v == "subtitle" {
                                    cur_heading = Some(2);
                                } else if v.contains("heading3") || v.contains("heading") {
                                    cur_heading = Some(3);
                                } else if v.contains("list") {
                                    cur_bullet = true;
                                }
                            }
                        }
                    }
                    "b" if in_p => cur_bold = true,
                    "i" if in_p => cur_italic = true,
                    "br" if in_p => cur_text.push('\n'),
                    "tab" if in_p => cur_text.push_str("    "),
                    "blip" => {
                        for a in e.attributes().flatten() {
                            if local_name(a.key.as_ref()) == "embed" {
                                let rid = a.value.into_owned();
                                if let Some(target) = rels.get(&rid) {
                                    let media_path = format!("word/{}", target.trim_start_matches('/'));
                                    if let Ok(mut mf) = archive.by_name(&media_path) {
                                        let mut bytes = Vec::new();
                                        if mf.read_to_end(&mut bytes).is_ok() && !bytes.is_empty() {
                                            blocks.push(DocBlock::Image(bytes));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_t => {
                cur_text.push_str(&t.into_inner());
            }
            Ok(Event::GeneralRef(r)) if in_t => {
                cur_text.push_str(resolve_entity(r.as_ref()));
            }
            Ok(Event::End(e)) => {
                let ename = e.name();
                match local_name(ename.as_ref()) {
                    "t" => in_t = false,
                    "p" if in_p => {
                        in_p = false;
                        let trimmed = cur_text.trim().to_string();
                        if !trimmed.is_empty() {
                            if let Some(level) = cur_heading {
                                blocks.push(DocBlock::Heading {
                                    level,
                                    text: trimmed,
                                });
                            } else {
                                blocks.push(DocBlock::Paragraph {
                                    text: trimmed,
                                    bold: cur_bold,
                                    italic: cur_italic,
                                    bullet: cur_bullet,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    if blocks.is_empty() {
        blocks.push(DocBlock::Paragraph {
            text: "(Empty DOCX document)".to_string(),
            bold: false,
            italic: true,
            bullet: false,
        });
    }
    Ok(blocks)
}

fn parse_markdown(path: &Path) -> Result<Vec<DocBlock>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read Markdown: {e}"))?;
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_buf = String::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                blocks.push(DocBlock::CodeBlock(std::mem::take(&mut code_buf)));
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push(DocBlock::HorizontalRule);
        } else if let Some(rest) = trimmed.strip_prefix("### ") {
            blocks.push(DocBlock::Heading {
                level: 3,
                text: strip_md_inline(rest),
            });
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            blocks.push(DocBlock::Heading {
                level: 2,
                text: strip_md_inline(rest),
            });
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            blocks.push(DocBlock::Heading {
                level: 1,
                text: strip_md_inline(rest),
            });
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            blocks.push(DocBlock::Paragraph {
                text: strip_md_inline(rest),
                bold: false,
                italic: false,
                bullet: true,
            });
        } else {
            blocks.push(DocBlock::Paragraph {
                text: strip_md_inline(trimmed),
                bold: false,
                italic: false,
                bullet: false,
            });
        }
    }

    if in_code && !code_buf.is_empty() {
        blocks.push(DocBlock::CodeBlock(code_buf));
    }
    if blocks.is_empty() {
        blocks.push(DocBlock::Paragraph {
            text: "(Empty Markdown file)".to_string(),
            bold: false,
            italic: true,
            bullet: false,
        });
    }
    Ok(blocks)
}

fn parse_plain_text(path: &Path) -> Result<Vec<DocBlock>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read text file: {e}"))?;
    let mut blocks = Vec::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            blocks.push(DocBlock::Paragraph {
                text: " ".to_string(),
                bold: false,
                italic: false,
                bullet: false,
            });
        } else {
            blocks.push(DocBlock::Paragraph {
                text: line.to_string(),
                bold: false,
                italic: false,
                bullet: false,
            });
        }
    }
    if blocks.is_empty() {
        blocks.push(DocBlock::Paragraph {
            text: "(Empty text file)".to_string(),
            bold: false,
            italic: true,
            bullet: false,
        });
    }
    Ok(blocks)
}

fn render_blocks_to_pdfium<'a>(
    pdfium: &'a Pdfium,
    blocks: &[DocBlock],
) -> Result<PdfDocument<'a>, String> {
    let mut doc = pdfium
        .create_new_pdf()
        .map_err(|e| format!("Failed creating PDF for document: {e}"))?;

    let font_reg = doc.fonts_mut().helvetica();
    let font_bold = doc.fonts_mut().helvetica_bold();
    let font_italic = doc.fonts_mut().helvetica_oblique();
    let font_mono = doc.fonts_mut().courier();

    let content_w = PAGE_W - MARGIN_X * 2.0;
    let mut page_idx = 0i32;
    let mut cursor_y = MARGIN_TOP;

    doc.pages_mut()
        .create_page_at_end(PdfPagePaperSize::Custom(
            PdfPoints::new(PAGE_W),
            PdfPoints::new(PAGE_H),
        ))
        .map_err(|e| format!("Failed creating page: {e}"))?;

    let ensure_space = |doc: &mut PdfDocument<'a>,
                        page_idx: &mut i32,
                        cursor_y: &mut f32,
                        needed: f32|
     -> Result<(), String> {
        if *cursor_y + needed > PAGE_H - MARGIN_BOT {
            if let Ok(mut old_p) = doc.pages().get(*page_idx) {
                let _ = old_p.regenerate_content();
            }
            doc.pages_mut()
                .create_page_at_end(PdfPagePaperSize::Custom(
                    PdfPoints::new(PAGE_W),
                    PdfPoints::new(PAGE_H),
                ))
                .map_err(|e| format!("Failed creating next page: {e}"))?;
            *page_idx += 1;
            *cursor_y = MARGIN_TOP;
        }
        Ok(())
    };

    for block in blocks {
        match block {
            DocBlock::Heading { level, text } => {
                let (fsize, col, gap_before) = match level {
                    1 => (22.0, PdfColor::new(234, 88, 12, 255), 14.0),
                    2 => (16.5, PdfColor::new(30, 41, 59, 255), 11.0),
                    _ => (13.5, PdfColor::new(51, 65, 85, 255), 8.0),
                };
                cursor_y += gap_before;
                let lines = wrap_lines(text, content_w, fsize);
                for line in lines {
                    ensure_space(&mut doc, &mut page_idx, &mut cursor_y, fsize * 1.4)?;
                    cursor_y += fsize * 1.3;
                    let pdf_y = PAGE_H - cursor_y;
                    let mut tobj = PdfPageTextObject::new(&doc, &line, font_bold, PdfPoints::new(fsize))
                        .map_err(|e| format!("Text error: {e}"))?;
                    let _ = tobj.set_fill_color(col);
                    let _ = tobj.translate(PdfPoints::new(MARGIN_X), PdfPoints::new(pdf_y));
                    if let Ok(mut page) = doc.pages().get(page_idx) {
                        let _ = page.objects_mut().add_text_object(tobj);
                    }
                }
                cursor_y += 5.0;
            }
            DocBlock::Paragraph {
                text,
                bold,
                italic,
                bullet,
            } => {
                let fsize = 11.2;
                let font = if *bold {
                    font_bold
                } else if *italic {
                    font_italic
                } else {
                    font_reg
                };
                let indent = if *bullet { 16.0 } else { 0.0 };
                let display = if *bullet {
                    format!("•  {text}")
                } else {
                    text.clone()
                };
                let lines = wrap_lines(&display, content_w - indent, fsize);
                for line in lines {
                    ensure_space(&mut doc, &mut page_idx, &mut cursor_y, fsize * 1.5)?;
                    cursor_y += fsize * 1.42;
                    let pdf_y = PAGE_H - cursor_y;
                    let mut tobj = PdfPageTextObject::new(&doc, &line, font, PdfPoints::new(fsize))
                        .map_err(|e| format!("Text error: {e}"))?;
                    let _ = tobj.set_fill_color(PdfColor::new(28, 32, 42, 255));
                    let _ = tobj.translate(PdfPoints::new(MARGIN_X + indent), PdfPoints::new(pdf_y));
                    if let Ok(mut page) = doc.pages().get(page_idx) {
                        let _ = page.objects_mut().add_text_object(tobj);
                    }
                }
                cursor_y += 4.5;
            }
            DocBlock::CodeBlock(code) => {
                let fsize = 9.5;
                let lines: Vec<String> = code
                    .lines()
                    .flat_map(|l| wrap_lines(l, content_w - 20.0, fsize))
                    .collect();
                let block_h = (lines.len() as f32 * fsize * 1.35 + 14.0).min(PAGE_H - 120.0);
                ensure_space(&mut doc, &mut page_idx, &mut cursor_y, block_h + 8.0)?;
                let box_top = PAGE_H - cursor_y;
                let box_bot = (box_top - block_h).max(MARGIN_BOT);
                let bg = PdfRect::new(
                    PdfPoints::new(box_bot),
                    PdfPoints::new(MARGIN_X),
                    PdfPoints::new(box_top),
                    PdfPoints::new(PAGE_W - MARGIN_X),
                );
                if let Ok(rect_obj) = PdfPagePathObject::new_rect(
                    &doc,
                    bg,
                    Some(PdfColor::new(210, 216, 226, 255)),
                    Some(PdfPoints::new(0.75)),
                    Some(PdfColor::new(244, 246, 250, 255)),
                ) {
                    if let Ok(mut page) = doc.pages().get(page_idx) {
                        let _ = page.objects_mut().add_path_object(rect_obj);
                    }
                }
                cursor_y += 6.0;
                for line in lines {
                    if cursor_y + fsize * 1.4 > PAGE_H - MARGIN_BOT {
                        break;
                    }
                    cursor_y += fsize * 1.35;
                    let pdf_y = PAGE_H - cursor_y;
                    if let Ok(mut tobj) =
                        PdfPageTextObject::new(&doc, &line, font_mono, PdfPoints::new(fsize))
                    {
                        let _ = tobj.set_fill_color(PdfColor::new(30, 41, 59, 255));
                        let _ = tobj.translate(PdfPoints::new(MARGIN_X + 10.0), PdfPoints::new(pdf_y));
                        if let Ok(mut page) = doc.pages().get(page_idx) {
                            let _ = page.objects_mut().add_text_object(tobj);
                        }
                    }
                }
                cursor_y += 12.0;
            }
            DocBlock::HorizontalRule => {
                ensure_space(&mut doc, &mut page_idx, &mut cursor_y, 18.0)?;
                cursor_y += 8.0;
                let py = PAGE_H - cursor_y;
                if let Ok(line) = PdfPagePathObject::new_line(
                    &doc,
                    PdfPoints::new(MARGIN_X),
                    PdfPoints::new(py),
                    PdfPoints::new(PAGE_W - MARGIN_X),
                    PdfPoints::new(py),
                    PdfColor::new(203, 213, 225, 255),
                    PdfPoints::new(1.0),
                ) {
                    if let Ok(mut page) = doc.pages().get(page_idx) {
                        let _ = page.objects_mut().add_path_object(line);
                    }
                }
                cursor_y += 10.0;
            }
            DocBlock::Image(bytes) => {
                if let Ok(dyn_img) = image::load_from_memory(bytes) {
                    let iw = dyn_img.width().max(1) as f32;
                    let ih = dyn_img.height().max(1) as f32;
                    let scale = (content_w / iw).min(320.0 / ih).min(0.75);
                    let w_pt = (iw * scale).max(40.0);
                    let h_pt = (ih * scale).max(40.0);
                    ensure_space(&mut doc, &mut page_idx, &mut cursor_y, h_pt + 16.0)?;
                    cursor_y += h_pt + 8.0;
                    let pdf_y = (PAGE_H - cursor_y).max(MARGIN_BOT);
                    if let Ok(mut img_obj) = PdfPageImageObject::new_with_size(
                        &doc,
                        &dyn_img,
                        PdfPoints::new(w_pt),
                        PdfPoints::new(h_pt),
                    ) {
                        let _ = img_obj.translate(PdfPoints::new(MARGIN_X), PdfPoints::new(pdf_y));
                        if let Ok(mut page) = doc.pages().get(page_idx) {
                            let _ = page.objects_mut().add_image_object(img_obj);
                        }
                    }
                    cursor_y += 8.0;
                }
            }
        }
    }

    if let Ok(mut last_p) = doc.pages().get(page_idx) {
        let _ = last_p.regenerate_content();
    }

    Ok(doc)
}

fn wrap_lines(text: &str, max_width_pt: f32, font_size: f32) -> Vec<String> {
    let avg_w = (font_size * 0.53).max(3.5);
    let max_chars = ((max_width_pt / avg_w).floor() as usize).max(16);
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut cur = String::new();
        for w in raw.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(w);
            } else if cur.chars().count() + 1 + w.chars().count() <= max_chars {
                cur.push(' ');
                cur.push_str(w);
            } else {
                out.push(std::mem::take(&mut cur));
                cur.push_str(w);
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn strip_md_inline(s: &str) -> String {
    s.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

fn local_name(full: &str) -> &str {
    match full.rfind(':') {
        Some(pos) => &full[pos + 1..],
        None => full,
    }
}

fn resolve_entity(name: &str) -> &str {
    match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => "",
    }
}
