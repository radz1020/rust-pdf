use crate::annotations::{
    AnnotationItem, BatchOp, CropMarginsPct, HeaderFooterSpec, NUpLayout, NotebookStyle, PenKind,
    ShapeKind, StampKind, WatermarkSpec,
};
use crate::documents;
use crate::presentation;
use crate::print_win::{self, PrintJobSelection};
use crate::state::PaperTheme;
use crate::student;
use crate::v4_tools;
use crate::win_services;
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone, Copy)]
pub struct PageSizePt {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub title: String,
    pub page_index: Option<usize>,
    pub depth: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DocMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub page_index: usize,
    /// Normalized top-down rects in unrotated page space [0..1]
    pub rects: Vec<[f32; 4]>,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct CharBox {
    pub ch: char,
    /// Normalized top-down rect [x0, y0, x1, y1] in unrotated page space
    pub rect: [f32; 4],
}

#[derive(Debug, Clone)]
pub enum LinkTarget {
    Url(String),
    Page(usize),
}

#[derive(Debug, Clone)]
pub struct PageLink {
    pub rect: [f32; 4],
    pub target: LinkTarget,
}

#[derive(Debug, Clone)]
pub enum FormFieldValue {
    Text(String),
    Checkbox(bool),
}

#[derive(Debug, Clone)]
pub struct FormFieldInfo {
    pub name: String,
    pub page_index: usize,
    pub rect: [f32; 4],
    pub value: FormFieldValue,
}

#[derive(Debug, Clone)]
pub struct TextBlockInfo {
    pub obj_index: usize,
    pub text: String,
    /// Normalized top-down rect [x0, y0, x1, y1] in unrotated page space
    pub rect: [f32; 4],
    pub font_size: f32,
    pub color: [u8; 4],
    pub is_bold: bool,
}

#[derive(Debug, Clone)]
pub struct AuditReport {
    pub fonts: Vec<String>,
    pub external_links: Vec<String>,
    pub internal_link_count: usize,
    pub image_count: usize,
    pub page_size_summary: String,
}

#[derive(Debug, Clone)]
pub struct VisualDiffResult {
    pub page_index: usize,
    pub total_other_pages: usize,
    pub width: usize,
    pub height: usize,
    pub diff_rgba: Vec<u8>,
    pub changed_pct: f32,
}

#[derive(Debug, Clone)]
pub struct DocStats {
    pub words: usize,
    pub chars: usize,
    pub form_fields: usize,
}

pub enum WorkerCmd {
    Open {
        doc_id: u64,
        path: PathBuf,
        password: Option<String>,
    },
    Close {
        doc_id: u64,
    },
    RenderPage {
        doc_id: u64,
        page_index: usize,
        width_px: u32,
        rotation_steps: u8,
        paper_theme: PaperTheme,
        is_thumbnail: bool,
    },
    ExtractPageData {
        doc_id: u64,
        page_index: usize,
    },
    Search {
        doc_id: u64,
        search_id: u64,
        query: String,
        case_sensitive: bool,
        use_regex: bool,
    },
    ExtractPageText {
        doc_id: u64,
        page_index: usize,
    },
    ComputeStats {
        doc_id: u64,
    },
    SaveDocument {
        doc_id: u64,
        dest_path: PathBuf,
        in_place: bool,
        annotations: Vec<AnnotationItem>,
    },
    UpdateFormField {
        doc_id: u64,
        page_index: usize,
        field_name: String,
        value: FormFieldValue,
    },
    EditTextObject {
        doc_id: u64,
        page_index: usize,
        obj_index: usize,
        new_text: String,
        font_size: f32,
        color: [u8; 4],
        bold: bool,
    },
    DeleteTextObject {
        doc_id: u64,
        page_index: usize,
        obj_index: usize,
    },
    RotatePagePermanent {
        doc_id: u64,
        page_index: usize,
        clockwise: bool,
    },
    DeletePage {
        doc_id: u64,
        page_index: usize,
    },
    MovePage {
        doc_id: u64,
        from_index: usize,
        to_index: usize,
    },
    InsertBlankPage {
        doc_id: u64,
        at_index: usize,
    },
    ApplyWatermark {
        doc_id: u64,
        spec: WatermarkSpec,
    },
    ExtractPages {
        doc_id: u64,
        pages: Vec<usize>,
        dest_path: PathBuf,
    },
    SplitPdf {
        doc_id: u64,
        split_every: usize,
        dest_dir: PathBuf,
        base_name: String,
    },
    MergePdfs {
        paths: Vec<PathBuf>,
        dest_path: PathBuf,
    },
    ImagesToPdf {
        image_paths: Vec<PathBuf>,
        dest_path: PathBuf,
    },
    ExportImages {
        doc_id: u64,
        pages: Vec<usize>,
        dpi: u32,
        jpeg: bool,
        dest_dir: PathBuf,
        base_name: String,
    },
    ExportText {
        doc_id: u64,
        dest_path: PathBuf,
    },
    RenderSnapshot {
        doc_id: u64,
        page_index: usize,
        norm_rect: [f32; 4],
        rotation_steps: u8,
        dpi: u32,
        save_path: Option<PathBuf>,
    },
    PrintDocument {
        doc_id: u64,
        job: PrintJobSelection,
        title: String,
    },
    RunOcrPage {
        doc_id: u64,
        page_index: usize,
    },
    ReadAloudPage {
        doc_id: u64,
        page_index: usize,
    },
    ApplyRedactions {
        doc_id: u64,
        redactions: Vec<(usize, [f32; 4])>,
    },
    FlattenDocument {
        doc_id: u64,
    },
    StripMetadata {
        doc_id: u64,
    },
    EncryptSavePdf {
        doc_id: u64,
        dest_path: PathBuf,
        user_password: String,
        owner_password: String,
        annotations: Vec<AnnotationItem>,
    },
    CompressPdf {
        doc_id: u64,
        dpi: u32,
        jpeg_quality: u8,
        dest_path: PathBuf,
    },
    CropPages {
        doc_id: u64,
        pages: Vec<usize>,
        margins: CropMarginsPct,
    },
    AddHeadersFooters {
        doc_id: u64,
        spec: HeaderFooterSpec,
    },
    DeletePagesBatch {
        doc_id: u64,
        pages: Vec<usize>,
    },
    RotatePagesBatch {
        doc_id: u64,
        pages: Vec<usize>,
        clockwise: bool,
    },
    CreateNotebookPdf {
        style: NotebookStyle,
        page_count: usize,
        dest_path: PathBuf,
    },
    CreateNUpOrBooklet {
        doc_id: u64,
        layout: NUpLayout,
        dest_path: PathBuf,
    },
    ExtractEmbeddedImages {
        doc_id: u64,
        dest_dir: PathBuf,
    },
    AuditDocument {
        doc_id: u64,
    },
    ComparePdfs {
        doc_id: u64,
        other_path: PathBuf,
        page_index: usize,
    },
    RunBatch {
        files: Vec<PathBuf>,
        op: BatchOp,
        dest_dir: PathBuf,
    },
    ExtractReflowText {
        doc_id: u64,
        page_index: usize,
    },
    ReloadDocument {
        doc_id: u64,
        path: PathBuf,
    },
    TranslatePageExtract {
        doc_id: u64,
        page_index: usize,
    },
    ExtractReferences {
        doc_id: u64,
    },
    SearchFolder {
        folder: PathBuf,
        query: String,
        search_id: u64,
    },
    Shutdown,
}

pub enum WorkerEvent {
    EngineError(String),
    Opened {
        doc_id: u64,
        path: PathBuf,
        pages: Vec<PageSizePt>,
        outline: Vec<OutlineItem>,
        metadata: DocMetadata,
        form_fields: Vec<FormFieldInfo>,
        slide_notes: Vec<String>,
        is_presentation: bool,
        file_size: u64,
    },
    PagesMutated {
        doc_id: u64,
        pages: Vec<PageSizePt>,
        form_fields: Vec<FormFieldInfo>,
        message: String,
    },
    PasswordRequired {
        doc_id: u64,
        path: PathBuf,
        wrong_password: bool,
    },
    OpenFailed {
        doc_id: u64,
        error: String,
    },
    PageRendered {
        doc_id: u64,
        page_index: usize,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
        is_thumbnail: bool,
        rotation_steps: u8,
        paper_theme: PaperTheme,
    },
    PageDataReady {
        doc_id: u64,
        page_index: usize,
        chars: Vec<CharBox>,
        links: Vec<PageLink>,
        text_blocks: Vec<TextBlockInfo>,
    },
    SearchFinished {
        doc_id: u64,
        search_id: u64,
        matches: Vec<SearchHit>,
    },
    PageTextExtracted {
        page_index: usize,
        text: String,
    },
    StatsReady {
        doc_id: u64,
        stats: DocStats,
    },
    SavedDocument {
        doc_id: u64,
        dest_path: PathBuf,
        in_place: bool,
        file_size: u64,
    },
    SnapshotReady {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
        saved_path: Option<PathBuf>,
    },
    ToolMessage {
        text: String,
        open_pdf: Option<PathBuf>,
    },
    OcrReady {
        page_index: usize,
        text: String,
    },
    ReadAloudText {
        page_index: usize,
        text: String,
    },
    TranslatePageText {
        page_index: usize,
        text: String,
    },
    ReflowTextReady {
        doc_id: u64,
        page_index: usize,
        text: String,
    },
    AuditReady {
        doc_id: u64,
        report: AuditReport,
    },
    VisualDiffReady(VisualDiffResult),
    ReferencesReady {
        doc_id: u64,
        refs: HashMap<u32, String>,
    },
    FolderSearchHit {
        search_id: u64,
        file: PathBuf,
        page_index: usize,
        snippet: String,
    },
    FolderSearchDone {
        search_id: u64,
        scanned_files: usize,
        total_hits: usize,
    },
    ToolError(String),
}

pub struct PdfEngineHandle {
    pub tx: Sender<WorkerCmd>,
    pub rx: Receiver<WorkerEvent>,
}

impl PdfEngineHandle {
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

        let _ = thread::Builder::new()
            .name("pdfium-worker".to_string())
            .spawn(move || worker_loop(cmd_rx, evt_tx, egui_ctx));

        Self {
            tx: cmd_tx,
            rx: evt_rx,
        }
    }
}

