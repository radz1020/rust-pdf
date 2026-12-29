use pdfium_render::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

const EMU_PER_PT: f32 = 12_700.0;

#[derive(Debug, Clone)]
struct SlideParagraph {
    text: String,
    font_size: f32,
    bold: bool,
    italic: bool,
    color: [u8; 3],
    is_bullet: bool,
}

#[derive(Debug, Clone)]
struct SlideTextBox {
    x_pt: f32,
    y_pt: f32,
    w_pt: f32,
    h_pt: f32,
    fill_rgb: Option<[u8; 3]>,
    paragraphs: Vec<SlideParagraph>,
}

#[derive(Debug, Clone)]
struct SlideImage {
    x_pt: f32,
    y_pt: f32,
    w_pt: f32,
    h_pt: f32,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct ParsedSlide {
    bg_rgb: Option<[u8; 3]>,
    text_boxes: Vec<SlideTextBox>,
    images: Vec<SlideImage>,
    notes: String,
}

#[derive(Debug, Clone)]
struct ParsedDeck {
    width_pt: f32,
    height_pt: f32,
    slides: Vec<ParsedSlide>,
}

pub fn is_presentation_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            e.eq_ignore_ascii_case("pptx")
                || e.eq_ignore_ascii_case("odp")
                || e.eq_ignore_ascii_case("ppt")
        })
        .unwrap_or(false)
}

pub fn load_presentation_as_pdf<'a>(
    pdfium: &'a Pdfium,
    path: &Path,
) -> Result<(PdfDocument<'a>, Vec<String>), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "ppt" {
        return Err(
            "Legacy binary .ppt format requires PowerPoint/LibreOffice conversion. Save as .pptx or .pdf to open natively in Rust PDF."
                .to_string(),
        );
    }

    let deck = match ext.as_str() {
        "pptx" => parse_pptx(path)?,
        "odp" => parse_odp(path)?,
        _ => return Err(format!("Unsupported presentation format: .{ext}")),
    };

    render_deck_to_pdfium(pdfium, &deck)
}

