use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PenKind {
    #[default]
    Ballpoint,
    Fountain,
    Marker,
    Highlighter,
    Pencil,
}

impl PenKind {
    pub const ALL: &'static [PenKind] = &[
        PenKind::Ballpoint,
        PenKind::Fountain,
        PenKind::Marker,
        PenKind::Highlighter,
        PenKind::Pencil,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PenKind::Ballpoint => "Ballpoint",
            PenKind::Fountain => "Fountain",
            PenKind::Marker => "Marker",
            PenKind::Highlighter => "Hi-Pen",
            PenKind::Pencil => "Pencil",
        }
    }

    pub fn default_width(self) -> f32 {
        match self {
            PenKind::Ballpoint => 2.5,
            PenKind::Fountain => 4.2,
            PenKind::Marker => 10.0,
            PenKind::Highlighter => 18.0,
            PenKind::Pencil => 2.2,
        }
    }

    pub fn default_opacity(self) -> u8 {
        match self {
            PenKind::Ballpoint => 255,
            PenKind::Fountain => 250,
            PenKind::Marker => 215,
            PenKind::Highlighter => 88,
            PenKind::Pencil => 195,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TapeStyle {
    #[default]
    Classic,
    Washi,
    Neon,
    Dotted,
    Minimal,
}

impl TapeStyle {
    pub const ALL: &'static [TapeStyle] = &[
        TapeStyle::Classic,
        TapeStyle::Washi,
        TapeStyle::Neon,
        TapeStyle::Dotted,
        TapeStyle::Minimal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TapeStyle::Classic => "Classic",
            TapeStyle::Washi => "Washi",
            TapeStyle::Neon => "Neon",
            TapeStyle::Dotted => "Dotted",
            TapeStyle::Minimal => "Minimal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    Line,
    Arrow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StampKind {
    TextBadge { text: String, color: [u8; 4] },
    SignatureDrawn { strokes: Vec<Vec<[f32; 2]>>, color: [u8; 4] },
    SignatureTyped { text: String, color: [u8; 4] },
    Checkmark { color: [u8; 4] },
    Cross { color: [u8; 4] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotebookStyle {
    Blank,
    Lined,
    Dotted,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NUpLayout {
    TwoUp,
    FourUp,
    Booklet,
}

#[derive(Debug, Clone)]
pub enum BatchOp {
    ConvertToPdf,
    Compress { dpi: u32, jpeg_quality: u8 },
    Watermark(WatermarkSpec),
    ExportPng { dpi: u32 },
}

/// All coordinates are normalized [0..1] in top-down unrotated page space.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnnotationItem {
    Highlight {
        page_index: usize,
        rects: Vec<[f32; 4]>,
        color: [u8; 4],
        #[serde(default)]
        quote: String,
    },
    Underline {
        page_index: usize,
        rects: Vec<[f32; 4]>,
        color: [u8; 4],
        #[serde(default)]
        quote: String,
    },
    Strikeout {
        page_index: usize,
        rects: Vec<[f32; 4]>,
        color: [u8; 4],
        #[serde(default)]
        quote: String,
    },
    Ink {
        page_index: usize,
        strokes: Vec<Vec<[f32; 2]>>,
        color: [u8; 4],
        width_pt: f32,
        #[serde(default)]
        pen_kind: PenKind,
    },
    FreeText {
        page_index: usize,
        pos: [f32; 2],
        text: String,
        color: [u8; 4],
        font_size: f32,
    },
    StickyNote {
        page_index: usize,
        pos: [f32; 2],
        text: String,
        color: [u8; 4],
    },
    Shape {
        page_index: usize,
        kind: ShapeKind,
        start: [f32; 2],
        end: [f32; 2],
        color: [u8; 4],
        width_pt: f32,
    },
    Stamp {
        page_index: usize,
        rect: [f32; 4],
        kind: StampKind,
    },
    /// Pasted or inserted PNG/JPEG image placed directly onto a PDF page
    ImageStamp {
        page_index: usize,
        rect: [f32; 4],
        png_bytes: Vec<u8>,
        width: usize,
        height: usize,
        #[serde(skip)]
        rgba: Vec<u8>,
    },
    /// Vector QR code stamp
    QrStamp {
        page_index: usize,
        rect: [f32; 4],
        data: String,
        side: usize,
        modules: Vec<bool>,
    },
    /// GoodNotes-style Active Recall Occlusion Tape (click to peek/hide; non-destructive!)
    StudyTape {
        page_index: usize,
        rect: [f32; 4],
        color: [u8; 4],
        #[serde(default)]
        revealed: bool,
        #[serde(default)]
        style: TapeStyle,
    },
    /// Pinned microphone voice note (click badge on page to play/stop; non-destructive!)
    VoiceNote {
        page_index: usize,
        pos: [f32; 2],
        label: String,
        audio_path: PathBuf,
        duration_secs: f32,
        color: [u8; 4],
    },
    /// Pending true-redaction box (permanently removes text & pixels underneath when applied)
    Redaction {
        page_index: usize,
        rect: [f32; 4],
    },
}

impl AnnotationItem {
    pub fn page_index(&self) -> usize {
        match self {
            AnnotationItem::Highlight { page_index, .. }
            | AnnotationItem::Underline { page_index, .. }
            | AnnotationItem::Strikeout { page_index, .. }
            | AnnotationItem::Ink { page_index, .. }
            | AnnotationItem::FreeText { page_index, .. }
            | AnnotationItem::StickyNote { page_index, .. }
            | AnnotationItem::Shape { page_index, .. }
            | AnnotationItem::Stamp { page_index, .. }
            | AnnotationItem::ImageStamp { page_index, .. }
            | AnnotationItem::QrStamp { page_index, .. }
            | AnnotationItem::StudyTape { page_index, .. }
            | AnnotationItem::VoiceNote { page_index, .. }
            | AnnotationItem::Redaction { page_index, .. } => *page_index,
        }
    }

    pub fn remap_after_delete(&mut self, deleted_page: usize) -> bool {
        let p = self.page_index();
        if p == deleted_page {
            return false;
        }
        if p > deleted_page {
            self.set_page_index(p - 1);
        }
        true
    }

    pub fn set_page_index(&mut self, new_idx: usize) {
        match self {
            AnnotationItem::Highlight { page_index, .. }
            | AnnotationItem::Underline { page_index, .. }
            | AnnotationItem::Strikeout { page_index, .. }
            | AnnotationItem::Ink { page_index, .. }
            | AnnotationItem::FreeText { page_index, .. }
            | AnnotationItem::StickyNote { page_index, .. }
            | AnnotationItem::Shape { page_index, .. }
            | AnnotationItem::Stamp { page_index, .. }
            | AnnotationItem::ImageStamp { page_index, .. }
            | AnnotationItem::QrStamp { page_index, .. }
            | AnnotationItem::StudyTape { page_index, .. }
            | AnnotationItem::VoiceNote { page_index, .. }
            | AnnotationItem::Redaction { page_index, .. } => *page_index = new_idx,
        }
    }

    pub fn bounding_rect(&self) -> Option<[f32; 4]> {
        match self {
            AnnotationItem::Stamp { rect, .. }
            | AnnotationItem::ImageStamp { rect, .. }
            | AnnotationItem::QrStamp { rect, .. }
            | AnnotationItem::StudyTape { rect, .. }
            | AnnotationItem::Redaction { rect, .. } => Some(*rect),
            AnnotationItem::Shape { start, end, .. } => Some([
                start[0].min(end[0]),
                start[1].min(end[1]),
                start[0].max(end[0]),
                start[1].max(end[1]),
            ]),
            AnnotationItem::StickyNote { pos, .. } => Some([
                (pos[0] - 0.022).clamp(0.0, 1.0),
                (pos[1] - 0.022).clamp(0.0, 1.0),
                (pos[0] + 0.022).clamp(0.0, 1.0),
                (pos[1] + 0.022).clamp(0.0, 1.0),
            ]),
            AnnotationItem::VoiceNote { pos, .. } => Some([
                (pos[0] - 0.036).clamp(0.0, 1.0),
                (pos[1] - 0.024).clamp(0.0, 1.0),
                (pos[0] + 0.036).clamp(0.0, 1.0),
                (pos[1] + 0.024).clamp(0.0, 1.0),
            ]),
            AnnotationItem::FreeText {
                pos,
                text,
                font_size,
                ..
            } => {
                let max_line = text
                    .lines()
                    .map(|l| l.chars().count())
                    .max()
                    .unwrap_or(4)
                    .max(4) as f32;
                let line_cnt = text.lines().count().max(1) as f32;
                let w = ((max_line * font_size * 0.56) / 612.0).clamp(0.06, 0.7);
                let h = ((line_cnt * font_size * 1.35) / 792.0).clamp(0.03, 0.45);
                Some([
                    pos[0],
                    pos[1],
                    (pos[0] + w).min(1.0),
                    (pos[1] + h).min(1.0),
                ])
            }
            AnnotationItem::Highlight { rects, .. }
            | AnnotationItem::Underline { rects, .. }
            | AnnotationItem::Strikeout { rects, .. } => {
                let first = *rects.first()?;
                let mut b = first;
                for r in rects {
                    b[0] = b[0].min(r[0]);
                    b[1] = b[1].min(r[1]);
                    b[2] = b[2].max(r[2]);
                    b[3] = b[3].max(r[3]);
                }
                Some(b)
            }
            AnnotationItem::Ink { strokes, .. } => {
                let mut min_x = f32::INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for s in strokes {
                    for p in s {
                        min_x = min_x.min(p[0]);
                        min_y = min_y.min(p[1]);
                        max_x = max_x.max(p[0]);
                        max_y = max_y.max(p[1]);
                    }
                }
                if min_x.is_finite() {
                    Some([min_x, min_y, max_x, max_y])
                } else {
                    None
                }
            }
        }
    }

    pub fn is_resizable(&self) -> bool {
        matches!(
            self,
            AnnotationItem::Stamp { .. }
                | AnnotationItem::ImageStamp { .. }
                | AnnotationItem::QrStamp { .. }
                | AnnotationItem::StudyTape { .. }
                | AnnotationItem::Shape { .. }
                | AnnotationItem::Redaction { .. }
                | AnnotationItem::FreeText { .. }
        )
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            AnnotationItem::Stamp { rect, .. }
            | AnnotationItem::ImageStamp { rect, .. }
            | AnnotationItem::QrStamp { rect, .. }
            | AnnotationItem::StudyTape { rect, .. }
            | AnnotationItem::Redaction { rect, .. } => {
                let w = rect[2] - rect[0];
                let h = rect[3] - rect[1];
                let nx0 = (rect[0] + dx).clamp(0.0, (1.0 - w).max(0.0));
                let ny0 = (rect[1] + dy).clamp(0.0, (1.0 - h).max(0.0));
                *rect = [nx0, ny0, nx0 + w, ny0 + h];
            }
            AnnotationItem::FreeText { pos, .. }
            | AnnotationItem::StickyNote { pos, .. }
            | AnnotationItem::VoiceNote { pos, .. } => {
                pos[0] = (pos[0] + dx).clamp(0.01, 0.96);
                pos[1] = (pos[1] + dy).clamp(0.01, 0.96);
            }
            AnnotationItem::Shape { start, end, .. } => {
                start[0] = (start[0] + dx).clamp(0.0, 1.0);
                start[1] = (start[1] + dy).clamp(0.0, 1.0);
                end[0] = (end[0] + dx).clamp(0.0, 1.0);
                end[1] = (end[1] + dy).clamp(0.0, 1.0);
            }
            AnnotationItem::Highlight { rects, .. }
            | AnnotationItem::Underline { rects, .. }
            | AnnotationItem::Strikeout { rects, .. } => {
                for r in rects {
                    r[0] = (r[0] + dx).clamp(0.0, 1.0);
                    r[1] = (r[1] + dy).clamp(0.0, 1.0);
                    r[2] = (r[2] + dx).clamp(0.0, 1.0);
                    r[3] = (r[3] + dy).clamp(0.0, 1.0);
                }
            }
            AnnotationItem::Ink { strokes, .. } => {
                for s in strokes {
                    for p in s {
                        p[0] = (p[0] + dx).clamp(0.0, 1.0);
                        p[1] = (p[1] + dy).clamp(0.0, 1.0);
                    }
                }
            }
        }
    }

    pub fn resize_bottom_right(&mut self, br: [f32; 2]) {
        match self {
            AnnotationItem::Stamp { rect, .. }
            | AnnotationItem::ImageStamp { rect, .. }
            | AnnotationItem::QrStamp { rect, .. }
            | AnnotationItem::StudyTape { rect, .. }
            | AnnotationItem::Redaction { rect, .. } => {
                rect[2] = br[0].clamp(rect[0] + 0.03, 0.99);
                rect[3] = br[1].clamp(rect[1] + 0.02, 0.99);
            }
            AnnotationItem::Shape { end, .. } => {
                end[0] = br[0].clamp(0.0, 1.0);
                end[1] = br[1].clamp(0.0, 1.0);
            }
            AnnotationItem::FreeText {
                pos, font_size, ..
            } => {
                let h = (br[1] - pos[1]).max(0.02);
                *font_size = (h * 420.0).clamp(8.0, 48.0);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct WatermarkSpec {
    pub text: String,
    pub font_size: f32,
    pub alpha: u8,
    pub color: [u8; 3],
}

#[derive(Debug, Clone, Copy)]
pub struct CropMarginsPct {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Debug, Clone)]
pub struct HeaderFooterSpec {
    pub header_text: String,
    pub footer_text: String,
    pub include_page_numbers: bool,
    pub page_num_at_top: bool,
    pub font_size: f32,
}
