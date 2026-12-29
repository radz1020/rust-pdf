use crate::annotations::AnnotationItem;
use crate::pdf_engine::CharBox;
use crate::student::ColorLegend;
use qrcode::QrCode;
use std::path::Path;

/// Smart Hue-Preserving Night Mode: flips HSL lightness while keeping hue & saturation intact
/// so white paper becomes rich dark charcoal, black text turns crisp light, and colorful charts/photos keep natural hues!
pub fn apply_smart_night_filter(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;

        let (h, s) = if d < 1e-5 {
            (0.0, 0.0)
        } else {
            let s = if l > 0.5 {
                d / (2.0 - max - min).max(1e-5)
            } else {
                d / (max + min).max(1e-5)
            };
            let mut h = if (max - r).abs() < 1e-5 {
                (g - b) / d + if g < b { 6.0 } else { 0.0 }
            } else if (max - g).abs() < 1e-5 {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
            h /= 6.0;
            (h, s)
        };

        // Flip lightness smoothly into [0.10 .. 0.91]
        let new_l = (0.105 + (1.0 - l) * 0.805).clamp(0.08, 0.93);
        let new_s = if s > 0.12 { (s * 0.92).min(1.0) } else { s };

        let (nr, ng, nb) = hsl_to_rgb(h, new_s, new_l);
        px[0] = (nr * 255.0).round().clamp(0.0, 255.0) as u8;
        px[1] = (ng * 255.0).round().clamp(0.0, 255.0) as u8;
        px[2] = (nb * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s < 1e-5 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    (
        hue_to_rgb(p, q, h + 1.0 / 3.0),
        hue_to_rgb(p, q, h),
        hue_to_rgb(p, q, h - 1.0 / 3.0),
    )
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 0.5 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

/// Reconstructs tabular rows & columns from PDF character boxes inside a selected rectangle
/// and outputs clean Tab-Separated Values (TSV) ready to paste directly into Excel or Google Sheets.
pub fn extract_table_tsv(chars: &[CharBox], sel: [f32; 4]) -> String {
    let mut inside: Vec<&CharBox> = chars
        .iter()
        .filter(|c| {
            let cx = (c.rect[0] + c.rect[2]) * 0.5;
            let cy = (c.rect[1] + c.rect[3]) * 0.5;
            cx >= sel[0] && cx <= sel[2] && cy >= sel[1] && cy <= sel[3] && !c.ch.is_control()
        })
        .collect();

    if inside.is_empty() {
        return String::new();
    }

    // Sort top-to-bottom
    inside.sort_by(|a, b| {
        let ay = (a.rect[1] + a.rect[3]) * 0.5;
        let by = (b.rect[1] + b.rect[3]) * 0.5;
        ay.partial_cmp(&by).unwrap_or(std::cmp::Ordering::Equal)
    });

    // Cluster into horizontal rows
    let mut rows: Vec<Vec<&CharBox>> = Vec::new();
    for c in inside {
        let cy = (c.rect[1] + c.rect[3]) * 0.5;
        let ch = (c.rect[3] - c.rect[1]).max(0.008);
        if let Some(last_row) = rows.last_mut() {
            let ref_y = (last_row[0].rect[1] + last_row[0].rect[3]) * 0.5;
            if (cy - ref_y).abs() <= ch * 0.65 {
                last_row.push(c);
                continue;
            }
        }
        rows.push(vec![c]);
    }

    let mut out_lines = Vec::with_capacity(rows.len());
    for mut row in rows {
        row.sort_by(|a, b| {
            a.rect[0]
                .partial_cmp(&b.rect[0])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut line = String::new();
        let mut prev_right: Option<f32> = None;
        let mut avg_w = 0.008f32;
        let mut w_sum = 0.0f32;
        let mut w_cnt = 0usize;
        for c in &row {
            let cw = c.rect[2] - c.rect[0];
            if cw > 0.001 && !c.ch.is_whitespace() {
                w_sum += cw;
                w_cnt += 1;
            }
        }
        if w_cnt > 0 {
            avg_w = (w_sum / w_cnt as f32).clamp(0.004, 0.025);
        }

        for c in row {
            if let Some(pr) = prev_right {
                let gap = c.rect[0] - pr;
                if gap > avg_w * 2.1 {
                    // Wide horizontal gap => new table column!
                    if !line.ends_with('\t') {
                        line.push('\t');
                    }
                } else if gap > avg_w * 0.45 && !line.ends_with(' ') && !line.ends_with('\t') {
                    line.push(' ');
                }
            }
            if !c.ch.is_whitespace() {
                line.push(c.ch);
                prev_right = Some(c.rect[2]);
            }
        }
        let cleaned = line.trim().to_string();
        if !cleaned.is_empty() {
            out_lines.push(cleaned);
        }
    }

    out_lines.join("\r\n")
}

/// Generates a square boolean QR code matrix `(side_len, modules)`.
pub fn generate_qr_matrix(data: &str) -> Result<(usize, Vec<bool>), String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| format!("QR generation failed: {e}"))?;
    let width = code.width();
    let modules: Vec<bool> = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Ok((width, modules))
}

/// Computes a pixel-level visual diff between two equal-sized RGBA page bitmaps.
/// Returns `(diff_rgba, changed_percent)`.
pub fn compute_visual_diff(
    w: usize,
    h: usize,
    rgba_a: &[u8],
    rgba_b: &[u8],
) -> (Vec<u8>, f32) {
    let px_count = w * h;
    let mut out = vec![255u8; px_count * 4];
    let mut changed = 0usize;

    for i in 0..px_count {
        let o = i * 4;
        if o + 3 >= rgba_a.len() || o + 3 >= rgba_b.len() {
            break;
        }
        let dr = (rgba_a[o] as i16 - rgba_b[o] as i16).abs();
        let dg = (rgba_a[o + 1] as i16 - rgba_b[o + 1] as i16).abs();
        let db = (rgba_a[o + 2] as i16 - rgba_b[o + 2] as i16).abs();
        let diff = dr + dg + db;

        if diff > 42 {
            changed += 1;
            let lum_a = (rgba_a[o] as u16 + rgba_a[o + 1] as u16 + rgba_a[o + 2] as u16) / 3;
            let lum_b = (rgba_b[o] as u16 + rgba_b[o + 1] as u16 + rgba_b[o + 2] as u16) / 3;
            if lum_b < lum_a {
                // Darker in B => Added ink/content (vivid emerald green)
                out[o] = 16;
                out[o + 1] = 185;
                out[o + 2] = 129;
                out[o + 3] = 255;
            } else {
                // Lighter in B => Removed ink/content (vivid crimson red)
                out[o] = 239;
                out[o + 1] = 68;
                out[o + 2] = 68;
                out[o + 3] = 255;
            }
        } else {
            // Unchanged pixel: soft desaturated grayscale context
            let lum = ((rgba_b[o] as u16 + rgba_b[o + 1] as u16 + rgba_b[o + 2] as u16) / 3) as u8;
            let soft = (255u16 - ((255u16 - lum as u16) * 45) / 100) as u8;
            out[o] = soft;
            out[o + 1] = soft;
            out[o + 2] = soft;
            out[o + 3] = 255;
        }
    }

    let pct = if px_count > 0 {
        (changed as f32 / px_count as f32) * 100.0
    } else {
        0.0
    };
    (out, pct)
}

/// Removes Windows "Mark of the Web" (`Zone.Identifier` ADS) to restore Windows 11 Explorer previews.
pub fn unblock_downloaded_file(path: &Path) -> Result<bool, String> {
    let ads = format!("{}:Zone.Identifier", path.display());
    if Path::new(&ads).exists() {
        std::fs::remove_file(&ads)
            .map_err(|e| format!("Could not remove Zone.Identifier: {e}"))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Suggests a clean filesystem-safe filename from PDF metadata title or first text line.
pub fn suggest_clean_filename(title: Option<&str>, fallback_stem: &str) -> String {
    let raw = title
        .map(|s| s.trim())
        .filter(|s| s.len() >= 3)
        .unwrap_or(fallback_stem);
    let mut cleaned = String::new();
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            cleaned.push(ch);
            prev_sep = false;
        } else if (ch == ' ' || ch == '-' || ch == '_') && !prev_sep && !cleaned.is_empty() {
            cleaned.push('_');
            prev_sep = true;
        }
        if cleaned.len() >= 64 {
            break;
        }
    }
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "Document.pdf".to_string()
    } else {
        format!("{trimmed}.pdf")
    }
}

/// Exports all highlights, underlines, sticky notes, and text boxes to clean Obsidian/Notion Markdown.
pub fn export_notes_markdown(
    doc_title: &str,
    annotations: &[AnnotationItem],
    legend: &ColorLegend,
) -> String {
    let mut out = format!("# Notes & Highlights — {doc_title}\n\n");
    let mut items: Vec<(usize, String)> = Vec::new();

    for ann in annotations {
        let p = ann.page_index() + 1;
        match ann {
            AnnotationItem::Highlight {
                quote, color, ..
            } => {
                let tag = legend.label_for_rgba(*color);
                let body = if quote.trim().is_empty() {
                    "(Highlighted passage)".to_string()
                } else {
                    quote.trim().to_string()
                };
                items.push((p, format!("- **[Page {p} · {tag}]** > {body}")));
            }
            AnnotationItem::Underline { quote, .. } => {
                let body = if quote.trim().is_empty() {
                    "(Underlined passage)".to_string()
                } else {
                    quote.trim().to_string()
                };
                items.push((p, format!("- **[Page {p} · Underline]** _{body}_")));
            }
            AnnotationItem::Strikeout { quote, .. } => {
                let body = if quote.trim().is_empty() {
                    "(Struck passage)".to_string()
                } else {
                    quote.trim().to_string()
                };
                items.push((p, format!("- **[Page {p} · Strikeout]** ~~{body}~~")));
            }
            AnnotationItem::StickyNote { text, .. } => {
                items.push((p, format!("- **[Page {p} · Sticky Note]** {}", text.trim())));
            }
            AnnotationItem::FreeText { text, .. } => {
                items.push((p, format!("- **[Page {p} · Text Note]** {}", text.trim())));
            }
            _ => {}
        }
    }

    items.sort_by_key(|(p, _)| *p);
    if items.is_empty() {
        out.push_str("_No highlights or notes captured yet._\n");
    } else {
        for (_, line) in items {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

pub fn color_tag(rgba: [u8; 4]) -> &'static str {
    match (rgba[0], rgba[1], rgba[2]) {
        (r, g, b) if r > 200 && g > 170 && b < 100 => "Yellow",
        (r, g, _) if g > 150 && r < 120 => "Green",
        (r, _, b) if b > 200 && r < 120 => "Cyan",
        (r, _, b) if r > 200 && b > 80 => "Pink",
        (r, g, _) if r > 200 && g > 80 => "Orange",
        _ => "Accent",
    }
}