fn bind_pdfium() -> Result<Pdfium, String> {
    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidate_dirs.push(dir.to_path_buf());
            if let Some(p1) = dir.parent() {
                if let Some(p2) = p1.parent() {
                    candidate_dirs.push(p2.join("vendor").join("pdfium").join("bin"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidate_dirs.push(cwd.clone());
        candidate_dirs.push(cwd.join("vendor").join("pdfium").join("bin"));
    }

    for dir in &candidate_dirs {
        let lib_path = Pdfium::pdfium_platform_library_name_at_path(dir);
        if Path::new(&lib_path).exists() {
            if let Ok(bindings) = Pdfium::bind_to_library(&lib_path) {
                return Ok(Pdfium::new(bindings));
            }
        }
    }

    Pdfium::bind_to_system_library()
        .map(Pdfium::new)
        .map_err(|e| {
            format!(
                "Could not load pdfium.dll ({e:?}). Ensure pdfium.dll is in the application folder."
            )
        })
}

fn worker_loop(cmd_rx: Receiver<WorkerCmd>, evt_tx: Sender<WorkerEvent>, egui_ctx: egui::Context) {
    let pdfium = match bind_pdfium() {
        Ok(p) => Box::leak(Box::new(p)),
        Err(msg) => {
            let _ = evt_tx.send(WorkerEvent::EngineError(msg));
            egui_ctx.request_repaint();
            return;
        }
    };

    let mut docs: HashMap<u64, PdfDocument<'static>> = HashMap::new();
    let mut pending: Vec<WorkerCmd> = Vec::new();

    loop {
        if pending.is_empty() {
            match cmd_rx.recv() {
                Ok(cmd) => pending.push(cmd),
                Err(_) => break,
            }
        }
        while let Ok(cmd) = cmd_rx.try_recv() {
            pending.push(cmd);
        }

        if pending.iter().any(|c| matches!(c, WorkerCmd::Shutdown)) {
            break;
        }

        // Deduplicate superseded RenderPage requests
        let mut latest_render: HashMap<(u64, usize, bool), usize> = HashMap::new();
        for (idx, cmd) in pending.iter().enumerate() {
            if let WorkerCmd::RenderPage {
                doc_id,
                page_index,
                is_thumbnail,
                ..
            } = cmd
            {
                latest_render.insert((*doc_id, *page_index, *is_thumbnail), idx);
            }
        }

        // Priority: Non-render commands -> visible pages -> thumbnails
        let next_idx = pending
            .iter()
            .enumerate()
            .find_map(|(i, c)| {
                if !matches!(c, WorkerCmd::RenderPage { .. }) {
                    Some(i)
                } else {
                    None
                }
            })
            .or_else(|| {
                pending.iter().enumerate().find_map(|(i, c)| match c {
                    WorkerCmd::RenderPage {
                        doc_id,
                        page_index,
                        is_thumbnail: false,
                        ..
                    } if latest_render.get(&(*doc_id, *page_index, false)) == Some(&i) => Some(i),
                    _ => None,
                })
            })
            .or_else(|| {
                pending.iter().enumerate().find_map(|(i, c)| match c {
                    WorkerCmd::RenderPage {
                        doc_id,
                        page_index,
                        is_thumbnail: true,
                        ..
                    } if latest_render.get(&(*doc_id, *page_index, true)) == Some(&i) => Some(i),
                    _ => None,
                })
            });

        let Some(idx) = next_idx else {
            pending.clear();
            continue;
        };

        let cmd = pending.remove(idx);

        match cmd {
            WorkerCmd::Shutdown => break,
            WorkerCmd::Close { doc_id } => {
                docs.remove(&doc_id);
                pending.retain(|c| match c {
                    WorkerCmd::RenderPage { doc_id: id, .. }
                    | WorkerCmd::ExtractPageData { doc_id: id, .. }
                    | WorkerCmd::Search { doc_id: id, .. }
                    | WorkerCmd::ExtractPageText { doc_id: id, .. }
                    | WorkerCmd::ComputeStats { doc_id: id } => *id != doc_id,
                    _ => true,
                });
            }
            WorkerCmd::Open {
                doc_id,
                path,
                password,
            } => {
                if documents::is_document_file(&path) {
                    match documents::load_document_as_pdf(pdfium, &path) {
                        Ok(doc) => {
                            let file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            let pages = collect_page_sizes(&doc);
                            let metadata = DocMetadata {
                                title: path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.to_string()),
                                creator: Some("Rust PDF Document Engine".to_string()),
                                ..Default::default()
                            };
                            docs.insert(doc_id, doc);
                            let _ = evt_tx.send(WorkerEvent::Opened {
                                doc_id,
                                path,
                                pages,
                                outline: Vec::new(),
                                metadata,
                                form_fields: Vec::new(),
                                slide_notes: Vec::new(),
                                is_presentation: true,
                                file_size,
                            });
                            egui_ctx.request_repaint();
                        }
                        Err(error) => {
                            let _ = evt_tx.send(WorkerEvent::OpenFailed { doc_id, error });
                            egui_ctx.request_repaint();
                        }
                    }
                    continue;
                }

                if presentation::is_presentation_file(&path) {
                    match presentation::load_presentation_as_pdf(pdfium, &path) {
                        Ok((doc, slide_notes)) => {
                            let file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            let pages = collect_page_sizes(&doc);
                            let outline = (0..pages.len())
                                .map(|i| OutlineItem {
                                    title: format!("Slide {}", i + 1),
                                    page_index: Some(i),
                                    depth: 0,
                                })
                                .collect();
                            let metadata = DocMetadata {
                                title: path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.to_string()),
                                creator: Some("Rust PDF Presentation Engine".to_string()),
                                ..Default::default()
                            };
                            docs.insert(doc_id, doc);
                            let _ = evt_tx.send(WorkerEvent::Opened {
                                doc_id,
                                path,
                                pages,
                                outline,
                                metadata,
                                form_fields: Vec::new(),
                                slide_notes,
                                is_presentation: true,
                                file_size,
                            });
                            egui_ctx.request_repaint();
                        }
                        Err(error) => {
                            let _ = evt_tx.send(WorkerEvent::OpenFailed { doc_id, error });
                            egui_ctx.request_repaint();
                        }
                    }
                    continue;
                }

                let had_password = password.is_some();
                let file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                // Load PDFs <= 64 MB from RAM so LaTeX/Typst can overwrite the file without Windows file locks!
                let load_res = if file_size <= 64 * 1024 * 1024 {
                    match std::fs::read(&path) {
                        Ok(bytes) => pdfium.load_pdf_from_byte_vec(bytes, password.as_deref()),
                        Err(_) => pdfium.load_pdf_from_file(&path, password.as_deref()),
                    }
                } else {
                    pdfium.load_pdf_from_file(&path, password.as_deref())
                };
                match load_res {
                    Ok(doc) => {
                        let pages = collect_page_sizes(&doc);
                        let outline = extract_outline(&doc);
                        let metadata = extract_metadata(&doc);
                        let form_fields = collect_form_fields(&doc);

                        docs.insert(doc_id, doc);
                        let _ = evt_tx.send(WorkerEvent::Opened {
                            doc_id,
                            path,
                            pages,
                            outline,
                            metadata,
                            form_fields,
                            slide_notes: Vec::new(),
                            is_presentation: false,
                            file_size,
                        });
                        egui_ctx.request_repaint();
                    }
                    Err(err) => {
                        let err_str = format!("{err:?}");
                        if err_str.contains("Password") || err_str.contains("password") {
                            let _ = evt_tx.send(WorkerEvent::PasswordRequired {
                                doc_id,
                                path,
                                wrong_password: had_password,
                            });
                        } else {
                            let _ = evt_tx.send(WorkerEvent::OpenFailed {
                                doc_id,
                                error: format!("Failed to open PDF: {err}"),
                            });
                        }
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::RenderPage {
                doc_id,
                page_index,
                width_px,
                rotation_steps,
                paper_theme,
                is_thumbnail,
            } => {
                let Some(doc) = docs.get(&doc_id) else {
                    continue;
                };
                let Ok(page) = doc.pages().get(page_index as i32) else {
                    continue;
                };
                let rot = steps_to_rotation(rotation_steps);
                let target_w = width_px.clamp(32, 4096) as i32;
                let config = PdfRenderConfig::new()
                    .set_target_width(target_w)
                    .set_maximum_height(6144)
                    .rotate(rot, true)
                    .render_form_data(true)
                    .render_annotations(true)
                    .use_lcd_text_rendering(true);

                if let Ok(bitmap) = page.render_with_config(&config) {
                    let w = bitmap.width() as usize;
                    let h = bitmap.height() as usize;
                    let mut rgba = bitmap.as_rgba_bytes();
                    apply_paper_theme(&mut rgba, paper_theme);
                    let _ = evt_tx.send(WorkerEvent::PageRendered {
                        doc_id,
                        page_index,
                        width: w,
                        height: h,
                        rgba,
                        is_thumbnail,
                        rotation_steps: rotation_steps % 4,
                        paper_theme,
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::ExtractPageData { doc_id, page_index } => {
                let Some(doc) = docs.get(&doc_id) else {
                    continue;
                };
                let Ok(page) = doc.pages().get(page_index as i32) else {
                    continue;
                };
                let page_w = page.width().value.max(1.0);
                let page_h = page.height().value.max(1.0);

                // Extract character boxes for drag-selection
                let mut chars = Vec::new();
                if let Ok(text) = page.text() {
                    let char_collection = text.chars();
                    chars.reserve(char_collection.len());
                    for c in char_collection.iter() {
                        if let Some(ch) = c.unicode_char() {
                            if let Ok(b) = c.loose_bounds().or_else(|_| c.tight_bounds()) {
                                let nx0 = (b.left().value / page_w).clamp(0.0, 1.0);
                                let nx1 = (b.right().value / page_w).clamp(0.0, 1.0);
                                let ny0 = (1.0 - b.top().value / page_h).clamp(0.0, 1.0);
                                let ny1 = (1.0 - b.bottom().value / page_h).clamp(0.0, 1.0);
                                chars.push(CharBox {
                                    ch,
                                    rect: [
                                        nx0.min(nx1),
                                        ny0.min(ny1),
                                        nx0.max(nx1),
                                        ny0.max(ny1),
                                    ],
                                });
                            }
                        }
                    }
                }

                // Extract clickable hyperlinks
                let mut links = Vec::new();
                for link in page.links().iter() {
                    let Ok(r) = link.rect() else {
                        continue;
                    };
                    let nx0 = (r.left().value / page_w).clamp(0.0, 1.0);
                    let nx1 = (r.right().value / page_w).clamp(0.0, 1.0);
                    let ny0 = (1.0 - r.top().value / page_h).clamp(0.0, 1.0);
                    let ny1 = (1.0 - r.bottom().value / page_h).clamp(0.0, 1.0);
                    let rect = [nx0.min(nx1), ny0.min(ny1), nx0.max(nx1), ny0.max(ny1)];

                    let target = if let Some(action) = link.action() {
                        if let Some(uri) = action.as_uri_action() {
                            uri.uri().ok().map(LinkTarget::Url)
                        } else if let Some(local) = action.as_local_destination_action() {
                            local
                                .destination()
                                .ok()
                                .and_then(|d| d.page_index().ok())
                                .map(|idx| LinkTarget::Page(idx as usize))
                        } else {
                            None
                        }
                    } else if let Some(dest) = link.destination() {
                        dest.page_index()
                            .ok()
                            .map(|idx| LinkTarget::Page(idx as usize))
                    } else {
                        None
                    };

                    if let Some(target) = target {
                        links.push(PageLink { rect, target });
                    }
                }

                // Extract editable existing PDF text objects
                let mut text_blocks = Vec::new();
                for (obj_idx, obj) in page.objects().iter().enumerate() {
                    if let Some(tobj) = obj.as_text_object() {
                        let txt = tobj.text();
                        if txt.trim().is_empty() {
                            continue;
                        }
                        if let Ok(q) = tobj.bounds() {
                            let b = q.to_rect();
                            let nx0 = (b.left().value / page_w).clamp(0.0, 1.0);
                            let nx1 = (b.right().value / page_w).clamp(0.0, 1.0);
                            let ny0 = (1.0 - b.top().value / page_h).clamp(0.0, 1.0);
                            let ny1 = (1.0 - b.bottom().value / page_h).clamp(0.0, 1.0);
                            let col = tobj
                                .fill_color()
                                .map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
                                .unwrap_or([24, 24, 28, 255]);
                            let font_name = tobj.font().name().to_ascii_lowercase();
                            let is_bold = font_name.contains("bold") || font_name.contains("black");
                            text_blocks.push(TextBlockInfo {
                                obj_index: obj_idx,
                                text: txt,
                                rect: [
                                    nx0.min(nx1),
                                    ny0.min(ny1),
                                    nx0.max(nx1),
                                    ny0.max(ny1),
                                ],
                                font_size: tobj.scaled_font_size().value.clamp(6.0, 96.0),
                                color: col,
                                is_bold,
                            });
                        }
                    }
                }

                let _ = evt_tx.send(WorkerEvent::PageDataReady {
                    doc_id,
                    page_index,
                    chars,
                    links,
                    text_blocks,
                });
                egui_ctx.request_repaint();
            }
            WorkerCmd::Search {
                doc_id,
                search_id,
                query,
                case_sensitive,
                use_regex,
            } => {
                let Some(doc) = docs.get(&doc_id) else {
                    continue;
                };
                let mut hits = Vec::new();
                if !query.trim().is_empty() {
                    if use_regex {
                        let pattern = if case_sensitive {
                            query.clone()
                        } else {
                            format!("(?i){query}")
                        };
                        if let Ok(re) = regex::Regex::new(&pattern) {
                            let options = PdfSearchOptions::new().match_case(case_sensitive);
                            for (page_idx, page) in doc.pages().iter().enumerate() {
                                let page_w = page.width().value.max(1.0);
                                let page_h = page.height().value.max(1.0);
                                if let Ok(text) = page.text() {
                                    let full_text = text.all();
                                    let mut seen_terms: Vec<String> = Vec::new();
                                    for m in re.find_iter(&full_text) {
                                        let matched = m.as_str().trim().to_string();
                                        if matched.is_empty() || seen_terms.contains(&matched) {
                                            continue;
                                        }
                                        seen_terms.push(matched.clone());
                                        if let Ok(search) = text.search(&matched, &options) {
                                            for segments in
                                                search.iter(PdfSearchDirection::SearchForward)
                                            {
                                                let mut rects = Vec::new();
                                                for seg in segments.iter() {
                                                    let b = seg.bounds();
                                                    let nx0 =
                                                        (b.left().value / page_w).clamp(0.0, 1.0);
                                                    let nx1 =
                                                        (b.right().value / page_w).clamp(0.0, 1.0);
                                                    let ny0 = (1.0 - b.top().value / page_h)
                                                        .clamp(0.0, 1.0);
                                                    let ny1 = (1.0 - b.bottom().value / page_h)
                                                        .clamp(0.0, 1.0);
                                                    rects.push([
                                                        nx0.min(nx1),
                                                        ny0.min(ny1),
                                                        nx0.max(nx1),
                                                        ny0.max(ny1),
                                                    ]);
                                                }
                                                if !rects.is_empty() {
                                                    hits.push(SearchHit {
                                                        page_index: page_idx,
                                                        rects,
                                                        snippet: matched.clone(),
                                                    });
                                                    if hits.len() >= 1000 {
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                        if hits.len() >= 1000 {
                                            break;
                                        }
                                    }
                                }
                                if hits.len() >= 1000 {
                                    break;
                                }
                            }
                        }
                    } else {
                        let options = PdfSearchOptions::new().match_case(case_sensitive);
                        for (page_idx, page) in doc.pages().iter().enumerate() {
                            let page_w = page.width().value.max(1.0);
                            let page_h = page.height().value.max(1.0);
                            if let Ok(text) = page.text() {
                                let full_text = text.all();
                                let lower_full = full_text.to_lowercase();
                                let lower_q = query.to_lowercase();
                                let mut search_from = 0usize;

                                if let Ok(search) = text.search(&query, &options) {
                                    for segments in search.iter(PdfSearchDirection::SearchForward) {
                                        let mut rects = Vec::new();
                                        let mut matched_str = String::new();
                                        for seg in segments.iter() {
                                            let b = seg.bounds();
                                            let nx0 = (b.left().value / page_w).clamp(0.0, 1.0);
                                            let nx1 = (b.right().value / page_w).clamp(0.0, 1.0);
                                            let ny0 =
                                                (1.0 - b.top().value / page_h).clamp(0.0, 1.0);
                                            let ny1 =
                                                (1.0 - b.bottom().value / page_h).clamp(0.0, 1.0);
                                            rects.push([
                                                nx0.min(nx1),
                                                ny0.min(ny1),
                                                nx0.max(nx1),
                                                ny0.max(ny1),
                                            ]);
                                            matched_str.push_str(&seg.text());
                                        }
                                        if !rects.is_empty() {
                                            let snippet = extract_context_snippet(
                                                &full_text,
                                                &lower_full,
                                                &lower_q,
                                                &mut search_from,
                                                &matched_str,
                                            );
                                            hits.push(SearchHit {
                                                page_index: page_idx,
                                                rects,
                                                snippet,
                                            });
                                            if hits.len() >= 1000 {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            if hits.len() >= 1000 {
                                break;
                            }
                        }
                    }
                }
                let _ = evt_tx.send(WorkerEvent::SearchFinished {
                    doc_id,
                    search_id,
                    matches: hits,
                });
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExtractPageText { doc_id, page_index } => {
                if let Some(doc) = docs.get(&doc_id) {
                    if let Ok(page) = doc.pages().get(page_index as i32) {
                        if let Ok(text) = page.text() {
                            let _ = evt_tx.send(WorkerEvent::PageTextExtracted {
                                page_index,
                                text: text.all(),
                            });
                            egui_ctx.request_repaint();
                        }
                    }
                }
            }
            WorkerCmd::ComputeStats { doc_id } => {
                if let Some(doc) = docs.get(&doc_id) {
                    let mut words = 0usize;
                    let mut chars = 0usize;
                    for page in doc.pages().iter() {
                        if let Ok(t) = page.text() {
                            let s = t.all();
                            words += s.split_whitespace().count();
                            chars += s.chars().filter(|c| !c.is_whitespace()).count();
                        }
                    }
                    let form_fields = collect_form_fields(doc).len();
                    let _ = evt_tx.send(WorkerEvent::StatsReady {
                        doc_id,
                        stats: DocStats {
                            words,
                            chars,
                            form_fields,
                        },
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::SaveDocument {
                doc_id,
                dest_path,
                in_place,
                annotations,
            } => {
                let result = (|| -> Result<u64, String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not loaded".to_string());
                    };

                    // Commit pending user annotations into the live PDF document
                    commit_annotations_to_doc(doc, &annotations)?;

                    // Save to bytes first so Windows file locks don't block in-place saves
                    let bytes = doc
                        .save_to_bytes()
                        .map_err(|e| format!("Failed to serialize PDF: {e}"))?;

                    if in_place {
                        // Drop old document handle before overwriting the file on Windows
                        docs.remove(&doc_id);
                        std::fs::write(&dest_path, &bytes)
                            .map_err(|e| format!("Failed to write file: {e}"))?;
                        let reopened = pdfium
                            .load_pdf_from_file(&dest_path, None)
                            .map_err(|e| format!("Saved file, but reload failed: {e}"))?;
                        docs.insert(doc_id, reopened);
                    } else {
                        std::fs::write(&dest_path, &bytes)
                            .map_err(|e| format!("Failed to write file: {e}"))?;
                    }

                    Ok(bytes.len() as u64)
                })();

                match result {
                    Ok(file_size) => {
                        let _ = evt_tx.send(WorkerEvent::SavedDocument {
                            doc_id,
                            dest_path,
                            in_place,
                            file_size,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::UpdateFormField {
                doc_id,
                page_index,
                field_name,
                value,
            } => {
                let mut updated = false;
                if let Some(doc) = docs.get_mut(&doc_id) {
                    if let Ok(mut page) = doc.pages().get(page_index as i32) {
                        for mut annot in page.annotations_mut().iter() {
                            if let Some(widget) = annot.as_widget_annotation_mut() {
                                if let Some(field) = widget.form_field_mut() {
                                    let name = field.name().unwrap_or_default();
                                    if name == field_name {
                                        match (&value, field) {
                                            (
                                                FormFieldValue::Text(val),
                                                PdfFormField::Text(tf),
                                            ) => {
                                                if tf.set_value(val).is_ok() {
                                                    updated = true;
                                                }
                                            }
                                            (
                                                FormFieldValue::Checkbox(chk),
                                                PdfFormField::Checkbox(cb),
                                            ) => {
                                                if cb.set_checked(*chk).is_ok() {
                                                    updated = true;
                                                }
                                            }
                                            _ => {}
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if updated {
                        let pages = collect_page_sizes(doc);
                        let form_fields = collect_form_fields(doc);
                        let _ = evt_tx.send(WorkerEvent::PagesMutated {
                            doc_id,
                            pages,
                            form_fields,
                            message: format!("Updated form field \"{field_name}\""),
                        });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::EditTextObject {
                doc_id,
                page_index,
                obj_index,
                new_text,
                font_size,
                color,
                bold,
            } => {
                let res = (|| -> Result<(), String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let font = if bold {
                        doc.fonts_mut().helvetica_bold()
                    } else {
                        doc.fonts_mut().helvetica()
                    };
                    let mut page = doc
                        .pages()
                        .get(page_index as i32)
                        .map_err(|e| format!("Page error: {e}"))?;

                    let orig_bounds = {
                        let obj = page
                            .objects()
                            .get(obj_index)
                            .map_err(|e| format!("Text object not found: {e}"))?;
                        obj.bounds()
                            .map(|q| q.to_rect())
                            .map_err(|e| format!("Bounds error: {e}"))?
                    };

                    page.objects_mut()
                        .remove_object_at_index(obj_index)
                        .map_err(|e| format!("Failed removing old text object: {e}"))?;

                    let col = PdfColor::new(color[0], color[1], color[2], 255);
                    let mut replacement = PdfPageTextObject::new(
                        doc,
                        &new_text,
                        font,
                        PdfPoints::new(font_size.clamp(6.0, 96.0)),
                    )
                    .map_err(|e| format!("Failed creating edited text: {e}"))?;
                    let _ = replacement.set_fill_color(col);
                    let _ = replacement.translate(
                        orig_bounds.left(),
                        PdfPoints::new(orig_bounds.bottom().value + font_size * 0.15),
                    );
                    page.objects_mut()
                        .add_text_object(replacement)
                        .map_err(|e| format!("Failed inserting edited text: {e}"))?;
                    let _ = page.regenerate_content();
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: "Text updated (Ctrl+S to save PDF)".to_string(),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::DeleteTextObject {
                doc_id,
                page_index,
                obj_index,
            } => {
                let res = (|| -> Result<(), String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut page = doc
                        .pages()
                        .get(page_index as i32)
                        .map_err(|e| format!("Page error: {e}"))?;
                    page.objects_mut()
                        .remove_object_at_index(obj_index)
                        .map_err(|e| format!("Failed deleting text block: {e}"))?;
                    let _ = page.regenerate_content();
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: "Deleted text block (Ctrl+S to save PDF)".to_string(),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::RotatePagePermanent {
                doc_id,
                page_index,
                clockwise,
            } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    if let Ok(mut page) = doc.pages().get(page_index as i32) {
                        let cur = page.rotation().unwrap_or(PdfPageRenderRotation::None);
                        let next = match (cur, clockwise) {
                            (PdfPageRenderRotation::None, true) => PdfPageRenderRotation::Degrees90,
                            (PdfPageRenderRotation::Degrees90, true) => {
                                PdfPageRenderRotation::Degrees180
                            }
                            (PdfPageRenderRotation::Degrees180, true) => {
                                PdfPageRenderRotation::Degrees270
                            }
                            (PdfPageRenderRotation::Degrees270, true) => {
                                PdfPageRenderRotation::None
                            }
                            (PdfPageRenderRotation::None, false) => {
                                PdfPageRenderRotation::Degrees270
                            }
                            (PdfPageRenderRotation::Degrees270, false) => {
                                PdfPageRenderRotation::Degrees180
                            }
                            (PdfPageRenderRotation::Degrees180, false) => {
                                PdfPageRenderRotation::Degrees90
                            }
                            (PdfPageRenderRotation::Degrees90, false) => {
                                PdfPageRenderRotation::None
                            }
                        };
                        page.set_rotation(next);
                        let pages = collect_page_sizes(doc);
                        let form_fields = collect_form_fields(doc);
                        let _ = evt_tx.send(WorkerEvent::PagesMutated {
                            doc_id,
                            pages,
                            form_fields,
                            message: format!("Rotated page {}", page_index + 1),
                        });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::DeletePage { doc_id, page_index } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    if doc.pages().len() <= 1 {
                        let _ = evt_tx.send(WorkerEvent::ToolError(
                            "Cannot delete the only page in a PDF.".to_string(),
                        ));
                    } else if let Ok(page) = doc.pages().get(page_index as i32) {
                        if page.delete().is_ok() {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: format!("Deleted page {} (Ctrl+S to save)", page_index + 1),
                            });
                        }
                    }
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::MovePage {
                doc_id,
                from_index,
                to_index,
            } => {
                let res = (|| -> Result<(), String> {
                    let Some(old_doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let n = old_doc.pages().len() as usize;
                    if from_index >= n || to_index >= n || from_index == to_index {
                        return Ok(());
                    }
                    let mut order: Vec<usize> = (0..n).collect();
                    let moved = order.remove(from_index);
                    order.insert(to_index, moved);

                    let mut new_doc = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Failed to create reordered PDF: {e}"))?;
                    for (dst_idx, src_idx) in order.into_iter().enumerate() {
                        new_doc
                            .pages_mut()
                            .copy_page_from_document(old_doc, src_idx as i32, dst_idx as i32)
                            .map_err(|e| format!("Failed copying page: {e}"))?;
                    }
                    docs.insert(doc_id, new_doc);
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: format!(
                                    "Moved page {} to position {} (Ctrl+S to save)",
                                    from_index + 1,
                                    to_index + 1
                                ),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::InsertBlankPage { doc_id, at_index } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    let ref_size = doc
                        .pages()
                        .get((at_index.saturating_sub(1)) as i32)
                        .ok()
                        .map(|p| PdfPagePaperSize::Custom(p.width(), p.height()))
                        .unwrap_or_else(PdfPagePaperSize::a4);
                    let idx = (at_index as i32).clamp(0, doc.pages().len());
                    if doc.pages_mut().create_page_at_index(ref_size, idx).is_ok() {
                        let pages = collect_page_sizes(doc);
                        let form_fields = collect_form_fields(doc);
                        let _ = evt_tx.send(WorkerEvent::PagesMutated {
                            doc_id,
                            pages,
                            form_fields,
                            message: format!(
                                "Inserted blank page at position {} (Ctrl+S to save)",
                                idx + 1
                            ),
                        });
                    }
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::ApplyWatermark { doc_id, spec } => {
                let res = (|| -> Result<(), String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let font = doc.fonts_mut().helvetica_bold();
                    let color =
                        PdfColor::new(spec.color[0], spec.color[1], spec.color[2], spec.alpha);
                    let page_count = doc.pages().len();
                    for i in 0..page_count {
                        let mut page = doc
                            .pages()
                            .get(i)
                            .map_err(|e| format!("Page error: {e}"))?;
                        let pw = page.width().value;
                        let ph = page.height().value;
                        let mut text_obj = PdfPageTextObject::new(
                            doc,
                            &spec.text,
                            font,
                            PdfPoints::new(spec.font_size),
                        )
                        .map_err(|e| format!("Watermark text error: {e}"))?;
                        let _ = text_obj.set_fill_color(color);
                        let approx_w = spec.text.len() as f32 * spec.font_size * 0.55;
                        let cx = ((pw - approx_w) * 0.5).max(36.0);
                        let cy = (ph * 0.5) - spec.font_size * 0.35;
                        let _ = text_obj.translate(PdfPoints::new(cx), PdfPoints::new(cy));
                        page.objects_mut()
                            .add_text_object(text_obj)
                            .map_err(|e| format!("Add watermark failed: {e}"))?;
                        let _ = page.regenerate_content();
                    }
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: "Watermark applied to all pages (Ctrl+S to save)"
                                    .to_string(),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExtractPages {
                doc_id,
                pages,
                dest_path,
            } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut out_doc = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create PDF failed: {e}"))?;
                    let total = doc.pages().len() as usize;
                    let mut count = 0usize;
                    for p in pages {
                        if p < total {
                            out_doc
                                .pages_mut()
                                .copy_page_from_document(doc, p as i32, count as i32)
                                .map_err(|e| format!("Copy page failed: {e}"))?;
                            count += 1;
                        }
                    }
                    if count == 0 {
                        return Err("No valid pages selected.".to_string());
                    }
                    out_doc
                        .save_to_file(&dest_path)
                        .map_err(|e| format!("Save extracted PDF failed: {e}"))?;
                    Ok(count)
                })();
                match res {
                    Ok(count) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Extracted {count} page(s) to {}", dest_path.display()),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::SplitPdf {
                doc_id,
                split_every,
                dest_dir,
                base_name,
            } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let total = doc.pages().len() as usize;
                    let step = split_every.max(1);
                    let mut files = 0usize;
                    let mut start = 0usize;
                    while start < total {
                        let end = (start + step).min(total);
                        let mut out_doc = pdfium
                            .create_new_pdf()
                            .map_err(|e| format!("Create PDF failed: {e}"))?;
                        for (dst, src) in (start..end).enumerate() {
                            out_doc
                                .pages_mut()
                                .copy_page_from_document(doc, src as i32, dst as i32)
                                .map_err(|e| format!("Copy page failed: {e}"))?;
                        }
                        files += 1;
                        let out_path = dest_dir.join(format!("{base_name}_part{files}.pdf"));
                        out_doc
                            .save_to_file(&out_path)
                            .map_err(|e| format!("Failed saving split file: {e}"))?;
                        start = end;
                    }
                    Ok(files)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Split PDF into {n} files in {}", dest_dir.display()),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::MergePdfs { paths, dest_path } => {
                let res = (|| -> Result<usize, String> {
                    let mut out_doc = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create PDF failed: {e}"))?;
                    let mut count = 0usize;
                    for p in &paths {
                        let src = pdfium
                            .load_pdf_from_file(p, None)
                            .map_err(|e| format!("Failed reading {}: {e}", p.display()))?;
                        out_doc
                            .pages_mut()
                            .append(&src)
                            .map_err(|e| format!("Merge failed on {}: {e}", p.display()))?;
                        count += 1;
                    }
                    out_doc
                        .save_to_file(&dest_path)
                        .map_err(|e| format!("Save merged PDF failed: {e}"))?;
                    Ok(count)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Merged {n} PDFs into {}", dest_path.display()),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ImagesToPdf {
                image_paths,
                dest_path,
            } => {
                let res = (|| -> Result<usize, String> {
                    let mut out_doc = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create PDF failed: {e}"))?;
                    let mut count = 0usize;
                    for img_path in &image_paths {
                        let dyn_img = image::open(img_path).map_err(|e| {
                            format!("Could not decode {}: {e}", img_path.display())
                        })?;
                        let w_pt = (dyn_img.width() as f32 * 0.75).clamp(72.0, 1440.0);
                        let h_pt = (dyn_img.height() as f32 * 0.75).clamp(72.0, 1440.0);
                        let mut page = out_doc
                            .pages_mut()
                            .create_page_at_end(PdfPagePaperSize::Custom(
                                PdfPoints::new(w_pt),
                                PdfPoints::new(h_pt),
                            ))
                            .map_err(|e| format!("Create page failed: {e}"))?;
                        let img_obj = PdfPageImageObject::new_with_size(
                            &out_doc,
                            &dyn_img,
                            PdfPoints::new(w_pt),
                            PdfPoints::new(h_pt),
                        )
                        .map_err(|e| format!("Create image object failed: {e}"))?;
                        page.objects_mut()
                            .add_image_object(img_obj)
                            .map_err(|e| format!("Embed image failed: {e}"))?;
                        let _ = page.regenerate_content();
                        count += 1;
                    }
                    out_doc
                        .save_to_file(&dest_path)
                        .map_err(|e| format!("Save PDF failed: {e}"))?;
                    Ok(count)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Created PDF from {n} image(s)"),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExportImages {
                doc_id,
                pages,
                dpi,
                jpeg,
                dest_dir,
                base_name,
            } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut exported = 0usize;
                    let ext = if jpeg { "jpg" } else { "png" };
                    for p in pages {
                        let Ok(page) = doc.pages().get(p as i32) else {
                            continue;
                        };
                        let px_w = ((page.width().value / 72.0) * dpi as f32)
                            .round()
                            .clamp(200.0, 5000.0) as i32;
                        let cfg = PdfRenderConfig::new()
                            .set_target_width(px_w)
                            .render_annotations(true)
                            .render_form_data(true);
                        let bmp = page
                            .render_with_config(&cfg)
                            .map_err(|e| format!("Render page {} failed: {e}", p + 1))?;
                        let dyn_img = bmp
                            .as_image()
                            .map_err(|e| format!("Convert bitmap failed: {e}"))?;
                        let out_path =
                            dest_dir.join(format!("{base_name}_page_{:03}.{ext}", p + 1));
                        if jpeg {
                            dyn_img
                                .to_rgb8()
                                .save_with_format(&out_path, image::ImageFormat::Jpeg)
                                .map_err(|e| format!("Save JPEG failed: {e}"))?;
                        } else {
                            dyn_img
                                .to_rgba8()
                                .save_with_format(&out_path, image::ImageFormat::Png)
                                .map_err(|e| format!("Save PNG failed: {e}"))?;
                        }
                        exported += 1;
                    }
                    Ok(exported)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!(
                                "Exported {n} page image(s) ({dpi} DPI) to {}",
                                dest_dir.display()
                            ),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExportText { doc_id, dest_path } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut out = String::new();
                    let count = doc.pages().len() as usize;
                    for (idx, page) in doc.pages().iter().enumerate() {
                        out.push_str(&format!("--- Page {} ---\r\n", idx + 1));
                        if let Ok(t) = page.text() {
                            out.push_str(&t.all());
                        }
                        out.push_str("\r\n\r\n");
                    }
                    std::fs::write(&dest_path, out)
                        .map_err(|e| format!("Failed writing text file: {e}"))?;
                    Ok(count)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Exported text from {n} pages to {}", dest_path.display()),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::RenderSnapshot {
                doc_id,
                page_index,
                norm_rect,
                rotation_steps,
                dpi,
                save_path,
            } => {
                let res = (|| -> Result<(usize, usize, Vec<u8>, Option<PathBuf>), String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let page = doc
                        .pages()
                        .get(page_index as i32)
                        .map_err(|e| format!("Page error: {e}"))?;
                    let px_w = ((page.width().value / 72.0) * dpi as f32)
                        .round()
                        .clamp(600.0, 4096.0) as i32;
                    let cfg = PdfRenderConfig::new()
                        .set_target_width(px_w)
                        .rotate(steps_to_rotation(rotation_steps), true)
                        .render_annotations(true)
                        .render_form_data(true);
                    let bmp = page
                        .render_with_config(&cfg)
                        .map_err(|e| format!("Snapshot render failed: {e}"))?;
                    let full_w = bmp.width() as usize;
                    let full_h = bmp.height() as usize;
                    let full_rgba = bmp.as_rgba_bytes();

                    let x0 = ((norm_rect[0] * full_w as f32).round() as usize).min(full_w);
                    let y0 = ((norm_rect[1] * full_h as f32).round() as usize).min(full_h);
                    let x1 = ((norm_rect[2] * full_w as f32).round() as usize).min(full_w);
                    let y1 = ((norm_rect[3] * full_h as f32).round() as usize).min(full_h);
                    let cw = x1.saturating_sub(x0).max(1);
                    let ch = y1.saturating_sub(y0).max(1);

                    let mut cropped = vec![0u8; cw * ch * 4];
                    for row in 0..ch {
                        let src_off = ((y0 + row) * full_w + x0) * 4;
                        let dst_off = row * cw * 4;
                        let row_bytes = cw * 4;
                        if src_off + row_bytes <= full_rgba.len() {
                            cropped[dst_off..dst_off + row_bytes]
                                .copy_from_slice(&full_rgba[src_off..src_off + row_bytes]);
                        }
                    }

                    if let Some(ref path) = save_path {
                        if let Some(img) =
                            image::RgbaImage::from_raw(cw as u32, ch as u32, cropped.clone())
                        {
                            img.save_with_format(path, image::ImageFormat::Png)
                                .map_err(|e| format!("Failed saving snapshot PNG: {e}"))?;
                        }
                    }

                    Ok((cw, ch, cropped, save_path))
                })();
                match res {
                    Ok((width, height, rgba, saved_path)) => {
                        let _ = evt_tx.send(WorkerEvent::SnapshotReady {
                            width,
                            height,
                            rgba,
                            saved_path,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::PrintDocument { doc_id, job, title } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut bitmaps = Vec::with_capacity(job.pages.len());
                    for &p in &job.pages {
                        let Ok(page) = doc.pages().get(p as i32) else {
                            continue;
                        };
                        let px_w = ((page.width().value / 72.0) * job.dpi as f32)
                            .round()
                            .clamp(600.0, 3200.0) as i32;
                        let cfg = PdfRenderConfig::new()
                            .set_target_width(px_w)
                            .render_annotations(true)
                            .render_form_data(true);
                        if let Ok(bmp) = page.render_with_config(&cfg) {
                            bitmaps.push((
                                bmp.width() as usize,
                                bmp.height() as usize,
                                bmp.as_rgba_bytes(),
                            ));
                        }
                    }
                    print_win::print_rgba_pages(job.hdc_raw, &title, &bitmaps)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Sent {n} page(s) to printer"),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::RunOcrPage { doc_id, page_index } => {
                let res = (|| -> Result<String, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let page = doc
                        .pages()
                        .get(page_index as i32)
                        .map_err(|e| format!("Page error: {e}"))?;
                    let px_w = ((page.width().value / 72.0) * 240.0)
                        .round()
                        .clamp(800.0, 3200.0) as i32;
                    let cfg = PdfRenderConfig::new()
                        .set_target_width(px_w)
                        .render_annotations(true)
                        .render_form_data(true);
                    let bmp = page
                        .render_with_config(&cfg)
                        .map_err(|e| format!("Render for OCR failed: {e}"))?;
                    let img = bmp
                        .as_image()
                        .map_err(|e| format!("Image conversion failed: {e}"))?;
                    let tmp_png = std::env::temp_dir().join(format!(
                        "rust_pdf_ocr_{}_{}.png",
                        doc_id, page_index
                    ));
                    img.to_rgba8()
                        .save_with_format(&tmp_png, image::ImageFormat::Png)
                        .map_err(|e| format!("Temp PNG save failed: {e}"))?;
                    let text = win_services::run_windows_ocr(&tmp_png);
                    let _ = std::fs::remove_file(&tmp_png);
                    text
                })();
                match res {
                    Ok(text) => {
                        let _ = evt_tx.send(WorkerEvent::OcrReady { page_index, text });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ReadAloudPage { doc_id, page_index } => {
                if let Some(doc) = docs.get(&doc_id) {
                    if let Ok(page) = doc.pages().get(page_index as i32) {
                        let text = page.text().map(|t| t.all()).unwrap_or_default();
                        let _ = evt_tx.send(WorkerEvent::ReadAloudText { page_index, text });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::ApplyRedactions { doc_id, redactions } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    // Group redactions by page
                    let mut by_page: HashMap<usize, Vec<[f32; 4]>> = HashMap::new();
                    for (p, r) in &redactions {
                        by_page.entry(*p).or_default().push(*r);
                    }
                    let mut count = 0usize;
                    for (p_idx, rects) in by_page {
                        let Ok(mut page) = doc.pages().get(p_idx as i32) else {
                            continue;
                        };
                        let pw = page.width().value.max(1.0);
                        let ph = page.height().value.max(1.0);

                        // 1. Permanently remove any text object intersecting a redaction rectangle
                        let mut to_remove: Vec<usize> = Vec::new();
                        for (oi, obj) in page.objects().iter().enumerate() {
                            if obj.as_text_object().is_some() {
                                if let Ok(q) = obj.bounds() {
                                    let b = q.to_rect();
                                    let ox0 = b.left().value / pw;
                                    let ox1 = b.right().value / pw;
                                    let oy0 = 1.0 - b.top().value / ph;
                                    let oy1 = 1.0 - b.bottom().value / ph;
                                    let hits = rects.iter().any(|r| {
                                        ox1 >= r[0] && ox0 <= r[2] && oy1 >= r[1] && oy0 <= r[3]
                                    });
                                    if hits {
                                        to_remove.push(oi);
                                    }
                                }
                            }
                        }
                        for oi in to_remove.into_iter().rev() {
                            let _ = page.objects_mut().remove_object_at_index(oi);
                        }

                        // 2. Render page with solid black boxes burned into pixels (so even scanned image text underneath is irreversibly destroyed!)
                        let px_w = ((pw / 72.0) * 200.0).round().clamp(600.0, 3000.0) as i32;
                        let cfg = PdfRenderConfig::new()
                            .set_target_width(px_w)
                            .render_annotations(true)
                            .render_form_data(true);
                        let burned_opt = page
                            .render_with_config(&cfg)
                            .ok()
                            .and_then(|bmp| bmp.as_image().ok())
                            .map(|dyn_img| {
                                let mut rgba_img = dyn_img.to_rgba8();
                                let iw = rgba_img.width();
                                let ih = rgba_img.height();
                                for r in &rects {
                                    let x0 = ((r[0] * iw as f32).round() as u32).min(iw);
                                    let y0 = ((r[1] * ih as f32).round() as u32).min(ih);
                                    let x1 = ((r[2] * iw as f32).round() as u32).min(iw);
                                    let y1 = ((r[3] * ih as f32).round() as u32).min(ih);
                                    for py in y0..y1 {
                                        for px in x0..x1 {
                                            rgba_img.put_pixel(px, py, image::Rgba([0, 0, 0, 255]));
                                        }
                                    }
                                    count += 1;
                                }
                                image::DynamicImage::ImageRgba8(rgba_img)
                            });
                        if let Some(burned) = burned_opt {
                            // Replace all page content with the sanitized burned-in image
                            let obj_len = page.objects().len();
                            for oi in (0..obj_len).rev() {
                                let _ = page.objects_mut().remove_object_at_index(oi);
                            }
                            if let Ok(img_obj) = PdfPageImageObject::new_with_size(
                                doc,
                                &burned,
                                PdfPoints::new(pw),
                                PdfPoints::new(ph),
                            ) {
                                let _ = page.objects_mut().add_image_object(img_obj);
                            }
                        }
                        let _ = page.regenerate_content();
                    }
                    Ok(count)
                })();
                match res {
                    Ok(n) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: format!(
                                    "Permanently redacted {n} region(s) — press Ctrl+S to save"
                                ),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::FlattenDocument { doc_id } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    let count = doc.pages().len();
                    for i in 0..count {
                        if let Ok(mut page) = doc.pages().get(i) {
                            let _ = page.flatten();
                        }
                    }
                    let pages = collect_page_sizes(doc);
                    let form_fields = collect_form_fields(doc);
                    let _ = evt_tx.send(WorkerEvent::PagesMutated {
                        doc_id,
                        pages,
                        form_fields,
                        message: format!(
                            "Flattened {count} page(s) — annotations & forms baked in (Ctrl+S to save)"
                        ),
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::StripMetadata { doc_id } => {
                let res = (|| -> Result<(), String> {
                    let Some(old_doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut clean = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Failed creating clean PDF: {e}"))?;
                    clean
                        .pages_mut()
                        .append(old_doc)
                        .map_err(|e| format!("Failed copying pages: {e}"))?;
                    docs.insert(doc_id, clean);
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: "Stripped hidden PDF metadata (Ctrl+S to save)".to_string(),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::EncryptSavePdf {
                doc_id,
                dest_path,
                user_password,
                owner_password,
                annotations,
            } => {
                let res = (|| -> Result<(), String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    commit_annotations_to_doc(doc, &annotations)?;
                    let bytes = doc
                        .save_to_bytes()
                        .map_err(|e| format!("Serialize PDF failed: {e}"))?;
                    let mut lodoc = lopdf::Document::load_mem(&bytes)
                        .map_err(|e| format!("Encryption parser error: {e}"))?;
                    let version = lopdf::encryption::EncryptionVersion::V2 {
                        document: &lodoc,
                        owner_password: &owner_password,
                        user_password: &user_password,
                        key_length: 16,
                        permissions: lopdf::encryption::Permissions::all(),
                    };
                    let state = lopdf::encryption::EncryptionState::try_from(version)
                        .map_err(|e| format!("Encryption init error: {e:?}"))?;
                    lodoc
                        .encrypt(&state)
                        .map_err(|e| format!("PDF encryption failed: {e}"))?;
                    lodoc
                        .save(&dest_path)
                        .map_err(|e| format!("Failed writing encrypted PDF: {e}"))?;
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!(
                                "Saved password-protected PDF to {}",
                                dest_path.display()
                            ),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::CompressPdf {
                doc_id,
                dpi,
                jpeg_quality,
                dest_path,
            } => {
                let res = (|| -> Result<(u64, u64), String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let orig_bytes = doc.save_to_bytes().map(|b| b.len() as u64).unwrap_or(0);
                    let mut out_doc = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create PDF failed: {e}"))?;

                    let count = doc.pages().len();
                    for i in 0..count {
                        let Ok(page) = doc.pages().get(i) else {
                            continue;
                        };
                        let pw = page.width().value.max(1.0);
                        let ph = page.height().value.max(1.0);
                        let px_w = ((pw / 72.0) * dpi as f32).round().clamp(300.0, 2600.0) as i32;
                        let cfg = PdfRenderConfig::new()
                            .set_target_width(px_w)
                            .render_annotations(true)
                            .render_form_data(true);
                        let bmp = page
                            .render_with_config(&cfg)
                            .map_err(|e| format!("Render page failed: {e}"))?;
                        let rgb = bmp
                            .as_image()
                            .map_err(|e| format!("Image err: {e}"))?
                            .to_rgb8();

                        let mut jpeg_buf = std::io::Cursor::new(Vec::<u8>::new());
                        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                            &mut jpeg_buf,
                            jpeg_quality,
                        );
                        enc.encode(
                            rgb.as_raw(),
                            rgb.width(),
                            rgb.height(),
                            image::ExtendedColorType::Rgb8,
                        )
                        .map_err(|e| format!("JPEG encode failed: {e}"))?;
                        jpeg_buf.set_position(0);

                        let mut new_page = out_doc
                            .pages_mut()
                            .create_page_at_end(PdfPagePaperSize::Custom(
                                PdfPoints::new(pw),
                                PdfPoints::new(ph),
                            ))
                            .map_err(|e| format!("Create compressed page failed: {e}"))?;
                        let mut img_obj =
                            PdfPageImageObject::new_from_jpeg_reader(&out_doc, jpeg_buf)
                                .map_err(|e| format!("Embed JPEG failed: {e}"))?;
                        let _ = img_obj.scale(pw, ph);
                        let _ = new_page.objects_mut().add_image_object(img_obj);
                        let _ = new_page.regenerate_content();
                    }

                    out_doc
                        .save_to_file(&dest_path)
                        .map_err(|e| format!("Save compressed PDF failed: {e}"))?;
                    let new_bytes = std::fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
                    Ok((orig_bytes, new_bytes))
                })();
                match res {
                    Ok((orig, new_sz)) => {
                        let pct = if orig > 0 {
                            ((1.0 - (new_sz as f64 / orig as f64)) * 100.0).round() as i64
                        } else {
                            0
                        };
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!(
                                "Compressed PDF: {:.2} MB → {:.2} MB ({pct}% saved)",
                                orig as f64 / 1_048_576.0,
                                new_sz as f64 / 1_048_576.0
                            ),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::CropPages {
                doc_id,
                pages: target_pages,
                margins,
            } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    let mut cropped = 0usize;
                    for p_idx in target_pages {
                        if let Ok(mut page) = doc.pages().get(p_idx as i32) {
                            let media = page
                                .boundaries()
                                .media()
                                .map(|b| b.bounds)
                                .unwrap_or_else(|_| {
                                    PdfRect::new(
                                        PdfPoints::new(0.0),
                                        PdfPoints::new(0.0),
                                        page.height(),
                                        page.width(),
                                    )
                                });
                            let mw = (media.right().value - media.left().value).max(10.0);
                            let mh = (media.top().value - media.bottom().value).max(10.0);
                            let new_l = media.left().value + mw * margins.left;
                            let new_r = (media.right().value - mw * margins.right).max(new_l + 36.0);
                            let new_b = media.bottom().value + mh * margins.bottom;
                            let new_t = (media.top().value - mh * margins.top).max(new_b + 36.0);
                            let crop_rect = PdfRect::new(
                                PdfPoints::new(new_b),
                                PdfPoints::new(new_l),
                                PdfPoints::new(new_t),
                                PdfPoints::new(new_r),
                            );
                            if page.boundaries_mut().set_crop(crop_rect).is_ok() {
                                cropped += 1;
                            }
                        }
                    }
                    let pages = collect_page_sizes(doc);
                    let form_fields = collect_form_fields(doc);
                    let _ = evt_tx.send(WorkerEvent::PagesMutated {
                        doc_id,
                        pages,
                        form_fields,
                        message: format!("Cropped {cropped} page(s) (Ctrl+S to save)"),
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::AddHeadersFooters { doc_id, spec } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get_mut(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let font = doc.fonts_mut().helvetica();
                    let col = PdfColor::new(72, 78, 92, 255);
                    let total = doc.pages().len() as usize;
                    for i in 0..total {
                        let Ok(mut page) = doc.pages().get(i as i32) else {
                            continue;
                        };
                        let pw = page.width().value;
                        let ph = page.height().value;
                        if !spec.header_text.is_empty() {
                            if let Ok(mut tobj) = PdfPageTextObject::new(
                                doc,
                                &spec.header_text,
                                font,
                                PdfPoints::new(spec.font_size),
                            ) {
                                let _ = tobj.set_fill_color(col);
                                let _ = tobj.translate(
                                    PdfPoints::new(36.0),
                                    PdfPoints::new((ph - 26.0).max(12.0)),
                                );
                                let _ = page.objects_mut().add_text_object(tobj);
                            }
                        }
                        if !spec.footer_text.is_empty() {
                            if let Ok(mut tobj) = PdfPageTextObject::new(
                                doc,
                                &spec.footer_text,
                                font,
                                PdfPoints::new(spec.font_size),
                            ) {
                                let _ = tobj.set_fill_color(col);
                                let _ = tobj.translate(PdfPoints::new(36.0), PdfPoints::new(18.0));
                                let _ = page.objects_mut().add_text_object(tobj);
                            }
                        }
                        if spec.include_page_numbers {
                            let label = format!("Page {} of {}", i + 1, total);
                            if let Ok(mut tobj) = PdfPageTextObject::new(
                                doc,
                                &label,
                                font,
                                PdfPoints::new(spec.font_size),
                            ) {
                                let _ = tobj.set_fill_color(col);
                                let approx_w = label.len() as f32 * spec.font_size * 0.55;
                                let x = (pw - approx_w - 36.0).max(36.0);
                                let y = if spec.page_num_at_top {
                                    (ph - 26.0).max(12.0)
                                } else {
                                    18.0
                                };
                                let _ = tobj.translate(PdfPoints::new(x), PdfPoints::new(y));
                                let _ = page.objects_mut().add_text_object(tobj);
                            }
                        }
                        let _ = page.regenerate_content();
                    }
                    Ok(total)
                })();
                match res {
                    Ok(n) => {
                        if let Some(doc) = docs.get(&doc_id) {
                            let pages = collect_page_sizes(doc);
                            let form_fields = collect_form_fields(doc);
                            let _ = evt_tx.send(WorkerEvent::PagesMutated {
                                doc_id,
                                pages,
                                form_fields,
                                message: format!(
                                    "Applied headers/footers & page numbers to {n} page(s) (Ctrl+S to save)"
                                ),
                            });
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::DeletePagesBatch {
                doc_id,
                pages: mut target,
            } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    target.sort_unstable();
                    target.dedup();
                    let total = doc.pages().len() as usize;
                    if target.len() >= total {
                        let _ = evt_tx.send(WorkerEvent::ToolError(
                            "Cannot delete every page in the document.".to_string(),
                        ));
                    } else {
                        let mut deleted = 0usize;
                        for p_idx in target.into_iter().rev() {
                            if let Ok(page) = doc.pages().get(p_idx as i32) {
                                if page.delete().is_ok() {
                                    deleted += 1;
                                }
                            }
                        }
                        let pages = collect_page_sizes(doc);
                        let form_fields = collect_form_fields(doc);
                        let _ = evt_tx.send(WorkerEvent::PagesMutated {
                            doc_id,
                            pages,
                            form_fields,
                            message: format!("Deleted {deleted} selected page(s) (Ctrl+S to save)"),
                        });
                    }
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::RotatePagesBatch {
                doc_id,
                pages: target,
                clockwise,
            } => {
                if let Some(doc) = docs.get_mut(&doc_id) {
                    let mut rotated = 0usize;
                    for p_idx in target {
                        if let Ok(mut page) = doc.pages().get(p_idx as i32) {
                            let cur = page.rotation().unwrap_or(PdfPageRenderRotation::None);
                            let next = match (cur, clockwise) {
                                (PdfPageRenderRotation::None, true) => {
                                    PdfPageRenderRotation::Degrees90
                                }
                                (PdfPageRenderRotation::Degrees90, true) => {
                                    PdfPageRenderRotation::Degrees180
                                }
                                (PdfPageRenderRotation::Degrees180, true) => {
                                    PdfPageRenderRotation::Degrees270
                                }
                                (PdfPageRenderRotation::Degrees270, true) => {
                                    PdfPageRenderRotation::None
                                }
                                (PdfPageRenderRotation::None, false) => {
                                    PdfPageRenderRotation::Degrees270
                                }
                                (PdfPageRenderRotation::Degrees270, false) => {
                                    PdfPageRenderRotation::Degrees180
                                }
                                (PdfPageRenderRotation::Degrees180, false) => {
                                    PdfPageRenderRotation::Degrees90
                                }
                                (PdfPageRenderRotation::Degrees90, false) => {
                                    PdfPageRenderRotation::None
                                }
                            };
                            page.set_rotation(next);
                            rotated += 1;
                        }
                    }
                    let pages = collect_page_sizes(doc);
                    let form_fields = collect_form_fields(doc);
                    let _ = evt_tx.send(WorkerEvent::PagesMutated {
                        doc_id,
                        pages,
                        form_fields,
                        message: format!("Rotated {rotated} selected page(s) (Ctrl+S to save)"),
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::CreateNotebookPdf {
                style,
                page_count,
                dest_path,
            } => {
                let res = (|| -> Result<(), String> {
                    let mut out = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create notebook failed: {e}"))?;
                    let w = 595.0f32;
                    let h = 842.0f32;
                    let line_col = PdfColor::new(205, 215, 232, 255);
                    let margin_col = PdfColor::new(244, 150, 150, 255);
                    for _ in 0..page_count.clamp(1, 50) {
                        let mut page = out
                            .pages_mut()
                            .create_page_at_end(PdfPagePaperSize::Custom(
                                PdfPoints::new(w),
                                PdfPoints::new(h),
                            ))
                            .map_err(|e| format!("Page error: {e}"))?;
                        match style {
                            NotebookStyle::Blank => {}
                            NotebookStyle::Lined => {
                                let mut y = 64.0f32;
                                while y < h - 54.0 {
                                    if let Ok(l) = PdfPagePathObject::new_line(
                                        &out,
                                        PdfPoints::new(40.0),
                                        PdfPoints::new(y),
                                        PdfPoints::new(w - 40.0),
                                        PdfPoints::new(y),
                                        line_col,
                                        PdfPoints::new(0.6),
                                    ) {
                                        let _ = page.objects_mut().add_path_object(l);
                                    }
                                    y += 24.0;
                                }
                                if let Ok(ml) = PdfPagePathObject::new_line(
                                    &out,
                                    PdfPoints::new(76.0),
                                    PdfPoints::new(36.0),
                                    PdfPoints::new(76.0),
                                    PdfPoints::new(h - 36.0),
                                    margin_col,
                                    PdfPoints::new(0.8),
                                ) {
                                    let _ = page.objects_mut().add_path_object(ml);
                                }
                            }
                            NotebookStyle::Grid => {
                                let step = 22.0f32;
                                let mut y = 36.0f32;
                                while y <= h - 36.0 {
                                    if let Ok(l) = PdfPagePathObject::new_line(
                                        &out,
                                        PdfPoints::new(36.0),
                                        PdfPoints::new(y),
                                        PdfPoints::new(w - 36.0),
                                        PdfPoints::new(y),
                                        line_col,
                                        PdfPoints::new(0.5),
                                    ) {
                                        let _ = page.objects_mut().add_path_object(l);
                                    }
                                    y += step;
                                }
                                let mut x = 36.0f32;
                                while x <= w - 36.0 {
                                    if let Ok(l) = PdfPagePathObject::new_line(
                                        &out,
                                        PdfPoints::new(x),
                                        PdfPoints::new(36.0),
                                        PdfPoints::new(x),
                                        PdfPoints::new(h - 36.0),
                                        line_col,
                                        PdfPoints::new(0.5),
                                    ) {
                                        let _ = page.objects_mut().add_path_object(l);
                                    }
                                    x += step;
                                }
                            }
                            NotebookStyle::Dotted => {
                                let step = 22.0f32;
                                let mut y = 40.0f32;
                                while y <= h - 40.0 {
                                    let mut x = 40.0f32;
                                    while x <= w - 40.0 {
                                        let r = PdfRect::new(
                                            PdfPoints::new(y - 0.8),
                                            PdfPoints::new(x - 0.8),
                                            PdfPoints::new(y + 0.8),
                                            PdfPoints::new(x + 0.8),
                                        );
                                        if let Ok(dot) = PdfPagePathObject::new_rect(
                                            &out,
                                            r,
                                            None,
                                            None,
                                            Some(PdfColor::new(160, 174, 192, 255)),
                                        ) {
                                            let _ = page.objects_mut().add_path_object(dot);
                                        }
                                        x += step;
                                    }
                                    y += step;
                                }
                            }
                        }
                        let _ = page.regenerate_content();
                    }
                    out.save_to_file(&dest_path)
                        .map_err(|e| format!("Save notebook failed: {e}"))?;
                    Ok(())
                })();
                match res {
                    Ok(()) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Created notebook PDF at {}", dest_path.display()),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::CreateNUpOrBooklet {
                doc_id,
                layout,
                dest_path,
            } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let total = doc.pages().len() as usize;
                    if total == 0 {
                        return Err("Document has no pages.".to_string());
                    }

                    // Determine source page order (with None for blank padding in Booklet mode)
                    let slots: Vec<Option<usize>> = match layout {
                        NUpLayout::TwoUp | NUpLayout::FourUp => (0..total).map(Some).collect(),
                        NUpLayout::Booklet => {
                            let padded = ((total + 3) / 4) * 4;
                            let mut order = Vec::with_capacity(padded);
                            let mut lo = 0usize;
                            let mut hi = padded - 1;
                            let mut flip = false;
                            while lo < hi {
                                let p_lo = if lo < total { Some(lo) } else { None };
                                let p_hi = if hi < total { Some(hi) } else { None };
                                if !flip {
                                    order.push(p_hi);
                                    order.push(p_lo);
                                } else {
                                    order.push(p_lo);
                                    order.push(p_hi);
                                }
                                lo += 1;
                                hi -= 1;
                                flip = !flip;
                            }
                            order
                        }
                    };

                    let mut out = pdfium
                        .create_new_pdf()
                        .map_err(|e| format!("Create N-Up PDF failed: {e}"))?;
                    // Landscape A4 sheet (842 x 595 pt)
                    let sw = 842.0f32;
                    let sh = 595.0f32;
                    let per_sheet = match layout {
                        NUpLayout::FourUp => 4,
                        NUpLayout::TwoUp | NUpLayout::Booklet => 2,
                    };
                    let mut sheets = 0usize;

                    for chunk in slots.chunks(per_sheet) {
                        let mut sheet = out
                            .pages_mut()
                            .create_page_at_end(PdfPagePaperSize::Custom(
                                PdfPoints::new(sw),
                                PdfPoints::new(sh),
                            ))
                            .map_err(|e| format!("Sheet create failed: {e}"))?;

                        let cells: Vec<(f32, f32, f32, f32)> = match layout {
                            NUpLayout::FourUp => vec![
                                (20.0, sh * 0.5 + 10.0, sw * 0.5 - 30.0, sh * 0.5 - 30.0),
                                (sw * 0.5 + 10.0, sh * 0.5 + 10.0, sw * 0.5 - 30.0, sh * 0.5 - 30.0),
                                (20.0, 20.0, sw * 0.5 - 30.0, sh * 0.5 - 30.0),
                                (sw * 0.5 + 10.0, 20.0, sw * 0.5 - 30.0, sh * 0.5 - 30.0),
                            ],
                            NUpLayout::TwoUp | NUpLayout::Booklet => vec![
                                (18.0, 18.0, sw * 0.5 - 27.0, sh - 36.0),
                                (sw * 0.5 + 9.0, 18.0, sw * 0.5 - 27.0, sh - 36.0),
                            ],
                        };

                        for (slot_opt, (cx, cy, cw, ch)) in chunk.iter().zip(cells.into_iter()) {
                            let Some(src_idx) = slot_opt else {
                                continue;
                            };
                            let Ok(src_page) = doc.pages().get(*src_idx as i32) else {
                                continue;
                            };
                            let cfg = PdfRenderConfig::new()
                                .set_target_width(1400)
                                .render_annotations(true)
                                .render_form_data(true);
                            if let Ok(bmp) = src_page.render_with_config(&cfg) {
                                if let Ok(dyn_img) = bmp.as_image() {
                                    let iw = dyn_img.width().max(1) as f32;
                                    let ih = dyn_img.height().max(1) as f32;
                                    let sc = (cw / iw).min(ch / ih);
                                    let dw = iw * sc;
                                    let dh = ih * sc;
                                    let ox = cx + (cw - dw) * 0.5;
                                    let oy = cy + (ch - dh) * 0.5;
                                    if let Ok(mut img_obj) = PdfPageImageObject::new_with_size(
                                        &out,
                                        &dyn_img,
                                        PdfPoints::new(dw),
                                        PdfPoints::new(dh),
                                    ) {
                                        let _ = img_obj
                                            .translate(PdfPoints::new(ox), PdfPoints::new(oy));
                                        let _ = sheet.objects_mut().add_image_object(img_obj);
                                    }
                                }
                            }
                        }
                        let _ = sheet.regenerate_content();
                        sheets += 1;
                    }

                    out.save_to_file(&dest_path)
                        .map_err(|e| format!("Save imposed PDF failed: {e}"))?;
                    Ok(sheets)
                })();
                match res {
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!(
                                "Created {n}-sheet N-Up / Booklet PDF at {}",
                                dest_path.display()
                            ),
                            open_pdf: Some(dest_path),
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExtractEmbeddedImages { doc_id, dest_dir } => {
                let res = (|| -> Result<usize, String> {
                    let Some(doc) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let mut count = 0usize;
                    for (p_idx, page) in doc.pages().iter().enumerate() {
                        for obj in page.objects().iter() {
                            if let Some(img_obj) = obj.as_image_object() {
                                if let Ok(dyn_img) = img_obj.get_raw_image() {
                                    count += 1;
                                    let out = dest_dir.join(format!(
                                        "page_{:03}_img_{:03}.png",
                                        p_idx + 1,
                                        count
                                    ));
                                    let _ = dyn_img
                                        .to_rgba8()
                                        .save_with_format(&out, image::ImageFormat::Png);
                                }
                            }
                        }
                    }
                    Ok(count)
                })();
                match res {
                    Ok(0) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: "No embedded images found in this PDF.".to_string(),
                            open_pdf: None,
                        });
                    }
                    Ok(n) => {
                        let _ = evt_tx.send(WorkerEvent::ToolMessage {
                            text: format!("Extracted {n} embedded image(s) to {}", dest_dir.display()),
                            open_pdf: None,
                        });
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::AuditDocument { doc_id } => {
                if let Some(doc) = docs.get(&doc_id) {
                    let mut fonts = Vec::<String>::new();
                    let mut external_links = Vec::<String>::new();
                    let mut internal_link_count = 0usize;
                    let mut image_count = 0usize;
                    let mut sizes = Vec::<String>::new();

                    for page in doc.pages().iter() {
                        let sz = format!(
                            "{:.1}×{:.1} in",
                            page.width().value / 72.0,
                            page.height().value / 72.0
                        );
                        if !sizes.contains(&sz) {
                            sizes.push(sz);
                        }
                        for obj in page.objects().iter() {
                            if let Some(t) = obj.as_text_object() {
                                let fname = t.font().name();
                                if !fname.is_empty() && !fonts.contains(&fname) {
                                    fonts.push(fname);
                                }
                            } else if obj.as_image_object().is_some() {
                                image_count += 1;
                            }
                        }
                        for link in page.links().iter() {
                            if let Some(act) = link.action() {
                                if let Some(uri) = act.as_uri_action() {
                                    if let Ok(u) = uri.uri() {
                                        if !external_links.contains(&u) {
                                            external_links.push(u);
                                        }
                                    }
                                } else {
                                    internal_link_count += 1;
                                }
                            } else if link.destination().is_some() {
                                internal_link_count += 1;
                            }
                        }
                    }
                    fonts.sort();
                    let _ = evt_tx.send(WorkerEvent::AuditReady {
                        doc_id,
                        report: AuditReport {
                            fonts,
                            external_links,
                            internal_link_count,
                            image_count,
                            page_size_summary: sizes.join(", "),
                        },
                    });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::ComparePdfs {
                doc_id,
                other_path,
                page_index,
            } => {
                let res = (|| -> Result<VisualDiffResult, String> {
                    let Some(doc_a) = docs.get(&doc_id) else {
                        return Err("Document not found".to_string());
                    };
                    let doc_b = pdfium
                        .load_pdf_from_file(&other_path, None)
                        .map_err(|e| format!("Could not open comparison PDF: {e}"))?;
                    let total_other = doc_b.pages().len() as usize;
                    let page_a = doc_a
                        .pages()
                        .get(page_index as i32)
                        .map_err(|e| format!("Page A error: {e}"))?;
                    let page_b = doc_b
                        .pages()
                        .get((page_index.min(total_other.saturating_sub(1))) as i32)
                        .map_err(|e| format!("Page B error: {e}"))?;

                    let target_w = 1000i32;
                    let cfg = PdfRenderConfig::new()
                        .set_target_width(target_w)
                        .render_annotations(true);
                    let bmp_a = page_a
                        .render_with_config(&cfg)
                        .map_err(|e| format!("Render A error: {e}"))?;
                    let bmp_b = page_b
                        .render_with_config(&cfg)
                        .map_err(|e| format!("Render B error: {e}"))?;

                    let w = bmp_a.width().min(bmp_b.width()) as usize;
                    let h = bmp_a.height().min(bmp_b.height()) as usize;
                    let rgba_a = bmp_a.as_rgba_bytes();
                    let rgba_b = bmp_b.as_rgba_bytes();

                    // Crop both to common (w, h) if aspect ratios differ slightly
                    let mut ca = vec![255u8; w * h * 4];
                    let mut cb = vec![255u8; w * h * 4];
                    let wa = bmp_a.width() as usize;
                    let wb = bmp_b.width() as usize;
                    for row in 0..h {
                        ca[row * w * 4..(row + 1) * w * 4]
                            .copy_from_slice(&rgba_a[row * wa * 4..(row * wa + w) * 4]);
                        cb[row * w * 4..(row + 1) * w * 4]
                            .copy_from_slice(&rgba_b[row * wb * 4..(row * wb + w) * 4]);
                    }
                    let (diff_rgba, changed_pct) = v4_tools::compute_visual_diff(w, h, &ca, &cb);
                    Ok(VisualDiffResult {
                        page_index,
                        total_other_pages: total_other,
                        width: w,
                        height: h,
                        diff_rgba,
                        changed_pct,
                    })
                })();
                match res {
                    Ok(r) => {
                        let _ = evt_tx.send(WorkerEvent::VisualDiffReady(r));
                    }
                    Err(e) => {
                        let _ = evt_tx.send(WorkerEvent::ToolError(e));
                    }
                }
                egui_ctx.request_repaint();
            }
            WorkerCmd::RunBatch {
                files,
                op,
                dest_dir,
            } => {
                let mut ok_count = 0usize;
                let mut fail_count = 0usize;

                for path in files {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("doc")
                        .to_string();

                    let loaded: Result<PdfDocument<'_>, String> =
                        if documents::is_document_file(&path) {
                            documents::load_document_as_pdf(pdfium, &path)
                        } else if presentation::is_presentation_file(&path) {
                            presentation::load_presentation_as_pdf(pdfium, &path).map(|(d, _)| d)
                        } else {
                            pdfium
                                .load_pdf_from_file(&path, None)
                                .map_err(|e| format!("{e}"))
                        };

                    let Ok(mut doc) = loaded else {
                        fail_count += 1;
                        continue;
                    };

                    let step_ok = match &op {
                        BatchOp::ConvertToPdf => {
                            let out_p = dest_dir.join(format!("{stem}.pdf"));
                            doc.save_to_file(&out_p).is_ok()
                        }
                        BatchOp::Watermark(spec) => {
                            let font = doc.fonts_mut().helvetica_bold();
                            let color = PdfColor::new(
                                spec.color[0],
                                spec.color[1],
                                spec.color[2],
                                spec.alpha,
                            );
                            let n = doc.pages().len();
                            for i in 0..n {
                                if let Ok(mut page) = doc.pages().get(i) {
                                    let pw = page.width().value;
                                    let ph = page.height().value;
                                    if let Ok(mut tobj) = PdfPageTextObject::new(
                                        &doc,
                                        &spec.text,
                                        font,
                                        PdfPoints::new(spec.font_size),
                                    ) {
                                        let _ = tobj.set_fill_color(color);
                                        let aw = spec.text.len() as f32 * spec.font_size * 0.55;
                                        let _ = tobj.translate(
                                            PdfPoints::new(((pw - aw) * 0.5).max(36.0)),
                                            PdfPoints::new(ph * 0.5),
                                        );
                                        let _ = page.objects_mut().add_text_object(tobj);
                                        let _ = page.regenerate_content();
                                    }
                                }
                            }
                            let out_p = dest_dir.join(format!("{stem}_watermarked.pdf"));
                            doc.save_to_file(&out_p).is_ok()
                        }
                        BatchOp::Compress { dpi, jpeg_quality } => {
                            if let Ok(mut out_doc) = pdfium.create_new_pdf() {
                                let n = doc.pages().len();
                                for i in 0..n {
                                    if let Ok(page) = doc.pages().get(i) {
                                        let pw = page.width().value.max(1.0);
                                        let ph = page.height().value.max(1.0);
                                        let px_w =
                                            ((pw / 72.0) * *dpi as f32).clamp(300.0, 2400.0) as i32;
                                        let cfg = PdfRenderConfig::new().set_target_width(px_w);
                                        if let Ok(bmp) = page.render_with_config(&cfg) {
                                            if let Ok(img) = bmp.as_image() {
                                                let rgb = img.to_rgb8();
                                                let mut jbuf = std::io::Cursor::new(Vec::new());
                                                let mut enc =
                                                    image::codecs::jpeg::JpegEncoder::new_with_quality(
                                                        &mut jbuf,
                                                        *jpeg_quality,
                                                    );
                                                if enc
                                                    .encode(
                                                        rgb.as_raw(),
                                                        rgb.width(),
                                                        rgb.height(),
                                                        image::ExtendedColorType::Rgb8,
                                                    )
                                                    .is_ok()
                                                {
                                                    jbuf.set_position(0);
                                                    if let Ok(mut np) = out_doc
                                                        .pages_mut()
                                                        .create_page_at_end(
                                                            PdfPagePaperSize::Custom(
                                                                PdfPoints::new(pw),
                                                                PdfPoints::new(ph),
                                                            ),
                                                        )
                                                    {
                                                        if let Ok(mut io) =
                                                            PdfPageImageObject::new_from_jpeg_reader(
                                                                &out_doc, jbuf,
                                                            )
                                                        {
                                                            let _ = io.scale(pw, ph);
                                                            let _ =
                                                                np.objects_mut().add_image_object(io);
                                                            let _ = np.regenerate_content();
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                let out_p = dest_dir.join(format!("{stem}_compressed.pdf"));
                                out_doc.save_to_file(&out_p).is_ok()
                            } else {
                                false
                            }
                        }
                        BatchOp::ExportPng { dpi } => {
                            let mut any_ok = false;
                            for (pi, page) in doc.pages().iter().enumerate() {
                                let px_w = ((page.width().value / 72.0) * *dpi as f32)
                                    .clamp(300.0, 3200.0)
                                    as i32;
                                let cfg = PdfRenderConfig::new().set_target_width(px_w);
                                if let Ok(bmp) = page.render_with_config(&cfg) {
                                    if let Ok(img) = bmp.as_image() {
                                        let out_p = dest_dir
                                            .join(format!("{stem}_p{:03}.png", pi + 1));
                                        if img
                                            .to_rgba8()
                                            .save_with_format(&out_p, image::ImageFormat::Png)
                                            .is_ok()
                                        {
                                            any_ok = true;
                                        }
                                    }
                                }
                            }
                            any_ok
                        }
                    };

                    if step_ok {
                        ok_count += 1;
                    } else {
                        fail_count += 1;
                    }
                }

                let _ = evt_tx.send(WorkerEvent::ToolMessage {
                    text: format!(
                        "Batch complete: {ok_count} succeeded, {fail_count} failed → {}",
                        dest_dir.display()
                    ),
                    open_pdf: None,
                });
                egui_ctx.request_repaint();
            }
            WorkerCmd::ExtractReflowText { doc_id, page_index } => {
                if let Some(doc) = docs.get(&doc_id) {
                    if let Ok(page) = doc.pages().get(page_index as i32) {
                        let text = page.text().map(|t| t.all()).unwrap_or_default();
                        let _ = evt_tx.send(WorkerEvent::ReflowTextReady {
                            doc_id,
                            page_index,
                            text,
                        });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::TranslatePageExtract { doc_id, page_index } => {
                if let Some(doc) = docs.get(&doc_id) {
                    if let Ok(page) = doc.pages().get(page_index as i32) {
                        let text = page.text().map(|t| t.all()).unwrap_or_default();
                        let _ = evt_tx.send(WorkerEvent::TranslatePageText { page_index, text });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::ReloadDocument { doc_id, path } => {
                // Safe non-locking disk reload (reads into memory buffer first so LaTeX/Typst isn't blocked!)
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(doc) = pdfium.load_pdf_from_byte_vec(bytes, None) {
                        let pages = collect_page_sizes(&doc);
                        let form_fields = collect_form_fields(&doc);
                        docs.insert(doc_id, doc);
                        let _ = evt_tx.send(WorkerEvent::PagesMutated {
                            doc_id,
                            pages,
                            form_fields,
                            message: "Auto-reloaded updated PDF from disk".to_string(),
                        });
                        egui_ctx.request_repaint();
                    }
                }
            }
            WorkerCmd::ExtractReferences { doc_id } => {
                if let Some(doc) = docs.get(&doc_id) {
                    let total = doc.pages().len() as usize;
                    let start_p = total.saturating_sub(10);
                    let mut combined = String::new();
                    for p in start_p..total {
                        if let Ok(page) = doc.pages().get(p as i32) {
                            if let Ok(t) = page.text() {
                                combined.push_str(&t.all());
                                combined.push('\n');
                            }
                        }
                    }
                    let refs = student::parse_references_map(&combined);
                    let _ = evt_tx.send(WorkerEvent::ReferencesReady { doc_id, refs });
                    egui_ctx.request_repaint();
                }
            }
            WorkerCmd::SearchFolder {
                folder,
                query,
                search_id,
            } => {
                let q_lower = query.trim().to_lowercase();
                let mut scanned = 0usize;
                let mut total_hits = 0usize;
                if !q_lower.is_empty() {
                    let mut pdf_files = Vec::new();
                    collect_pdfs_recursive(&folder, &mut pdf_files, 0);
                    for file in pdf_files.into_iter().take(200) {
                        scanned += 1;
                        let Ok(bytes) = std::fs::read(&file) else {
                            continue;
                        };
                        let Ok(doc) = pdfium.load_pdf_from_byte_vec(bytes, None) else {
                            continue;
                        };
                        let pcount = doc.pages().len() as usize;
                        for pi in 0..pcount {
                            let Ok(page) = doc.pages().get(pi as i32) else {
                                continue;
                            };
                            let Ok(t) = page.text() else {
                                continue;
                            };
                            let full = t.all();
                            let lower = full.to_lowercase();
                            if let Some(pos) = lower.find(&q_lower) {
                                // Extract clean UTF-8 safe snippet around match
                                let chars: Vec<char> = full.chars().collect();
                                let approx_char = full[..pos].chars().count();
                                let s = approx_char.saturating_sub(36);
                                let e = (approx_char + q_lower.chars().count() + 64).min(chars.len());
                                let snippet: String = chars[s..e]
                                    .iter()
                                    .map(|&c| if c == '\n' || c == '\r' { ' ' } else { c })
                                    .collect();
                                total_hits += 1;
                                let _ = evt_tx.send(WorkerEvent::FolderSearchHit {
                                    search_id,
                                    file: file.clone(),
                                    page_index: pi,
                                    snippet: snippet.trim().to_string(),
                                });
                                egui_ctx.request_repaint();
                                if total_hits >= 150 {
                                    break;
                                }
                            }
                        }
                        if total_hits >= 150 {
                            break;
                        }
                    }
                }
                let _ = evt_tx.send(WorkerEvent::FolderSearchDone {
                    search_id,
                    scanned_files: scanned,
                    total_hits,
                });
                egui_ctx.request_repaint();
            }
        }
    }
}

fn commit_annotations_to_doc(
    doc: &mut PdfDocument<'_>,
    annotations: &[AnnotationItem],
) -> Result<(), String> {
    if annotations.is_empty() {
        return Ok(());
    }
    let font_reg = doc.fonts_mut().helvetica();
    let font_bold = doc.fonts_mut().helvetica_bold();
    let font_italic = doc.fonts_mut().times_italic();

    let mut touched_pages: Vec<usize> = Vec::new();

    for ann in annotations {
        let p_idx = ann.page_index();
        let Ok(mut page) = doc.pages().get(p_idx as i32) else {
            continue;
        };
        let pw = page.width().value.max(1.0);
        let ph = page.height().value.max(1.0);
        let to_pdf_xy = |nx: f32, ny: f32| -> (PdfPoints, PdfPoints) {
            (PdfPoints::new(nx * pw), PdfPoints::new((1.0 - ny) * ph))
        };

        match ann {
            AnnotationItem::Highlight { rects, color, .. } => {
                let fill = PdfColor::new(color[0], color[1], color[2], color[3].min(110));
                for r in rects {
                    let (x0, y_top) = to_pdf_xy(r[0], r[1]);
                    let (x1, y_bot) = to_pdf_xy(r[2], r[3]);
                    let pdf_rect = PdfRect::new(y_bot, x0, y_top, x1);
                    if let Ok(path) =
                        PdfPagePathObject::new_rect(doc, pdf_rect, None, None, Some(fill))
                    {
                        let _ = page.objects_mut().add_path_object(path);
                    }
                }
            }
            AnnotationItem::Underline { rects, color, .. } => {
                let stroke = PdfColor::new(color[0], color[1], color[2], 235);
                for r in rects {
                    let (x0, y_bot) = to_pdf_xy(r[0], r[3]);
                    let (x1, _) = to_pdf_xy(r[2], r[3]);
                    if let Ok(line) = PdfPagePathObject::new_line(
                        doc,
                        x0,
                        y_bot,
                        x1,
                        y_bot,
                        stroke,
                        PdfPoints::new(1.5),
                    ) {
                        let _ = page.objects_mut().add_path_object(line);
                    }
                }
            }
            AnnotationItem::Strikeout { rects, color, .. } => {
                let stroke = PdfColor::new(color[0], color[1], color[2], 235);
                for r in rects {
                    let mid_y = (r[1] + r[3]) * 0.5;
                    let (x0, y_mid) = to_pdf_xy(r[0], mid_y);
                    let (x1, _) = to_pdf_xy(r[2], mid_y);
                    if let Ok(line) = PdfPagePathObject::new_line(
                        doc,
                        x0,
                        y_mid,
                        x1,
                        y_mid,
                        stroke,
                        PdfPoints::new(1.5),
                    ) {
                        let _ = page.objects_mut().add_path_object(line);
                    }
                }
            }
            AnnotationItem::Ink {
                strokes,
                color,
                width_pt,
                pen_kind,
                ..
            } => {
                let (eff_w, eff_alpha) = match pen_kind {
                    PenKind::Ballpoint => (*width_pt, color[3]),
                    PenKind::Fountain => ((*width_pt * 1.15).max(1.2), color[3]),
                    PenKind::Marker => (*width_pt * 1.65, color[3].min(220)),
                    PenKind::Highlighter => (*width_pt * 2.2, color[3].min(110)),
                    PenKind::Pencil => ((*width_pt * 0.85).max(0.8), color[3].min(200)),
                };
                let stroke_col = PdfColor::new(color[0], color[1], color[2], eff_alpha);
                for stroke in strokes {
                    if stroke.len() < 2 {
                        continue;
                    }
                    let (sx, sy) = to_pdf_xy(stroke[0][0], stroke[0][1]);
                    if let Ok(mut path) = PdfPagePathObject::new(
                        doc,
                        sx,
                        sy,
                        Some(stroke_col),
                        Some(PdfPoints::new(eff_w)),
                        None,
                    ) {
                        for pt in &stroke[1..] {
                            let (px, py) = to_pdf_xy(pt[0], pt[1]);
                            let _ = path.line_to(px, py);
                        }
                        let _ = page.objects_mut().add_path_object(path);
                    }
                }
            }
            AnnotationItem::FreeText {
                pos,
                text,
                color,
                font_size,
                ..
            } => {
                let (x, y) = to_pdf_xy(pos[0], pos[1]);
                let col = PdfColor::new(color[0], color[1], color[2], 255);
                for (line_idx, line) in text.lines().enumerate() {
                    if let Ok(mut tobj) = PdfPageTextObject::new(
                        doc,
                        line,
                        font_reg,
                        PdfPoints::new(*font_size),
                    ) {
                        let _ = tobj.set_fill_color(col);
                        let ly = PdfPoints::new(y.value - (line_idx as f32 + 1.0) * (*font_size * 1.2));
                        let _ = tobj.translate(x, ly);
                        let _ = page.objects_mut().add_text_object(tobj);
                    }
                }
            }
            AnnotationItem::StickyNote {
                pos, text, color, ..
            } => {
                let (x, y) = to_pdf_xy(pos[0], pos[1]);
                let rect = PdfRect::new(
                    PdfPoints::new((y.value - 20.0).max(0.0)),
                    x,
                    y,
                    PdfPoints::new((x.value + 20.0).min(pw)),
                );
                if let Ok(mut note) = page.annotations_mut().create_text_annotation(text) {
                    let _ = note.set_bounds(rect);
                    let _ = note.set_fill_color(PdfColor::new(color[0], color[1], color[2], 255));
                }
            }
            AnnotationItem::Shape {
                kind,
                start,
                end,
                color,
                width_pt,
                ..
            } => {
                let stroke = PdfColor::new(color[0], color[1], color[2], 255);
                let (x0, y0) = to_pdf_xy(start[0], start[1]);
                let (x1, y1) = to_pdf_xy(end[0], end[1]);
                match kind {
                    ShapeKind::Rectangle => {
                        let pdf_rect = PdfRect::new(
                            PdfPoints::new(y0.value.min(y1.value)),
                            PdfPoints::new(x0.value.min(x1.value)),
                            PdfPoints::new(y0.value.max(y1.value)),
                            PdfPoints::new(x0.value.max(x1.value)),
                        );
                        if let Ok(rect_obj) = PdfPagePathObject::new_rect(
                            doc,
                            pdf_rect,
                            Some(stroke),
                            Some(PdfPoints::new(*width_pt)),
                            None,
                        ) {
                            let _ = page.objects_mut().add_path_object(rect_obj);
                        }
                    }
                    ShapeKind::Line => {
                        if let Ok(line) = PdfPagePathObject::new_line(
                            doc,
                            x0,
                            y0,
                            x1,
                            y1,
                            stroke,
                            PdfPoints::new(*width_pt),
                        ) {
                            let _ = page.objects_mut().add_path_object(line);
                        }
                    }
                    ShapeKind::Arrow => {
                        if let Ok(line) = PdfPagePathObject::new_line(
                            doc,
                            x0,
                            y0,
                            x1,
                            y1,
                            stroke,
                            PdfPoints::new(*width_pt),
                        ) {
                            let _ = page.objects_mut().add_path_object(line);
                        }
                        let dx = x1.value - x0.value;
                        let dy = y1.value - y0.value;
                        let len = dx.hypot(dy).max(1.0);
                        let ux = dx / len;
                        let uy = dy / len;
                        let head = (12.0f32).min(len * 0.4);
                        let angle = 0.5f32;
                        for sign in [-1.0f32, 1.0f32] {
                            let ca = (sign * angle).cos();
                            let sa = (sign * angle).sin();
                            let wx = x1.value - head * (ux * ca - uy * sa);
                            let wy = y1.value - head * (ux * sa + uy * ca);
                            if let Ok(wing) = PdfPagePathObject::new_line(
                                doc,
                                x1,
                                y1,
                                PdfPoints::new(wx),
                                PdfPoints::new(wy),
                                stroke,
                                PdfPoints::new(*width_pt),
                            ) {
                                let _ = page.objects_mut().add_path_object(wing);
                            }
                        }
                    }
                }
            }
            AnnotationItem::Stamp { rect, kind, .. } => {
                let (x0, y_top) = to_pdf_xy(rect[0], rect[1]);
                let (x1, y_bot) = to_pdf_xy(rect[2], rect[3]);
                let bw = (x1.value - x0.value).abs().max(10.0);
                let bh = (y_top.value - y_bot.value).abs().max(10.0);
                match kind {
                    StampKind::TextBadge { text, color } => {
                        let col = PdfColor::new(color[0], color[1], color[2], 235);
                        let pdf_rect = PdfRect::new(y_bot, x0, y_top, x1);
                        if let Ok(border) = PdfPagePathObject::new_rect(
                            doc,
                            pdf_rect,
                            Some(col),
                            Some(PdfPoints::new(2.0)),
                            Some(PdfColor::new(color[0], color[1], color[2], 24)),
                        ) {
                            let _ = page.objects_mut().add_path_object(border);
                        }
                        let fsize = (bh * 0.48).clamp(9.0, 26.0);
                        if let Ok(mut tobj) =
                            PdfPageTextObject::new(doc, text, font_bold, PdfPoints::new(fsize))
                        {
                            let _ = tobj.set_fill_color(col);
                            let _ = tobj.translate(
                                PdfPoints::new(x0.value + 8.0),
                                PdfPoints::new(y_bot.value + (bh - fsize) * 0.5 + 2.0),
                            );
                            let _ = page.objects_mut().add_text_object(tobj);
                        }
                    }
                    StampKind::SignatureDrawn { strokes, color } => {
                        let col = PdfColor::new(color[0], color[1], color[2], 255);
                        for stroke in strokes {
                            if stroke.len() < 2 {
                                continue;
                            }
                            let sx = PdfPoints::new(x0.value + stroke[0][0] * bw);
                            let sy = PdfPoints::new(y_top.value - stroke[0][1] * bh);
                            if let Ok(mut path) = PdfPagePathObject::new(
                                doc,
                                sx,
                                sy,
                                Some(col),
                                Some(PdfPoints::new(1.8)),
                                None,
                            ) {
                                for pt in &stroke[1..] {
                                    let px = PdfPoints::new(x0.value + pt[0] * bw);
                                    let py = PdfPoints::new(y_top.value - pt[1] * bh);
                                    let _ = path.line_to(px, py);
                                }
                                let _ = page.objects_mut().add_path_object(path);
                            }
                        }
                    }
                    StampKind::SignatureTyped { text, color } => {
                        let col = PdfColor::new(color[0], color[1], color[2], 255);
                        let fsize = (bh * 0.62).clamp(12.0, 36.0);
                        if let Ok(mut tobj) =
                            PdfPageTextObject::new(doc, text, font_italic, PdfPoints::new(fsize))
                        {
                            let _ = tobj.set_fill_color(col);
                            let _ = tobj.translate(
                                PdfPoints::new(x0.value + 6.0),
                                PdfPoints::new(y_bot.value + (bh - fsize) * 0.45 + 3.0),
                            );
                            let _ = page.objects_mut().add_text_object(tobj);
                        }
                    }
                    StampKind::Checkmark { color } => {
                        let col = PdfColor::new(color[0], color[1], color[2], 255);
                        let sx = PdfPoints::new(x0.value + bw * 0.15);
                        let sy = PdfPoints::new(y_bot.value + bh * 0.48);
                        if let Ok(mut path) = PdfPagePathObject::new(
                            doc,
                            sx,
                            sy,
                            Some(col),
                            Some(PdfPoints::new(2.2)),
                            None,
                        ) {
                            let _ = path.line_to(
                                PdfPoints::new(x0.value + bw * 0.42),
                                PdfPoints::new(y_bot.value + bh * 0.2),
                            );
                            let _ = path.line_to(
                                PdfPoints::new(x0.value + bw * 0.85),
                                PdfPoints::new(y_bot.value + bh * 0.82),
                            );
                            let _ = page.objects_mut().add_path_object(path);
                        }
                    }
                    StampKind::Cross { color } => {
                        let col = PdfColor::new(color[0], color[1], color[2], 255);
                        if let Ok(l1) = PdfPagePathObject::new_line(
                            doc,
                            PdfPoints::new(x0.value + bw * 0.18),
                            PdfPoints::new(y_bot.value + bh * 0.18),
                            PdfPoints::new(x0.value + bw * 0.82),
                            PdfPoints::new(y_bot.value + bh * 0.82),
                            col,
                            PdfPoints::new(2.2),
                        ) {
                            let _ = page.objects_mut().add_path_object(l1);
                        }
                        if let Ok(l2) = PdfPagePathObject::new_line(
                            doc,
                            PdfPoints::new(x0.value + bw * 0.82),
                            PdfPoints::new(y_bot.value + bh * 0.18),
                            PdfPoints::new(x0.value + bw * 0.18),
                            PdfPoints::new(y_bot.value + bh * 0.82),
                            col,
                            PdfPoints::new(2.2),
                        ) {
                            let _ = page.objects_mut().add_path_object(l2);
                        }
                    }
                }
            }
            AnnotationItem::ImageStamp {
                rect, png_bytes, ..
            } => {
                let (x0, y_top) = to_pdf_xy(rect[0], rect[1]);
                let (x1, y_bot) = to_pdf_xy(rect[2], rect[3]);
                let bw = (x1.value - x0.value).abs().max(12.0);
                let bh = (y_top.value - y_bot.value).abs().max(12.0);
                if let Ok(dyn_img) = image::load_from_memory(png_bytes) {
                    if let Ok(mut img_obj) = PdfPageImageObject::new_with_size(
                        doc,
                        &dyn_img,
                        PdfPoints::new(bw),
                        PdfPoints::new(bh),
                    ) {
                        let _ = img_obj.translate(x0, y_bot);
                        let _ = page.objects_mut().add_image_object(img_obj);
                    }
                }
            }
            AnnotationItem::QrStamp {
                rect,
                side,
                modules,
                ..
            } => {
                let (x0, y_top) = to_pdf_xy(rect[0], rect[1]);
                let (x1, y_bot) = to_pdf_xy(rect[2], rect[3]);
                let bw = (x1.value - x0.value).abs().max(16.0);
                let bh = (y_top.value - y_bot.value).abs().max(16.0);
                let bg = PdfRect::new(y_bot, x0, y_top, x1);
                if let Ok(bg_obj) = PdfPagePathObject::new_rect(
                    doc,
                    bg,
                    None,
                    None,
                    Some(PdfColor::new(255, 255, 255, 255)),
                ) {
                    let _ = page.objects_mut().add_path_object(bg_obj);
                }
                let quiet = 1usize;
                let total_cells = (*side + quiet * 2) as f32;
                let cw = bw / total_cells;
                let ch = bh / total_cells;
                let black = PdfColor::new(0, 0, 0, 255);
                for r in 0..*side {
                    for c in 0..*side {
                        if modules.get(r * *side + c).copied().unwrap_or(false) {
                            let mx0 = x0.value + (c + quiet) as f32 * cw;
                            let my_top = y_top.value - (r + quiet) as f32 * ch;
                            let cell = PdfRect::new(
                                PdfPoints::new(my_top - ch),
                                PdfPoints::new(mx0),
                                PdfPoints::new(my_top),
                                PdfPoints::new(mx0 + cw),
                            );
                            if let Ok(ro) = PdfPagePathObject::new_rect(
                                doc,
                                cell,
                                None,
                                None,
                                Some(black),
                            ) {
                                let _ = page.objects_mut().add_path_object(ro);
                            }
                        }
                    }
                }
            }
            AnnotationItem::StudyTape { .. } | AnnotationItem::VoiceNote { .. } => {
                // Non-destructive study overlays stay saved in Rust PDF's autosave session!
            }
            AnnotationItem::Redaction { rect, .. } => {
                let (x0, y_top) = to_pdf_xy(rect[0], rect[1]);
                let (x1, y_bot) = to_pdf_xy(rect[2], rect[3]);
                let pdf_rect = PdfRect::new(y_bot, x0, y_top, x1);
                if let Ok(blk) = PdfPagePathObject::new_rect(
                    doc,
                    pdf_rect,
                    None,
                    None,
                    Some(PdfColor::new(0, 0, 0, 255)),
                ) {
                    let _ = page.objects_mut().add_path_object(blk);
                }
            }
        }

        if !touched_pages.contains(&p_idx) {
            touched_pages.push(p_idx);
        }
    }

    for p_idx in touched_pages {
        if let Ok(mut page) = doc.pages().get(p_idx as i32) {
            let _ = page.regenerate_content();
        }
    }

    Ok(())
}

fn steps_to_rotation(rotation_steps: u8) -> PdfPageRenderRotation {
    match rotation_steps % 4 {
        1 => PdfPageRenderRotation::Degrees90,
        2 => PdfPageRenderRotation::Degrees180,
        3 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}

fn apply_paper_theme(rgba: &mut [u8], theme: PaperTheme) {
    match theme {
        PaperTheme::Day => {}
        PaperTheme::Sepia => {
            for px in rgba.chunks_exact_mut(4) {
                px[0] = ((px[0] as u16 * 246) / 255) as u8;
                px[1] = ((px[1] as u16 * 234) / 255) as u8;
                px[2] = ((px[2] as u16 * 204) / 255) as u8;
            }
        }
        PaperTheme::EyeCare => {
            for px in rgba.chunks_exact_mut(4) {
                px[0] = ((px[0] as u16 * 214) / 255) as u8;
                px[1] = ((px[1] as u16 * 238) / 255) as u8;
                px[2] = ((px[2] as u16 * 216) / 255) as u8;
            }
        }
        PaperTheme::SmartNight => {
            v4_tools::apply_smart_night_filter(rgba);
        }
        PaperTheme::Night => {
            for px in rgba.chunks_exact_mut(4) {
                let ir = 255u16 - px[0] as u16;
                let ig = 255u16 - px[1] as u16;
                let ib = 255u16 - px[2] as u16;
                px[0] = (26 + (ir * 208) / 255) as u8;
                px[1] = (28 + (ig * 202) / 255) as u8;
                px[2] = (34 + (ib * 189) / 255) as u8;
            }
        }
        PaperTheme::Amoled => {
            for px in rgba.chunks_exact_mut(4) {
                let ir = 255u16 - px[0] as u16;
                let ig = 255u16 - px[1] as u16;
                let ib = 255u16 - px[2] as u16;
                // True OLED pitch-black (#08090C) with crisp silver-white text
                px[0] = (8 + (ir * 232) / 255) as u8;
                px[1] = (9 + (ig * 234) / 255) as u8;
                px[2] = (12 + (ib * 236) / 255) as u8;
            }
        }
        PaperTheme::AmberNight => {
            for px in rgba.chunks_exact_mut(4) {
                let ir = 255u16 - px[0] as u16;
                let ig = 255u16 - px[1] as u16;
                let ib = 255u16 - px[2] as u16;
                // Deep obsidian navy (#0D1117) with warm high-contrast amber-gold text
                px[0] = (13 + (ir * 234) / 255) as u8;
                px[1] = (17 + (ig * 186) / 255) as u8;
                px[2] = (23 + (ib * 94) / 255) as u8;
            }
        }
    }
}

fn collect_page_sizes(doc: &PdfDocument<'_>) -> Vec<PageSizePt> {
    let mut pages = Vec::with_capacity(doc.pages().len() as usize);
    for page in doc.pages().iter() {
        pages.push(PageSizePt {
            width: page.width().value.max(1.0),
            height: page.height().value.max(1.0),
        });
    }
    pages
}

fn collect_form_fields(doc: &PdfDocument<'_>) -> Vec<FormFieldInfo> {
    let mut fields = Vec::new();
    for (page_idx, page) in doc.pages().iter().enumerate() {
        let pw = page.width().value.max(1.0);
        let ph = page.height().value.max(1.0);
        for annot in page.annotations().iter() {
            if let Some(widget) = annot.as_widget_annotation() {
                let Ok(b) = widget.bounds() else {
                    continue;
                };
                let nx0 = (b.left().value / pw).clamp(0.0, 1.0);
                let nx1 = (b.right().value / pw).clamp(0.0, 1.0);
                let ny0 = (1.0 - b.top().value / ph).clamp(0.0, 1.0);
                let ny1 = (1.0 - b.bottom().value / ph).clamp(0.0, 1.0);
                let rect = [nx0.min(nx1), ny0.min(ny1), nx0.max(nx1), ny0.max(ny1)];

                if let Some(field) = widget.form_field() {
                    let name = field.name().unwrap_or_else(|| format!("Field_{}", fields.len() + 1));
                    let value = match field {
                        PdfFormField::Text(tf) => {
                            Some(FormFieldValue::Text(tf.value().unwrap_or_default()))
                        }
                        PdfFormField::Checkbox(cb) => {
                            Some(FormFieldValue::Checkbox(cb.is_checked().unwrap_or(false)))
                        }
                        _ => None,
                    };
                    if let Some(value) = value {
                        fields.push(FormFieldInfo {
                            name,
                            page_index: page_idx,
                            rect,
                            value,
                        });
                    }
                }
            }
        }
    }
    fields
}

fn extract_metadata(doc: &PdfDocument<'_>) -> DocMetadata {
    let md = doc.metadata();
    let get = |tag: PdfDocumentMetadataTagType| -> Option<String> {
        md.get(tag)
            .map(|t| t.value().trim().to_string())
            .filter(|s| !s.is_empty())
    };
    DocMetadata {
        title: get(PdfDocumentMetadataTagType::Title),
        author: get(PdfDocumentMetadataTagType::Author),
        subject: get(PdfDocumentMetadataTagType::Subject),
        creator: get(PdfDocumentMetadataTagType::Creator),
        producer: get(PdfDocumentMetadataTagType::Producer),
    }
}

fn extract_outline(doc: &PdfDocument<'_>) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    for bookmark in doc.bookmarks().iter() {
        let title = bookmark
            .title()
            .unwrap_or_else(|| "Untitled".to_string())
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let page_index = bookmark
            .destination()
            .and_then(|d| d.page_index().ok())
            .map(|idx| idx as usize);

        let mut depth = 0usize;
        let mut cur = bookmark.parent();
        while let Some(p) = cur {
            depth += 1;
            if depth > 8 {
                break;
            }
            cur = p.parent();
        }
        items.push(OutlineItem {
            title,
            page_index,
            depth,
        });
    }
    items
}

fn extract_context_snippet(
    full_text: &str,
    lower_full: &str,
    lower_q: &str,
    search_from: &mut usize,
    fallback: &str,
) -> String {
    if *search_from < lower_full.len() {
        if let Some(rel) = lower_full[*search_from..].find(lower_q) {
            let abs = *search_from + rel;
            *search_from = (abs + lower_q.len()).min(lower_full.len());
            // Clamp to char boundaries safely
            let mut start = abs.saturating_sub(28);
            while start > 0 && !full_text.is_char_boundary(start) {
                start -= 1;
            }
            let mut end = (abs + lower_q.len() + 36).min(full_text.len());
            while end < full_text.len() && !full_text.is_char_boundary(end) {
                end += 1;
            }
            let raw = full_text[start..end].replace(['\r', '\n'], " ");
            return raw.trim().to_string();
        }
    }
    fallback.replace(['\r', '\n'], " ").trim().to_string()
}

fn collect_pdfs_recursive(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 4 || out.len() >= 250 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_pdfs_recursive(&path, out, depth + 1);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false)
        {
            out.push(path);
            if out.len() >= 250 {
                break;
            }
        }
    }
}