fn read_zip_string<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Option<String> {
    let mut f = archive.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

fn read_zip_bytes<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Option<Vec<u8>> {
    let mut f = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn parse_rels(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if local_name(e.name().as_ref()) == "Relationship" {
                    let mut id = None;
                    let mut target = None;
                    for attr in e.attributes().flatten() {
                        let k = local_name(attr.key.as_ref());
                        let v = attr.value.into_owned();
                        if k == "Id" {
                            id = Some(v);
                        } else if k == "Target" {
                            target = Some(v);
                        }
                    }
                    if let (Some(i), Some(t)) = (id, target) {
                        map.insert(i, t);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    map
}

fn resolve_ooxml_target(base_dir: &str, target: &str) -> String {
    let clean = target.trim_start_matches('/');
    if target.starts_with('/') {
        return clean.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn parse_pptx(path: &Path) -> Result<ParsedDeck, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open PPTX: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid PPTX archive: {e}"))?;

    let mut width_pt = 960.0f32;
    let mut height_pt = 540.0f32;
    let mut ordered_rids: Vec<String> = Vec::new();

    if let Some(pres_xml) = read_zip_string(&mut archive, "ppt/presentation.xml") {
        let mut reader = Reader::from_str(&pres_xml);
        loop {
            match reader.read_event() {
                Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                    let ename = e.name();
                    let lname = local_name(ename.as_ref());
                    if lname == "sldSz" {
                        for attr in e.attributes().flatten() {
                            let k = local_name(attr.key.as_ref());
                            let v = attr.value.as_ref();
                            if k == "cx" {
                                if let Ok(emu) = v.parse::<f32>() {
                                    width_pt = (emu / EMU_PER_PT).clamp(200.0, 2000.0);
                                }
                            } else if k == "cy" {
                                if let Ok(emu) = v.parse::<f32>() {
                                    height_pt = (emu / EMU_PER_PT).clamp(150.0, 1500.0);
                                }
                            }
                        }
                    } else if lname == "sldId" {
                        for attr in e.attributes().flatten() {
                            let raw_k = attr.key.as_ref();
                            if local_name(raw_k) == "id" && raw_k.contains(':') {
                                ordered_rids.push(attr.value.into_owned());
                            }
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }

    let pres_rels = read_zip_string(&mut archive, "ppt/_rels/presentation.xml.rels")
        .map(|s| parse_rels(&s))
        .unwrap_or_default();

    let mut slide_paths: Vec<String> = ordered_rids
        .iter()
        .filter_map(|rid| pres_rels.get(rid))
        .map(|t| resolve_ooxml_target("ppt", t))
        .collect();

    if slide_paths.is_empty() {
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                if let Ok(name) = entry.name() {
                    let name = name.into_owned();
                    if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                        slide_paths.push(name);
                    }
                }
            }
        }
        slide_paths.sort_by_key(|s| extract_trailing_num(s));
    }

    if slide_paths.is_empty() {
        return Err("No slides found in this PPTX file.".to_string());
    }

    let mut slides = Vec::with_capacity(slide_paths.len());
    for spath in slide_paths {
        let Some(slide_xml) = read_zip_string(&mut archive, &spath) else {
            continue;
        };
        let fname = spath.rsplit('/').next().unwrap_or("slide1.xml");
        let rels_path = format!("ppt/slides/_rels/{fname}.rels");
        let rels = read_zip_string(&mut archive, &rels_path)
            .map(|s| parse_rels(&s))
            .unwrap_or_default();

        let mut notes = String::new();
        for target in rels.values() {
            if target.contains("notesSlide") {
                let npath = resolve_ooxml_target("ppt/slides", target);
                if let Some(nxml) = read_zip_string(&mut archive, &npath) {
                    notes = extract_pptx_notes_text(&nxml);
                }
                break;
            }
        }

        let parsed = parse_pptx_slide(&slide_xml, &rels, &mut archive, width_pt, height_pt, notes);
        slides.push(parsed);
    }

    Ok(ParsedDeck {
        width_pt,
        height_pt,
        slides,
    })
}

fn parse_pptx_slide<R: Read + std::io::Seek>(
    xml: &str,
    rels: &HashMap<String, String>,
    archive: &mut ZipArchive<R>,
    slide_w: f32,
    slide_h: f32,
    notes: String,
) -> ParsedSlide {
    let mut reader = Reader::from_str(xml);

    let mut bg_rgb: Option<[u8; 3]> = None;
    let mut text_boxes: Vec<SlideTextBox> = Vec::new();
    let mut images: Vec<SlideImage> = Vec::new();

    let mut in_bg = false;
    let mut in_sp = false;
    let mut in_pic = false;
    let mut in_sp_pr = false;
    let mut in_tx_body = false;
    let mut in_p = false;
    let mut in_r = false;
    let mut in_r_pr = false;
    let mut in_t = false;
    let mut in_solid_fill = false;

    let mut cur_x: Option<f32> = None;
    let mut cur_y: Option<f32> = None;
    let mut cur_w: Option<f32> = None;
    let mut cur_h: Option<f32> = None;
    let mut cur_ph_type: String = String::new();
    let mut cur_shape_fill: Option<[u8; 3]> = None;
    let mut cur_pic_rid: Option<String> = None;

    let mut cur_paras: Vec<SlideParagraph> = Vec::new();
    let mut cur_p_text = String::new();
    let mut cur_p_bullet = false;
    let mut cur_p_size: Option<f32> = None;
    let mut cur_p_bold = false;
    let mut cur_p_italic = false;
    let mut cur_p_color: Option<[u8; 3]> = None;

    let mut cur_r_size: Option<f32> = None;
    let mut cur_r_bold = false;
    let mut cur_r_italic = false;
    let mut cur_r_color: Option<[u8; 3]> = None;

    let mut body_slot_idx = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                match tag {
                    "bg" => in_bg = true,
                    "sp" => {
                        in_sp = true;
                        cur_x = None;
                        cur_y = None;
                        cur_w = None;
                        cur_h = None;
                        cur_ph_type.clear();
                        cur_shape_fill = None;
                        cur_paras.clear();
                    }
                    "pic" => {
                        in_pic = true;
                        cur_x = None;
                        cur_y = None;
                        cur_w = None;
                        cur_h = None;
                        cur_pic_rid = None;
                    }
                    "spPr" => in_sp_pr = true,
                    "txBody" => in_tx_body = true,
                    "p" if in_tx_body => {
                        in_p = true;
                        cur_p_text.clear();
                        cur_p_bullet = false;
                        cur_p_size = None;
                        cur_p_bold = false;
                        cur_p_italic = false;
                        cur_p_color = None;
                    }
                    "r" if in_p => {
                        in_r = true;
                        cur_r_size = None;
                        cur_r_bold = false;
                        cur_r_italic = false;
                        cur_r_color = None;
                    }
                    "rPr" if in_r => {
                        in_r_pr = true;
                        parse_run_props(&e, &mut cur_r_size, &mut cur_r_bold, &mut cur_r_italic);
                    }
                    "t" if in_r => in_t = true,
                    "solidFill" => in_solid_fill = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                match tag {
                    "ph" if in_sp => {
                        for a in e.attributes().flatten() {
                            if local_name(a.key.as_ref()) == "type" {
                                cur_ph_type = a.value.into_owned();
                            }
                        }
                    }
                    "off" if (in_sp || in_pic) && in_sp_pr => {
                        for a in e.attributes().flatten() {
                            let k = local_name(a.key.as_ref());
                            let v = a.value.as_ref();
                            if k == "x" {
                                cur_x = v.parse::<f32>().ok().map(|n| n / EMU_PER_PT);
                            } else if k == "y" {
                                cur_y = v.parse::<f32>().ok().map(|n| n / EMU_PER_PT);
                            }
                        }
                    }
                    "ext" if (in_sp || in_pic) && in_sp_pr => {
                        for a in e.attributes().flatten() {
                            let k = local_name(a.key.as_ref());
                            let v = a.value.as_ref();
                            if k == "cx" {
                                cur_w = v.parse::<f32>().ok().map(|n| n / EMU_PER_PT);
                            } else if k == "cy" {
                                cur_h = v.parse::<f32>().ok().map(|n| n / EMU_PER_PT);
                            }
                        }
                    }
                    "blip" if in_pic => {
                        for a in e.attributes().flatten() {
                            if local_name(a.key.as_ref()) == "embed" {
                                cur_pic_rid = Some(a.value.into_owned());
                            }
                        }
                    }
                    "rPr" if in_r => {
                        parse_run_props(&e, &mut cur_r_size, &mut cur_r_bold, &mut cur_r_italic);
                    }
                    "buChar" | "buAutoNum" if in_p => {
                        cur_p_bullet = true;
                    }
                    "srgbClr" if in_solid_fill => {
                        if let Some(rgb) = parse_srgb_attr(&e) {
                            if in_bg {
                                bg_rgb = Some(rgb);
                            } else if in_r_pr {
                                cur_r_color = Some(rgb);
                            } else if in_sp_pr && in_sp && !in_tx_body {
                                cur_shape_fill = Some(rgb);
                            }
                        }
                    }
                    "br" if in_p => {
                        cur_p_text.push('\n');
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_t => {
                cur_p_text.push_str(&unescape_xml(&t.into_inner()));
            }
            Ok(Event::GeneralRef(r)) if in_t => {
                cur_p_text.push_str(resolve_xml_entity(r.as_ref()));
            }
            Ok(Event::End(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                match tag {
                    "bg" => in_bg = false,
                    "solidFill" => in_solid_fill = false,
                    "t" => in_t = false,
                    "rPr" => in_r_pr = false,
                    "r" if in_r => {
                        in_r = false;
                        if cur_p_size.is_none() && cur_r_size.is_some() {
                            cur_p_size = cur_r_size;
                        }
                        if cur_r_bold {
                            cur_p_bold = true;
                        }
                        if cur_r_italic {
                            cur_p_italic = true;
                        }
                        if cur_p_color.is_none() && cur_r_color.is_some() {
                            cur_p_color = cur_r_color;
                        }
                    }
                    "p" if in_p => {
                        in_p = false;
                        let trimmed = cur_p_text.trim().to_string();
                        if !trimmed.is_empty() {
                            let is_title = cur_ph_type == "title" || cur_ph_type == "ctrTitle";
                            let default_sz = if is_title {
                                32.0
                            } else if cur_ph_type == "subTitle" {
                                20.0
                            } else {
                                18.0
                            };
                            let default_col = match bg_rgb {
                                Some([r, g, b]) if (r as u16 + g as u16 + b as u16) < 360 => {
                                    [245, 245, 248]
                                }
                                _ => [28, 32, 42],
                            };
                            cur_paras.push(SlideParagraph {
                                text: trimmed,
                                font_size: cur_p_size.unwrap_or(default_sz).clamp(9.0, 64.0),
                                bold: cur_p_bold || is_title,
                                italic: cur_p_italic,
                                color: cur_p_color.unwrap_or(default_col),
                                is_bullet: cur_p_bullet
                                    || (cur_ph_type == "body" && !is_title && !cur_paras.is_empty()),
                            });
                        }
                    }
                    "txBody" => in_tx_body = false,
                    "spPr" => in_sp_pr = false,
                    "sp" if in_sp => {
                        in_sp = false;
                        if !cur_paras.is_empty() || cur_shape_fill.is_some() {
                            let (dx, dy, dw, dh) = default_placeholder_box(
                                &cur_ph_type,
                                slide_w,
                                slide_h,
                                &mut body_slot_idx,
                            );
                            text_boxes.push(SlideTextBox {
                                x_pt: cur_x.unwrap_or(dx),
                                y_pt: cur_y.unwrap_or(dy),
                                w_pt: cur_w.unwrap_or(dw).max(60.0),
                                h_pt: cur_h.unwrap_or(dh).max(24.0),
                                fill_rgb: cur_shape_fill,
                                paragraphs: std::mem::take(&mut cur_paras),
                            });
                        }
                    }
                    "pic" if in_pic => {
                        in_pic = false;
                        if let Some(rid) = cur_pic_rid.take() {
                            if let Some(target) = rels.get(&rid) {
                                let media_path = resolve_ooxml_target("ppt/slides", target);
                                if let Some(bytes) = read_zip_bytes(archive, &media_path) {
                                    images.push(SlideImage {
                                        x_pt: cur_x.unwrap_or(slide_w * 0.1),
                                        y_pt: cur_y.unwrap_or(slide_h * 0.2),
                                        w_pt: cur_w.unwrap_or(slide_w * 0.4).max(32.0),
                                        h_pt: cur_h.unwrap_or(slide_h * 0.4).max(32.0),
                                        bytes,
                                    });
                                }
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

    ParsedSlide {
        bg_rgb,
        text_boxes,
        images,
        notes,
    }
}

fn parse_odp(path: &Path) -> Result<ParsedDeck, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open ODP: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ODP archive: {e}"))?;
    let content = read_zip_string(&mut archive, "content.xml")
        .ok_or_else(|| "Missing content.xml in ODP file".to_string())?;

    let width_pt = 960.0f32;
    let height_pt = 540.0f32;
    let mut slides: Vec<ParsedSlide> = Vec::new();

    let mut reader = Reader::from_str(&content);
    let mut in_page = false;
    let mut in_notes = false;
    let mut in_frame = false;
    let mut in_p = false;

    let mut cur_boxes: Vec<SlideTextBox> = Vec::new();
    let mut cur_images: Vec<SlideImage> = Vec::new();
    let mut cur_notes = String::new();

    let mut fx = 60.0f32;
    let mut fy = 60.0f32;
    let mut fw = 840.0f32;
    let mut fh = 120.0f32;
    let mut cur_paras: Vec<SlideParagraph> = Vec::new();
    let mut cur_text = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                match tag {
                    "page" => {
                        in_page = true;
                        cur_boxes.clear();
                        cur_images.clear();
                        cur_notes.clear();
                    }
                    "notes" if in_page => in_notes = true,
                    "frame" if in_page && !in_notes => {
                        in_frame = true;
                        cur_paras.clear();
                        fx = 60.0;
                        fy = 60.0;
                        fw = 840.0;
                        fh = 120.0;
                        for a in e.attributes().flatten() {
                            let k = local_name(a.key.as_ref());
                            let v = a.value.as_ref();
                            if k == "x" {
                                fx = parse_odf_len_pt(v).unwrap_or(fx);
                            } else if k == "y" {
                                fy = parse_odf_len_pt(v).unwrap_or(fy);
                            } else if k == "width" {
                                fw = parse_odf_len_pt(v).unwrap_or(fw);
                            } else if k == "height" {
                                fh = parse_odf_len_pt(v).unwrap_or(fh);
                            }
                        }
                    }
                    "p" if in_frame || in_notes => {
                        in_p = true;
                        cur_text.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if local_name(e.name().as_ref()) == "image" && in_frame {
                    for a in e.attributes().flatten() {
                        if local_name(a.key.as_ref()) == "href" {
                            let href = a.value.into_owned();
                            if let Some(bytes) = read_zip_bytes(&mut archive, &href) {
                                cur_images.push(SlideImage {
                                    x_pt: fx,
                                    y_pt: fy,
                                    w_pt: fw.max(32.0),
                                    h_pt: fh.max(32.0),
                                    bytes,
                                });
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(t)) if in_p => {
                cur_text.push_str(&unescape_xml(&t.into_inner()));
            }
            Ok(Event::GeneralRef(r)) if in_p => {
                cur_text.push_str(resolve_xml_entity(r.as_ref()));
            }
            Ok(Event::End(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                match tag {
                    "p" if in_p => {
                        in_p = false;
                        let trimmed = cur_text.trim().to_string();
                        if !trimmed.is_empty() {
                            if in_notes {
                                if !cur_notes.is_empty() {
                                    cur_notes.push('\n');
                                }
                                cur_notes.push_str(&trimmed);
                            } else if in_frame {
                                let is_first = cur_boxes.is_empty() && cur_paras.is_empty();
                                cur_paras.push(SlideParagraph {
                                    text: trimmed,
                                    font_size: if is_first { 30.0 } else { 18.0 },
                                    bold: is_first,
                                    italic: false,
                                    color: [28, 32, 42],
                                    is_bullet: false,
                                });
                            }
                        }
                    }
                    "frame" if in_frame => {
                        in_frame = false;
                        if !cur_paras.is_empty() {
                            cur_boxes.push(SlideTextBox {
                                x_pt: fx,
                                y_pt: fy,
                                w_pt: fw.max(60.0),
                                h_pt: fh.max(24.0),
                                fill_rgb: None,
                                paragraphs: std::mem::take(&mut cur_paras),
                            });
                        }
                    }
                    "notes" => in_notes = false,
                    "page" if in_page => {
                        in_page = false;
                        slides.push(ParsedSlide {
                            bg_rgb: None,
                            text_boxes: std::mem::take(&mut cur_boxes),
                            images: std::mem::take(&mut cur_images),
                            notes: std::mem::take(&mut cur_notes),
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    if slides.is_empty() {
        return Err("No slides found in this ODP presentation.".to_string());
    }

    Ok(ParsedDeck {
        width_pt,
        height_pt,
        slides,
    })
}

fn render_deck_to_pdfium<'a>(
    pdfium: &'a Pdfium,
    deck: &ParsedDeck,
) -> Result<(PdfDocument<'a>, Vec<String>), String> {
    let mut doc = pdfium
        .create_new_pdf()
        .map_err(|e| format!("Failed creating PDF for presentation: {e}"))?;

    let font_reg = doc.fonts_mut().helvetica();
    let font_bold = doc.fonts_mut().helvetica_bold();
    let font_italic = doc.fonts_mut().helvetica_oblique();

    let mut all_notes = Vec::with_capacity(deck.slides.len());

    for slide in &deck.slides {
        all_notes.push(slide.notes.clone());

        let mut page = doc
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::Custom(
                PdfPoints::new(deck.width_pt),
                PdfPoints::new(deck.height_pt),
            ))
            .map_err(|e| format!("Failed creating slide page: {e}"))?;

        let bg = slide.bg_rgb.unwrap_or([255, 255, 255]);
        let bg_rect = PdfRect::new(
            PdfPoints::new(0.0),
            PdfPoints::new(0.0),
            PdfPoints::new(deck.height_pt),
            PdfPoints::new(deck.width_pt),
        );
        if let Ok(bg_obj) = PdfPagePathObject::new_rect(
            &doc,
            bg_rect,
            None,
            None,
            Some(PdfColor::new(bg[0], bg[1], bg[2], 255)),
        ) {
            let _ = page.objects_mut().add_path_object(bg_obj);
        }

        for img in &slide.images {
            if let Ok(dyn_img) = image::load_from_memory(&img.bytes) {
                if let Ok(mut img_obj) = PdfPageImageObject::new_with_size(
                    &doc,
                    &dyn_img,
                    PdfPoints::new(img.w_pt),
                    PdfPoints::new(img.h_pt),
                ) {
                    let pdf_y = (deck.height_pt - img.y_pt - img.h_pt).max(0.0);
                    let _ = img_obj.translate(PdfPoints::new(img.x_pt), PdfPoints::new(pdf_y));
                    let _ = page.objects_mut().add_image_object(img_obj);
                }
            }
        }

        for tb in &slide.text_boxes {
            if let Some(fill) = tb.fill_rgb {
                let top = (deck.height_pt - tb.y_pt).clamp(0.0, deck.height_pt);
                let bot = (deck.height_pt - tb.y_pt - tb.h_pt).clamp(0.0, deck.height_pt);
                let r = PdfRect::new(
                    PdfPoints::new(bot),
                    PdfPoints::new(tb.x_pt),
                    PdfPoints::new(top),
                    PdfPoints::new(tb.x_pt + tb.w_pt),
                );
                if let Ok(shape) = PdfPagePathObject::new_rect(
                    &doc,
                    r,
                    None,
                    None,
                    Some(PdfColor::new(fill[0], fill[1], fill[2], 255)),
                ) {
                    let _ = page.objects_mut().add_path_object(shape);
                }
            }

            let mut cursor_y = tb.y_pt + 8.0;
            let max_y = (tb.y_pt + tb.h_pt).min(deck.height_pt - 12.0);
            let pad_x = tb.x_pt + 8.0;
            let inner_w = (tb.w_pt - 16.0).max(80.0);

            for para in &tb.paragraphs {
                let fsize = para.font_size;
                let font = if para.bold {
                    font_bold
                } else if para.italic {
                    font_italic
                } else {
                    font_reg
                };
                let full_text = if para.is_bullet {
                    format!("•  {}", para.text)
                } else {
                    para.text.clone()
                };
                let col = PdfColor::new(para.color[0], para.color[1], para.color[2], 255);
                let lines = wrap_text(&full_text, inner_w, fsize);
                for line in lines {
                    cursor_y += fsize * 1.24;
                    if cursor_y > max_y + fsize {
                        break;
                    }
                    let pdf_y = (deck.height_pt - cursor_y).max(8.0);
                    if let Ok(mut tobj) =
                        PdfPageTextObject::new(&doc, &line, font, PdfPoints::new(fsize))
                    {
                        let _ = tobj.set_fill_color(col);
                        let _ = tobj.translate(PdfPoints::new(pad_x), PdfPoints::new(pdf_y));
                        let _ = page.objects_mut().add_text_object(tobj);
                    }
                }
                cursor_y += fsize * 0.35;
            }
        }

        let _ = page.regenerate_content();
    }

    Ok((doc, all_notes))
}

fn wrap_text(text: &str, max_width_pt: f32, font_size: f32) -> Vec<String> {
    let avg_char_w = (font_size * 0.54).max(3.5);
    let max_chars = ((max_width_pt / avg_char_w).floor() as usize).max(12);
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let mut cur = String::new();
        for word in raw_line.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur.chars().count() + 1 + word.chars().count() <= max_chars {
                cur.push(' ');
                cur.push_str(word);
            } else {
                out.push(std::mem::take(&mut cur));
                cur.push_str(word);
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

fn parse_run_props(
    e: &quick_xml::events::BytesStart<'_>,
    size: &mut Option<f32>,
    bold: &mut bool,
    italic: &mut bool,
) {
    for a in e.attributes().flatten() {
        let k = local_name(a.key.as_ref());
        let v = a.value.as_ref();
        if k == "sz" {
            if let Ok(hundredths) = v.parse::<f32>() {
                *size = Some(hundredths / 100.0);
            }
        } else if k == "b" && (v == "1" || v.eq_ignore_ascii_case("true")) {
            *bold = true;
        } else if k == "i" && (v == "1" || v.eq_ignore_ascii_case("true")) {
            *italic = true;
        }
    }
}

fn parse_srgb_attr(e: &quick_xml::events::BytesStart<'_>) -> Option<[u8; 3]> {
    for a in e.attributes().flatten() {
        if local_name(a.key.as_ref()) == "val" {
            let hex = a.value.as_ref();
            if hex.len() == 6 {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some([r, g, b]);
            }
        }
    }
    None
}

fn default_placeholder_box(
    ph_type: &str,
    sw: f32,
    sh: f32,
    body_slot_idx: &mut usize,
) -> (f32, f32, f32, f32) {
    match ph_type {
        "ctrTitle" => (sw * 0.08, sh * 0.30, sw * 0.84, sh * 0.22),
        "title" => (sw * 0.06, sh * 0.06, sw * 0.88, sh * 0.16),
        "subTitle" => (sw * 0.12, sh * 0.54, sw * 0.76, sh * 0.18),
        "ftr" | "dt" | "sldNum" => (sw * 0.06, sh * 0.90, sw * 0.88, sh * 0.07),
        _ => {
            let idx = *body_slot_idx;
            *body_slot_idx += 1;
            let y = (sh * 0.24 + (idx as f32) * sh * 0.14).min(sh * 0.72);
            (sw * 0.07, y, sw * 0.86, sh * 0.66)
        }
    }
}

fn extract_pptx_notes_text(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut in_t = false;
    let mut out = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if local_name(e.name().as_ref()) == "t" => in_t = true,
            Ok(Event::Text(t)) if in_t => {
                out.push_str(&unescape_xml(&t.into_inner()));
            }
            Ok(Event::GeneralRef(r)) if in_t => {
                out.push_str(resolve_xml_entity(r.as_ref()));
            }
            Ok(Event::End(e)) => {
                let ename = e.name();
                let tag = local_name(ename.as_ref());
                if tag == "t" {
                    in_t = false;
                } else if tag == "p" && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out.trim().to_string()
}

fn parse_odf_len_pt(val: &str) -> Option<f32> {
    let v = val.trim();
    if let Some(cm) = v.strip_suffix("cm") {
        return cm.parse::<f32>().ok().map(|n| n * 28.3465);
    }
    if let Some(mm) = v.strip_suffix("mm") {
        return mm.parse::<f32>().ok().map(|n| n * 2.83465);
    }
    if let Some(inch) = v.strip_suffix("in") {
        return inch.parse::<f32>().ok().map(|n| n * 72.0);
    }
    if let Some(pt) = v.strip_suffix("pt") {
        return pt.parse::<f32>().ok();
    }
    v.parse::<f32>().ok()
}

fn local_name(full: &str) -> &str {
    match full.rfind(':') {
        Some(pos) => &full[pos + 1..],
        None => full,
    }
}

fn resolve_xml_entity(name: &str) -> &str {
    match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => "",
    }
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_trailing_num(s: &str) -> usize {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<usize>().unwrap_or(0)
}
