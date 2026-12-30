use crate::annotations::{
    BatchOp, CropMarginsPct, HeaderFooterSpec, NUpLayout, NotebookStyle, StampKind, WatermarkSpec,
};
use crate::audio;
use crate::icons::{self, Icon};
use crate::pdf_engine::{AuditReport, DocMetadata, DocStats, FormFieldInfo, FormFieldValue};
use crate::state::{
    NamedWorkspace, SavedSignature, SavedSignatureKind, TranslateProvider, TranslateStyle,
    TranslatorConfig,
};
use crate::student::{self, CitationStyle, ColorLegend, Flashcard, StudyScratchpad};
use crate::translator;
use crate::updater::{self, ReleaseInfo, UpdateStatus};
use crate::v4_tools;
use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Vec2};
use std::path::PathBuf;

#[inline]
fn theme_accent(ui: &egui::Ui) -> Color32 {
    ui.visuals().selection.bg_fill
}

#[derive(Default)]
pub struct SignatureStudioState {
    pub open: bool,
    pub tab_typed: bool,
    pub sig_name: String,
    pub typed_text: String,
    pub draw_strokes: Vec<Vec<[f32; 2]>>,
    pub active_stroke: Vec<[f32; 2]>,
    pub ink_color: [u8; 4],
}

impl SignatureStudioState {
    pub fn new() -> Self {
        Self {
            open: false,
            tab_typed: false,
            sig_name: "My Signature".to_string(),
            typed_text: String::new(),
            draw_strokes: Vec::new(),
            active_stroke: Vec::new(),
            ink_color: [20, 36, 95, 255],
        }
    }
}

#[derive(Default)]
pub struct MergeDialogState {
    pub open: bool,
    pub files: Vec<PathBuf>,
}

pub struct SplitExtractDialogState {
    pub open: bool,
    pub range_input: String,
    pub split_every: usize,
}

impl Default for SplitExtractDialogState {
    fn default() -> Self {
        Self {
            open: false,
            range_input: "1-2".to_string(),
            split_every: 1,
        }
    }
}

pub struct ExportDialogState {
    pub open: bool,
    pub dpi: u32,
    pub as_jpeg: bool,
    pub current_page_only: bool,
}

impl Default for ExportDialogState {
    fn default() -> Self {
        Self {
            open: false,
            dpi: 200,
            as_jpeg: false,
            current_page_only: false,
        }
    }
}

pub struct WatermarkDialogState {
    pub open: bool,
    pub text: String,
    pub font_size: f32,
    pub opacity_pct: u8,
    pub color: [u8; 3],
}

impl Default for WatermarkDialogState {
    fn default() -> Self {
        Self {
            open: false,
            text: "CONFIDENTIAL".to_string(),
            font_size: 48.0,
            opacity_pct: 22,
            color: [190, 30, 55],
        }
    }
}

#[derive(Default)]
pub struct OcrDialogState {
    pub open: bool,
    pub loading: bool,
    pub page_index: usize,
    pub text: String,
}

pub struct CompressDialogState {
    pub open: bool,
    pub dpi: u32,
    pub jpeg_quality: u8,
}

impl Default for CompressDialogState {
    fn default() -> Self {
        Self {
            open: false,
            dpi: 150,
            jpeg_quality: 78,
        }
    }
}

pub struct CropDialogState {
    pub open: bool,
    pub top_pct: f32,
    pub bottom_pct: f32,
    pub left_pct: f32,
    pub right_pct: f32,
    pub all_pages: bool,
}

impl Default for CropDialogState {
    fn default() -> Self {
        Self {
            open: false,
            top_pct: 6.0,
            bottom_pct: 6.0,
            left_pct: 6.0,
            right_pct: 6.0,
            all_pages: true,
        }
    }
}

pub struct HeaderFooterDialogState {
    pub open: bool,
    pub header_text: String,
    pub footer_text: String,
    pub include_page_numbers: bool,
    pub page_num_at_top: bool,
    pub font_size: f32,
}

impl Default for HeaderFooterDialogState {
    fn default() -> Self {
        Self {
            open: false,
            header_text: String::new(),
            footer_text: String::new(),
            include_page_numbers: true,
            page_num_at_top: false,
            font_size: 10.0,
        }
    }
}

#[derive(Default)]
pub struct SecurityDialogState {
    pub open: bool,
    pub user_password: String,
    pub owner_password: String,
}

// --- v4.0 Dialog States ---

#[derive(Default)]
pub struct TranslatorPanelState {
    pub open: bool,
    pub loading: bool,
    pub req_id: u64,
    pub source_text: String,
    pub translated_text: String,
    pub detected_lang: Option<String>,
    pub error: Option<String>,
    pub show_settings: bool,
}

pub struct NotebookDialogState {
    pub open: bool,
    pub style: NotebookStyle,
    pub pages: usize,
}

impl Default for NotebookDialogState {
    fn default() -> Self {
        Self {
            open: false,
            style: NotebookStyle::Lined,
            pages: 5,
        }
    }
}

pub struct NUpDialogState {
    pub open: bool,
    pub layout: NUpLayout,
}

impl Default for NUpDialogState {
    fn default() -> Self {
        Self {
            open: false,
            layout: NUpLayout::TwoUp,
        }
    }
}

#[derive(Default)]
pub struct QrDialogState {
    pub open: bool,
    pub input: String,
}

#[derive(Default)]
pub struct VisualDiffState {
    pub open: bool,
    pub other_path: Option<PathBuf>,
    pub page_index: usize,
    pub total_other_pages: usize,
    pub changed_pct: f32,
    pub loading: bool,
    pub diff_tex: Option<TextureHandle>,
}

pub struct BatchDialogState {
    pub open: bool,
    pub files: Vec<PathBuf>,
    pub op_kind: usize, // 0=ConvertToPdf, 1=Compress, 2=Watermark, 3=ExportPng
    pub watermark_text: String,
}

impl Default for BatchDialogState {
    fn default() -> Self {
        Self {
            open: false,
            files: Vec::new(),
            op_kind: 0,
            watermark_text: "CONFIDENTIAL".to_string(),
        }
    }
}

#[derive(Default)]
pub struct AuditDialogState {
    pub open: bool,
    pub loading: bool,
    pub report: Option<AuditReport>,
}

#[derive(Default)]
pub struct WorkspaceDialogState {
    pub open: bool,
    pub new_name: String,
}

pub enum DialogAction {
    SaveAndUseSignature(SavedSignature),
    UseExistingSignature(StampKind),
    DeleteSignature(usize),
    RunMerge {
        files: Vec<PathBuf>,
        dest: PathBuf,
    },
    RunExtract {
        pages: Vec<usize>,
        dest: PathBuf,
    },
    RunSplit {
        split_every: usize,
        dest_dir: PathBuf,
    },
    RunExportImages {
        current_only: bool,
        dpi: u32,
        jpeg: bool,
        dest_dir: PathBuf,
    },
    RunExportText {
        dest: PathBuf,
    },
    RunWatermark(WatermarkSpec),
    UpdateFormField {
        page_index: usize,
        field_name: String,
        value: FormFieldValue,
    },
    RunCompress {
        dpi: u32,
        jpeg_quality: u8,
        dest: PathBuf,
    },
    RunCrop {
        all_pages: bool,
        margins: CropMarginsPct,
    },
    RunHeadersFooters(HeaderFooterSpec),
    RunFlatten,
    RunStripMetadata,
    RunEncryptSave {
        user_password: String,
        owner_password: String,
        dest: PathBuf,
    },
    SpeakText(String),
    TranslateText(String),
    TranslateCurrentPage,
    PinTranslationAsNote(String),
    SaveTranslatorConfig,
    RunCreateNotebook {
        style: NotebookStyle,
        pages: usize,
        dest: PathBuf,
    },
    RunNUp {
        layout: NUpLayout,
        dest: PathBuf,
    },
    PlaceQrCode {
        data: String,
        side: usize,
        modules: Vec<bool>,
    },
    RunComparePage {
        other_path: PathBuf,
        page_index: usize,
    },
    RunBatch {
        files: Vec<PathBuf>,
        op: BatchOp,
        dest_dir: PathBuf,
    },
    RunUnblockCurrent,
    RunSmartRename(String),
    SaveWorkspace(String),
    OpenWorkspace(usize),
    DeleteWorkspace(usize),
    // v5.0 Student & Study Dock Actions
    DefineTerm(String),
    AddFlashcard {
        front: String,
        back: String,
        page_index: usize,
    },
    RateFlashcard {
        id: u64,
        box_level: u8,
    },
    DeleteFlashcard(u64),
    JumpToPage(usize),
    ScratchpadChanged,
    SaveColorLegend,
    RunFolderSearch {
        folder: PathBuf,
        query: String,
    },
    OpenFileAtPage {
        path: PathBuf,
        page_index: usize,
    },
    // v6.0 Multi-Accent Voice Actions
    SpeakWithVoice {
        text: String,
        voice_id: String,
    },
    StopSpeaking,
    SetDefaultVoice(String),
    SaveVoiceConfig,
    // v6.2 GitHub Direct Auto-Updater Actions
    CheckForUpdates,
    DownloadUpdate(ReleaseInfo),
    CancelUpdateDownload,
    InstallUpdateAndRestart(PathBuf),
    BrowseLocalUpdateInstaller,
    SaveUpdateConfig,
    OpenExternalUrl(String),
}

pub fn show_translator_panel(
    ui: &mut egui::Ui,
    st: &mut TranslatorPanelState,
    cfg: &mut TranslatorConfig,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    egui::Panel::right("translator_panel")
        .default_size(340.0)
        .size_range(260.0..=540.0)
        .frame(
            Frame::new()
                .fill(ui.visuals().window_fill)
                .inner_margin(Margin::same(10)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Translator").size(15.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        st.open = false;
                    }
                    if ui.small_button("Engine").clicked() {
                        st.show_settings = !st.show_settings;
                    }
                });
            });
            ui.separator();

            // Language picker + Translate Page button
            ui.horizontal(|ui| {
                ui.label("To:");
                let cur_name = translator::language_name(&cfg.target_lang);
                egui::ComboBox::from_id_salt("translate_target_lang")
                    .width(155.0)
                    .selected_text(cur_name)
                    .show_ui(ui, |ui| {
                        for &(code, name) in translator::LANGUAGES {
                            if ui
                                .selectable_label(cfg.target_lang == code, name)
                                .clicked()
                            {
                                cfg.target_lang = code.to_string();
                                actions.push(DialogAction::SaveTranslatorConfig);
                                if !st.source_text.trim().is_empty() {
                                    actions.push(DialogAction::TranslateText(
                                        st.source_text.clone(),
                                    ));
                                }
                            }
                        }
                    });
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Page").size(12.0).strong().color(Color32::WHITE),
                        )
                        .fill(ui.visuals().selection.bg_fill),
                    )
                    .on_hover_text("Translate the entire current PDF page")
                    .clicked()
                {
                    actions.push(DialogAction::TranslateCurrentPage);
                }
            });

            if st.show_settings {
                ui.add_space(4.0);
                Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        if ui
                            .checkbox(&mut cfg.use_ollama, "Use Local Ollama AI (Offline)")
                            .changed()
                        {
                            actions.push(DialogAction::SaveTranslatorConfig);
                        }
                        if cfg.use_ollama {
                            ui.horizontal(|ui| {
                                ui.label("Host:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut cfg.ollama_host)
                                        .desired_width(110.0),
                                );
                                ui.label("Port:");
                                ui.add(egui::DragValue::new(&mut cfg.ollama_port));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Model:");
                                if ui.text_edit_singleline(&mut cfg.ollama_model).changed() {
                                    actions.push(DialogAction::SaveTranslatorConfig);
                                }
                            });
                        } else {
                            ui.label(
                                RichText::new("Using built-in instant free translator (100+ languages)")
                                    .size(11.2)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                    });
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(if let Some(det) = &st.detected_lang {
                    format!("Source Text (detected: {det})")
                } else {
                    "Source Text (select text on PDF or type here)".to_string()
                })
                .size(11.5)
                .color(ui.visuals().weak_text_color()),
            );
            egui::ScrollArea::vertical()
                .id_salt("tr_src_scroll")
                .max_height(130.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut st.source_text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .hint_text("Select text on PDF or paste text here..."),
                    );
                });
            ui.horizontal(|ui| {
                if ui.button("Translate Box").clicked() && !st.source_text.trim().is_empty() {
                    actions.push(DialogAction::TranslateText(st.source_text.clone()));
                }
                if ui.small_button("Clear").clicked() {
                    st.source_text.clear();
                    st.translated_text.clear();
                    st.error = None;
                }
            });

            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Translation → {}",
                        translator::language_name(&cfg.target_lang)
                    ))
                    .size(12.2)
                    .strong(),
                );
                if st.loading {
                    ui.spinner();
                }
            });

            if let Some(err) = &st.error {
                ui.label(RichText::new(err).color(Color32::from_rgb(248, 113, 113)).size(12.0));
            }

            let out_h = (ui.available_height() - 42.0).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt("tr_out_scroll")
                .max_height(out_h)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut st.translated_text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(12),
                    );
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let has_out = !st.translated_text.trim().is_empty();
                if ui.add_enabled(has_out, egui::Button::new("Copy")).clicked() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(st.translated_text.clone());
                    }
                }
                if ui
                    .add_enabled(has_out, egui::Button::new("Pin as Sticky Note"))
                    .on_hover_text("Adds this translation as a sticky note on the current page")
                    .clicked()
                {
                    actions.push(DialogAction::PinTranslationAsNote(
                        st.translated_text.clone(),
                    ));
                }
                if ui.add_enabled(has_out, egui::Button::new("Read")).clicked() {
                    actions.push(DialogAction::SpeakText(st.translated_text.clone()));
                }
            });
        });
}

pub fn show_notebook_dialog(
    ctx: &egui::Context,
    st: &mut NotebookDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Create New Notebook PDF (Ctrl+N)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label("Paper Style:");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.style, NotebookStyle::Blank, "Blank");
                ui.selectable_value(&mut st.style, NotebookStyle::Lined, "Lined");
                ui.selectable_value(&mut st.style, NotebookStyle::Dotted, "Dotted");
                ui.selectable_value(&mut st.style, NotebookStyle::Grid, "Grid");
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.add(egui::DragValue::new(&mut st.pages).range(1..=50));
            });
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Create & Open Notebook...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save New Notebook PDF")
                    .set_file_name("notebook.pdf")
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                {
                    actions.push(DialogAction::RunCreateNotebook {
                        style: st.style,
                        pages: st.pages,
                        dest,
                    });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_nup_dialog(
    ctx: &egui::Context,
    st: &mut NUpDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("N-Up Handout & Booklet Maker")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.radio_value(
                &mut st.layout,
                NUpLayout::TwoUp,
                "2-Up Handout (2 pages side-by-side per landscape sheet)",
            );
            ui.radio_value(
                &mut st.layout,
                NUpLayout::FourUp,
                "4-Up Slides (2×2 grid per landscape sheet)",
            );
            ui.radio_value(
                &mut st.layout,
                NUpLayout::Booklet,
                "Saddle-Stitch Booklet (foldable print order: 8|1, 2|7...)",
            );
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Generate & Save PDF...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save N-Up / Booklet PDF")
                    .set_file_name("handout.pdf")
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                {
                    actions.push(DialogAction::RunNUp {
                        layout: st.layout,
                        dest,
                    });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_qr_dialog(
    ctx: &egui::Context,
    st: &mut QrDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("QR Code Generator & Stamp")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label("Enter URL or text to encode into a crisp vector QR code:");
            ui.add(
                egui::TextEdit::singleline(&mut st.input)
                    .hint_text("https://example.com")
                    .desired_width(320.0),
            );
            ui.add_space(8.0);
            if !st.input.trim().is_empty() {
                if let Ok((side, modules)) = v4_tools::generate_qr_matrix(st.input.trim()) {
                    ui.vertical_centered(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::new(140.0, 140.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, CornerRadius::same(4), Color32::WHITE);
                        let cell = (r.width() - 12.0) / side as f32;
                        for row in 0..side {
                            for col in 0..side {
                                if modules[row * side + col] {
                                    let mr = Rect::from_min_size(
                                        Pos2::new(
                                            r.min.x + 6.0 + col as f32 * cell,
                                            r.min.y + 6.0 + row as f32 * cell,
                                        ),
                                        Vec2::splat(cell + 0.3),
                                    );
                                    p.rect_filled(mr, CornerRadius::ZERO, Color32::BLACK);
                                }
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Place QR Stamp on PDF")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(theme_accent(ui)),
                        )
                        .clicked()
                    {
                        actions.push(DialogAction::PlaceQrCode {
                            data: st.input.trim().to_string(),
                            side,
                            modules,
                        });
                        st.open = false;
                    }
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_visual_diff_dialog(
    ctx: &egui::Context,
    st: &mut VisualDiffState,
    current_doc_pages: usize,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Visual PDF Diff (Compare Two Revisions)")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([760.0, 620.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose 2nd PDF to Compare...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Select Second PDF Revision")
                        .add_filter("PDF Documents", &["pdf", "PDF"])
                        .pick_file()
                    {
                        st.other_path = Some(p.clone());
                        st.page_index = 0;
                        st.loading = true;
                        actions.push(DialogAction::RunComparePage {
                            other_path: p,
                            page_index: 0,
                        });
                    }
                }
                if let Some(p) = &st.other_path {
                    let max_p = current_doc_pages.min(st.total_other_pages.max(1));
                    if ui
                        .add_enabled(st.page_index > 0, egui::Button::new("< Prev"))
                        .clicked()
                    {
                        st.page_index -= 1;
                        st.loading = true;
                        actions.push(DialogAction::RunComparePage {
                            other_path: p.clone(),
                            page_index: st.page_index,
                        });
                    }
                    ui.label(format!("Page {} / {}", st.page_index + 1, max_p));
                    if ui
                        .add_enabled(st.page_index + 1 < max_p, egui::Button::new("Next >"))
                        .clicked()
                    {
                        st.page_index += 1;
                        st.loading = true;
                        actions.push(DialogAction::RunComparePage {
                            other_path: p.clone(),
                            page_index: st.page_index,
                        });
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Changed: {:.2}%", st.changed_pct)).strong(),
                    );
                    ui.label(
                        RichText::new("Green = Added  |  Red = Removed")
                            .size(11.5)
                            .color(ui.visuals().weak_text_color()),
                    );
                }
            });
            ui.separator();
            if st.loading {
                ui.centered_and_justified(|ui| ui.spinner());
            } else if let Some(tex) = &st.diff_tex {
                let avail = ui.available_size();
                let tsz = tex.resolution_vec2();
                let scale = (avail.x / tsz.x.max(1.0)).min(avail.y / tsz.y.max(1.0));
                ui.centered_and_justified(|ui| {
                    ui.image((tex.id(), tsz * scale));
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Select a second PDF file above to visualize pixel-level additions & removals.");
                });
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_batch_dialog(
    ctx: &egui::Context,
    st: &mut BatchDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Batch Studio (Multi-File Queue)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(460.0);
            ui.horizontal(|ui| {
                if ui.button("+ Add Files (PDF, PPTX, DOCX, MD)...").clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .set_title("Add Files to Batch Queue")
                        .add_filter(
                            "Supported Files",
                            &["pdf", "pptx", "odp", "docx", "md", "txt"],
                        )
                        .pick_files()
                    {
                        st.files.extend(files);
                    }
                }
                if ui.button("Clear").clicked() {
                    st.files.clear();
                }
            });
            ui.add_space(6.0);
            ui.label(format!("Queued files: {}", st.files.len()));
            egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                for f in &st.files {
                    ui.label(
                        f.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file"),
                    );
                }
            });
            ui.separator();
            ui.label(RichText::new("Batch Action:").strong());
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.op_kind, 0, "Convert All → PDF");
                ui.selectable_value(&mut st.op_kind, 1, "Compress All");
                ui.selectable_value(&mut st.op_kind, 2, "Watermark All");
                ui.selectable_value(&mut st.op_kind, 3, "Export PNGs");
            });
            if st.op_kind == 2 {
                ui.horizontal(|ui| {
                    ui.label("Watermark:");
                    ui.text_edit_singleline(&mut st.watermark_text);
                });
            }
            ui.add_space(8.0);
            if ui
                .add_enabled(
                    !st.files.is_empty(),
                    egui::Button::new(
                        RichText::new("Choose Output Folder & Run Batch...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest_dir) = rfd::FileDialog::new()
                    .set_title("Choose Output Folder for Batch Studio")
                    .pick_folder()
                {
                    let op = match st.op_kind {
                        0 => BatchOp::ConvertToPdf,
                        1 => BatchOp::Compress {
                            dpi: 150,
                            jpeg_quality: 76,
                        },
                        2 => BatchOp::Watermark(WatermarkSpec {
                            text: st.watermark_text.clone(),
                            font_size: 46.0,
                            alpha: 58,
                            color: [190, 30, 55],
                        }),
                        _ => BatchOp::ExportPng { dpi: 180 },
                    };
                    actions.push(DialogAction::RunBatch {
                        files: st.files.clone(),
                        op,
                        dest_dir,
                    });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_audit_dialog(
    ctx: &egui::Context,
    st: &mut AuditDialogState,
    suggested_name: &str,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("PDF Inspector, Font/Link Audit & Utilities")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([460.0, 420.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if st.loading {
                ui.spinner();
                ui.label("Auditing fonts, images, and hyperlinks...");
                return;
            }
            if let Some(rep) = &st.report {
                ui.label(format!("Page Sizes: {}", rep.page_size_summary));
                ui.label(format!(
                    "Embedded Images: {}  |  Internal Links: {}  |  External URLs: {}",
                    rep.image_count,
                    rep.internal_link_count,
                    rep.external_links.len()
                ));
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Fonts ({}):", rep.fonts.len())).strong());
                egui::ScrollArea::vertical()
                    .id_salt("audit_fonts")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for f in &rep.fonts {
                            ui.label(format!("• {f}"));
                        }
                    });
                if !rep.external_links.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("External Links:").strong());
                    egui::ScrollArea::vertical()
                        .id_salt("audit_links")
                        .max_height(90.0)
                        .show(ui, |ui| {
                            for u in &rep.external_links {
                                ui.label(format!("• {u}"));
                            }
                        });
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new("Quick File Utilities").strong());
            ui.horizontal(|ui| {
                if ui
                    .button("Unblock Win11 Preview")
                    .on_hover_text("Removes Windows Zone.Identifier Mark-of-the-Web so File Explorer previews work")
                    .clicked()
                {
                    actions.push(DialogAction::RunUnblockCurrent);
                }
                if ui
                    .button(format!("Smart Rename → {suggested_name}"))
                    .clicked()
                {
                    actions.push(DialogAction::RunSmartRename(suggested_name.to_string()));
                }
            });
        });
    if !open {
        st.open = false;
    }
}

pub fn show_workspace_dialog(
    ctx: &egui::Context,
    st: &mut WorkspaceDialogState,
    workspaces: &[NamedWorkspace],
    open_tab_count: usize,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Workspaces (Saved Tab Collections)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut st.new_name)
                        .hint_text("Workspace name (e.g. Research Papers)")
                        .desired_width(240.0),
                );
                if ui
                    .add_enabled(
                        open_tab_count > 0 && !st.new_name.trim().is_empty(),
                        egui::Button::new("Save Tabs"),
                    )
                    .clicked()
                {
                    actions.push(DialogAction::SaveWorkspace(st.new_name.trim().to_string()));
                    st.new_name.clear();
                }
            });
            ui.separator();
            if workspaces.is_empty() {
                ui.label("No saved workspaces yet.");
            } else {
                for (i, ws) in workspaces.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!("{} ({} files)", ws.name, ws.files.len()))
                            .clicked()
                        {
                            actions.push(DialogAction::OpenWorkspace(i));
                            st.open = false;
                        }
                        if ui.small_button("Delete").clicked() {
                            actions.push(DialogAction::DeleteWorkspace(i));
                        }
                    });
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_signature_studio(
    ctx: &egui::Context,
    st: &mut SignatureStudioState,
    saved: &[SavedSignature],
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Signature Studio")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(440.0);

            if !saved.is_empty() {
                ui.label(RichText::new("Saved Signatures (click to stamp):").strong());
                ui.add_space(4.0);
                for (idx, sig) in saved.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let preview_label = match &sig.kind {
                            SavedSignatureKind::Drawn(_) => format!("{} (Drawn)", sig.name),
                            SavedSignatureKind::Typed(t) => format!("{} — \"{}\"", sig.name, t),
                        };
                        if ui.button(&preview_label).clicked() {
                            let kind = match &sig.kind {
                                SavedSignatureKind::Drawn(strokes) => StampKind::SignatureDrawn {
                                    strokes: strokes.clone(),
                                    color: sig.color,
                                },
                                SavedSignatureKind::Typed(text) => StampKind::SignatureTyped {
                                    text: text.clone(),
                                    color: sig.color,
                                },
                            };
                            actions.push(DialogAction::UseExistingSignature(kind));
                            st.open = false;
                        }
                        if ui.small_button("Delete").clicked() {
                            actions.push(DialogAction::DeleteSignature(idx));
                        }
                    });
                }
                ui.separator();
            }

            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.tab_typed, false, "Draw Signature");
                ui.selectable_value(&mut st.tab_typed, true, "Type Signature");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (label, col) in [
                        ("Black", [20, 20, 24, 255]),
                        ("Navy", [20, 36, 115, 255]),
                        ("Crimson", [185, 28, 56, 255]),
                    ] {
                        let active = st.ink_color == col;
                        if ui.selectable_label(active, label).clicked() {
                            st.ink_color = col;
                        }
                    }
                });
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("Label:");
                ui.text_edit_singleline(&mut st.sig_name);
            });
            ui.add_space(6.0);

            let stroke_col = Color32::from_rgba_unmultiplied(
                st.ink_color[0],
                st.ink_color[1],
                st.ink_color[2],
                255,
            );

            if !st.tab_typed {
                let (pad_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(420.0, 150.0), Sense::drag());
                let painter = ui.painter();
                painter.rect_filled(
                    pad_rect,
                    CornerRadius::same(8),
                    Color32::from_rgb(250, 250, 252),
                );
                painter.rect_stroke(
                    pad_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, Color32::from_rgb(180, 185, 196)),
                    egui::StrokeKind::Inside,
                );
                let base_y = pad_rect.min.y + pad_rect.height() * 0.78;
                painter.line_segment(
                    [
                        Pos2::new(pad_rect.min.x + 20.0, base_y),
                        Pos2::new(pad_rect.max.x - 20.0, base_y),
                    ],
                    Stroke::new(1.0, Color32::from_rgb(215, 218, 226)),
                );

                if resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let nx = ((pos.x - pad_rect.min.x) / pad_rect.width()).clamp(0.0, 1.0);
                        let ny = ((pos.y - pad_rect.min.y) / pad_rect.height()).clamp(0.0, 1.0);
                        st.active_stroke.push([nx, ny]);
                    }
                } else if resp.drag_stopped() && st.active_stroke.len() >= 2 {
                    let s = std::mem::take(&mut st.active_stroke);
                    st.draw_strokes.push(s);
                }

                for s in st.draw_strokes.iter().chain(std::iter::once(&st.active_stroke)) {
                    if s.len() >= 2 {
                        let pts: Vec<Pos2> = s
                            .iter()
                            .map(|p| {
                                Pos2::new(
                                    pad_rect.min.x + p[0] * pad_rect.width(),
                                    pad_rect.min.y + p[1] * pad_rect.height(),
                                )
                            })
                            .collect();
                        painter.add(egui::Shape::line(pts, Stroke::new(2.6, stroke_col)));
                    }
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Clear Pad").clicked() {
                        st.draw_strokes.clear();
                        st.active_stroke.clear();
                    }
                    let can_save = !st.draw_strokes.is_empty();
                    if ui
                        .add_enabled(
                            can_save,
                            egui::Button::new(
                                RichText::new("Save & Place on PDF")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(theme_accent(ui)),
                        )
                        .clicked()
                    {
                        let sig = SavedSignature {
                            name: if st.sig_name.trim().is_empty() {
                                "Signature".to_string()
                            } else {
                                st.sig_name.trim().to_string()
                            },
                            kind: SavedSignatureKind::Drawn(st.draw_strokes.clone()),
                            color: st.ink_color,
                        };
                        actions.push(DialogAction::SaveAndUseSignature(sig));
                        st.draw_strokes.clear();
                        st.open = false;
                    }
                });
            } else {
                ui.add(
                    egui::TextEdit::singleline(&mut st.typed_text)
                        .hint_text("Type your full name...")
                        .desired_width(420.0),
                );
                ui.add_space(8.0);
                Frame::new()
                    .fill(Color32::from_rgb(250, 250, 252))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 18))
                    .show(ui, |ui| {
                        ui.set_width(390.0);
                        ui.vertical_centered(|ui| {
                            let preview = if st.typed_text.trim().is_empty() {
                                "Your Signature"
                            } else {
                                st.typed_text.trim()
                            };
                            ui.label(
                                RichText::new(preview)
                                    .italics()
                                    .size(28.0)
                                    .color(stroke_col),
                            );
                        });
                    });
                ui.add_space(8.0);
                let can_save = !st.typed_text.trim().is_empty();
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(
                            RichText::new("Save & Place on PDF")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(theme_accent(ui)),
                    )
                    .clicked()
                {
                    let sig = SavedSignature {
                        name: if st.sig_name.trim().is_empty() {
                            st.typed_text.trim().to_string()
                        } else {
                            st.sig_name.trim().to_string()
                        },
                        kind: SavedSignatureKind::Typed(st.typed_text.trim().to_string()),
                        color: st.ink_color,
                    };
                    actions.push(DialogAction::SaveAndUseSignature(sig));
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_merge_dialog(
    ctx: &egui::Context,
    st: &mut MergeDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Merge PDFs")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(440.0);
            ui.label("Add two or more PDF files in the order you want to combine them:");
            ui.add_space(6.0);

            if ui.button("+ Add PDF Files...").clicked() {
                if let Some(files) = rfd::FileDialog::new()
                    .set_title("Select PDFs to Merge")
                    .add_filter("PDF Documents", &["pdf", "PDF"])
                    .pick_files()
                {
                    st.files.extend(files);
                }
            }
            ui.add_space(6.0);

            let mut swap: Option<(usize, usize)> = None;
            let mut remove_idx: Option<usize> = None;

            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    for (i, p) in st.files.iter().enumerate() {
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Document.pdf");
                        ui.horizontal(|ui| {
                            ui.label(format!("{}.", i + 1));
                            ui.label(RichText::new(name).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").clicked() {
                                        remove_idx = Some(i);
                                    }
                                    if i + 1 < st.files.len() && ui.small_button("Down").clicked() {
                                        swap = Some((i, i + 1));
                                    }
                                    if i > 0 && ui.small_button("Up").clicked() {
                                        swap = Some((i, i - 1));
                                    }
                                },
                            );
                        });
                    }
                });

            if let Some((a, b)) = swap {
                st.files.swap(a, b);
            }
            if let Some(r) = remove_idx {
                st.files.remove(r);
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let can_merge = st.files.len() >= 2;
                if ui
                    .add_enabled(
                        can_merge,
                        egui::Button::new(
                            RichText::new("Merge & Save PDF...")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(theme_accent(ui)),
                    )
                    .clicked()
                {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_title("Save Merged PDF")
                        .set_file_name("merged.pdf")
                        .add_filter("PDF Document", &["pdf"])
                        .save_file()
                    {
                        actions.push(DialogAction::RunMerge {
                            files: st.files.clone(),
                            dest,
                        });
                        st.open = false;
                    }
                }
                if ui.button("Clear List").clicked() {
                    st.files.clear();
                }
            });
        });
    if !open {
        st.open = false;
    }
}

pub fn show_split_extract_dialog(
    ctx: &egui::Context,
    st: &mut SplitExtractDialogState,
    page_count: usize,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Split & Extract Pages")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(RichText::new("Extract Specific Pages").strong());
            ui.label(format!(
                "Enter page numbers or ranges (1..{page_count}), e.g. 1-3, 5:"
            ));
            ui.text_edit_singleline(&mut st.range_input);
            let parsed = parse_page_ranges(&st.range_input, page_count);
            ui.label(
                RichText::new(format!("Selected: {} page(s)", parsed.len()))
                    .size(12.0)
                    .color(ui.visuals().weak_text_color()),
            );
            if ui
                .add_enabled(
                    !parsed.is_empty(),
                    egui::Button::new(
                        RichText::new("Extract to New PDF...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save Extracted Pages")
                    .set_file_name("extracted.pdf")
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                {
                    actions.push(DialogAction::RunExtract {
                        pages: parsed,
                        dest,
                    });
                    st.open = false;
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Split Entire PDF into Equal Chunks").strong());
            ui.horizontal(|ui| {
                ui.label("Pages per file:");
                ui.add(egui::DragValue::new(&mut st.split_every).range(1..=page_count.max(1)));
            });
            if ui.button("Choose Folder & Split PDF...").clicked() {
                if let Some(dest_dir) = rfd::FileDialog::new()
                    .set_title("Choose Output Folder for Split PDFs")
                    .pick_folder()
                {
                    actions.push(DialogAction::RunSplit {
                        split_every: st.split_every.max(1),
                        dest_dir,
                    });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_export_dialog(
    ctx: &egui::Context,
    st: &mut ExportDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Export & Convert")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.label(RichText::new("Export PDF Pages to Images").strong());
            ui.horizontal(|ui| {
                ui.label("Format:");
                ui.selectable_value(&mut st.as_jpeg, false, "PNG (Lossless)");
                ui.selectable_value(&mut st.as_jpeg, true, "JPEG (Smaller)");
            });
            ui.horizontal(|ui| {
                ui.label("Resolution:");
                ui.selectable_value(&mut st.dpi, 150, "150 DPI");
                ui.selectable_value(&mut st.dpi, 200, "200 DPI");
                ui.selectable_value(&mut st.dpi, 300, "300 DPI");
            });
            ui.checkbox(&mut st.current_page_only, "Current page only");
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Choose Folder & Export Images...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest_dir) = rfd::FileDialog::new()
                    .set_title("Choose Output Folder for Images")
                    .pick_folder()
                {
                    actions.push(DialogAction::RunExportImages {
                        current_only: st.current_page_only,
                        dpi: st.dpi,
                        jpeg: st.as_jpeg,
                        dest_dir,
                    });
                    st.open = false;
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Export Full Text").strong());
            if ui.button("Export All Text to .TXT...").clicked() {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Export PDF Text")
                    .set_file_name("document.txt")
                    .add_filter("Plain Text", &["txt"])
                    .save_file()
                {
                    actions.push(DialogAction::RunExportText { dest });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_watermark_dialog(
    ctx: &egui::Context,
    st: &mut WatermarkDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Add Text Watermark")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.horizontal(|ui| {
                ui.label("Text:");
                ui.text_edit_singleline(&mut st.text);
            });
            ui.horizontal(|ui| {
                ui.label("Font size:");
                ui.add(egui::Slider::new(&mut st.font_size, 18.0..=96.0));
            });
            ui.horizontal(|ui| {
                ui.label("Opacity %:");
                ui.add(egui::Slider::new(&mut st.opacity_pct, 8..=80));
            });
            ui.horizontal(|ui| {
                ui.label("Color:");
                for (name, rgb) in [
                    ("Crimson", [190, 30, 55]),
                    ("Slate", [90, 96, 110]),
                    ("Blue", [37, 99, 235]),
                ] {
                    if ui.selectable_label(st.color == rgb, name).clicked() {
                        st.color = rgb;
                    }
                }
            });
            ui.add_space(8.0);
            if ui
                .add_enabled(
                    !st.text.trim().is_empty(),
                    egui::Button::new(
                        RichText::new("Apply Watermark to All Pages")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                let alpha = ((st.opacity_pct as f32 / 100.0) * 255.0).round() as u8;
                actions.push(DialogAction::RunWatermark(WatermarkSpec {
                    text: st.text.trim().to_string(),
                    font_size: st.font_size,
                    alpha: alpha.max(15),
                    color: st.color,
                }));
                st.open = false;
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_form_fields_dialog(
    ctx: &egui::Context,
    open_flag: &mut bool,
    fields: &mut [FormFieldInfo],
    actions: &mut Vec<DialogAction>,
) {
    if !*open_flag {
        return;
    }
    let mut open = *open_flag;
    egui::Window::new("Interactive Form Fields")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([440.0, 360.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if fields.is_empty() {
                ui.label("This PDF does not contain fillable AcroForm fields.");
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Tip: You can still fill flat PDF forms using Fill & Sign (Text Box, Checkmark, Date, and Signature tools)!",
                    )
                    .size(12.0)
                    .color(ui.visuals().weak_text_color()),
                );
                return;
            }
            ui.label("Edit fields below and press Ctrl+S to save them into the PDF:");
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for field in fields.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("p.{}  {}", field.page_index + 1, field.name))
                                .strong(),
                        );
                        match &mut field.value {
                            FormFieldValue::Text(val) => {
                                let resp = ui.text_edit_singleline(val);
                                if resp.changed() {
                                    actions.push(DialogAction::UpdateFormField {
                                        page_index: field.page_index,
                                        field_name: field.name.clone(),
                                        value: FormFieldValue::Text(val.clone()),
                                    });
                                }
                            }
                            FormFieldValue::Checkbox(checked) => {
                                if ui.checkbox(checked, "").changed() {
                                    actions.push(DialogAction::UpdateFormField {
                                        page_index: field.page_index,
                                        field_name: field.name.clone(),
                                        value: FormFieldValue::Checkbox(*checked),
                                    });
                                }
                            }
                        }
                    });
                }
            });
        });
    *open_flag = open;
}

pub fn show_info_stats_dialog(
    ctx: &egui::Context,
    open_flag: &mut bool,
    title: &str,
    path_str: &str,
    file_size_str: &str,
    page_count: usize,
    md: &DocMetadata,
    stats: Option<&DocStats>,
) {
    if !*open_flag {
        return;
    }
    let mut open = *open_flag;
    egui::Window::new("Document Properties & Statistics")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Grid::new("doc_props_v2")
                .num_columns(2)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    row(ui, "File", title);
                    row(ui, "Location", path_str);
                    row(ui, "File Size", file_size_str);
                    row(ui, "Pages", &page_count.to_string());
                    if let Some(s) = stats {
                        row(ui, "Words", &s.words.to_string());
                        row(ui, "Characters", &s.chars.to_string());
                        let mins = ((s.words as f32 / 220.0).ceil() as usize).max(1);
                        row(ui, "Est. Read Time", &format!("~{mins} min"));
                        row(ui, "Form Fields", &s.form_fields.to_string());
                    } else {
                        row(ui, "Word Count", "Calculating...");
                    }
                    if let Some(v) = &md.title {
                        row(ui, "Title", v);
                    }
                    if let Some(v) = &md.author {
                        row(ui, "Author", v);
                    }
                    if let Some(v) = &md.subject {
                        row(ui, "Subject", v);
                    }
                    if let Some(v) = &md.creator {
                        row(ui, "Creator", v);
                    }
                    if let Some(v) = &md.producer {
                        row(ui, "Producer", v);
                    }
                });
        });
    *open_flag = open;
}

fn row(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.label(RichText::new(k).strong().color(ui.visuals().weak_text_color()));
    ui.label(v);
    ui.end_row();
}

pub fn show_ocr_dialog(
    ctx: &egui::Context,
    st: &mut OcrDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new(format!("Windows OCR — Page {}", st.page_index + 1))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([480.0, 360.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if st.loading {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label("Running built-in Windows OCR...");
                });
                return;
            }
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Copy All Text")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(theme_accent(ui)),
                    )
                    .clicked()
                {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(st.text.clone());
                    }
                }
                if ui.button("Translate OCR").clicked() && !st.text.trim().is_empty() {
                    actions.push(DialogAction::TranslateText(st.text.clone()));
                }
                if ui.button("Read Aloud").clicked() && !st.text.trim().is_empty() {
                    actions.push(DialogAction::SpeakText(st.text.clone()));
                }
                if ui.button("Save .TXT...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Save OCR Text")
                        .set_file_name(format!("ocr_page_{}.txt", st.page_index + 1))
                        .add_filter("Plain Text", &["txt"])
                        .save_file()
                    {
                        let _ = std::fs::write(p, &st.text);
                    }
                }
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut st.text)
                        .desired_width(f32::INFINITY)
                        .desired_rows(16),
                );
            });
        });
    if !open {
        st.open = false;
    }
}

pub fn show_compress_dialog(
    ctx: &egui::Context,
    st: &mut CompressDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Compress & Optimize PDF")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(370.0);
            ui.label("Choose a compression preset (great for scanned & image-heavy PDFs):");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.selectable_label(st.dpi == 110, "Smallest (Email)").clicked() {
                    st.dpi = 110;
                    st.jpeg_quality = 62;
                }
                if ui.selectable_label(st.dpi == 150, "Balanced").clicked() {
                    st.dpi = 150;
                    st.jpeg_quality = 78;
                }
                if ui.selectable_label(st.dpi == 200, "High Quality").clicked() {
                    st.dpi = 200;
                    st.jpeg_quality = 90;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Target DPI:");
                ui.add(egui::Slider::new(&mut st.dpi, 72..=300));
            });
            ui.horizontal(|ui| {
                ui.label("JPEG Quality:");
                ui.add(egui::Slider::new(&mut st.jpeg_quality, 35..=95));
            });
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Compress & Save PDF...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save Compressed PDF")
                    .set_file_name("compressed.pdf")
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                {
                    actions.push(DialogAction::RunCompress {
                        dpi: st.dpi,
                        jpeg_quality: st.jpeg_quality,
                        dest,
                    });
                    st.open = false;
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_crop_dialog(
    ctx: &egui::Context,
    st: &mut CropDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Crop Page Margins")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.horizontal(|ui| {
                if ui.small_button("Light Trim (4%)").clicked() {
                    st.top_pct = 4.0;
                    st.bottom_pct = 4.0;
                    st.left_pct = 4.0;
                    st.right_pct = 4.0;
                }
                if ui.small_button("Book Margin (8%)").clicked() {
                    st.top_pct = 7.0;
                    st.bottom_pct = 7.0;
                    st.left_pct = 9.0;
                    st.right_pct = 9.0;
                }
                if ui.small_button("Reset (0%)").clicked() {
                    st.top_pct = 0.0;
                    st.bottom_pct = 0.0;
                    st.left_pct = 0.0;
                    st.right_pct = 0.0;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Top %:   ");
                ui.add(egui::Slider::new(&mut st.top_pct, 0.0..=30.0));
            });
            ui.horizontal(|ui| {
                ui.label("Bottom %:");
                ui.add(egui::Slider::new(&mut st.bottom_pct, 0.0..=30.0));
            });
            ui.horizontal(|ui| {
                ui.label("Left %:  ");
                ui.add(egui::Slider::new(&mut st.left_pct, 0.0..=30.0));
            });
            ui.horizontal(|ui| {
                ui.label("Right %: ");
                ui.add(egui::Slider::new(&mut st.right_pct, 0.0..=30.0));
            });
            ui.checkbox(&mut st.all_pages, "Apply crop to all pages");
            ui.add_space(6.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Apply Crop")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                actions.push(DialogAction::RunCrop {
                    all_pages: st.all_pages,
                    margins: CropMarginsPct {
                        top: st.top_pct / 100.0,
                        bottom: st.bottom_pct / 100.0,
                        left: st.left_pct / 100.0,
                        right: st.right_pct / 100.0,
                    },
                });
                st.open = false;
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_header_footer_dialog(
    ctx: &egui::Context,
    st: &mut HeaderFooterDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Headers, Footers & Page Numbers")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.horizontal(|ui| {
                ui.label("Header:");
                ui.add(
                    egui::TextEdit::singleline(&mut st.header_text)
                        .hint_text("Optional top header text...")
                        .desired_width(260.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Footer:");
                ui.add(
                    egui::TextEdit::singleline(&mut st.footer_text)
                        .hint_text("Optional bottom footer text...")
                        .desired_width(260.0),
                );
            });
            ui.checkbox(
                &mut st.include_page_numbers,
                "Add automatic page numbers (Page 1 of N)",
            );
            if st.include_page_numbers {
                ui.horizontal(|ui| {
                    ui.label("Position:");
                    ui.selectable_value(&mut st.page_num_at_top, false, "Bottom Right");
                    ui.selectable_value(&mut st.page_num_at_top, true, "Top Right");
                });
            }
            ui.horizontal(|ui| {
                ui.label("Font size:");
                ui.add(egui::Slider::new(&mut st.font_size, 8.0..=18.0));
            });
            ui.add_space(6.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Apply to All Pages")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                actions.push(DialogAction::RunHeadersFooters(HeaderFooterSpec {
                    header_text: st.header_text.trim().to_string(),
                    footer_text: st.footer_text.trim().to_string(),
                    include_page_numbers: st.include_page_numbers,
                    page_num_at_top: st.page_num_at_top,
                    font_size: st.font_size,
                }));
                st.open = false;
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_security_dialog(
    ctx: &egui::Context,
    st: &mut SecurityDialogState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("PDF Security & Privacy")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(RichText::new("Password-Protect PDF (Encrypt)").strong());
            ui.horizontal(|ui| {
                ui.label("Open Password: ");
                ui.add(
                    egui::TextEdit::singleline(&mut st.user_password)
                        .password(true)
                        .desired_width(220.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Owner Password:");
                ui.add(
                    egui::TextEdit::singleline(&mut st.owner_password)
                        .password(true)
                        .hint_text("Optional permissions password")
                        .desired_width(220.0),
                );
            });
            ui.add_space(4.0);
            if ui
                .add_enabled(
                    !st.user_password.is_empty(),
                    egui::Button::new(
                        RichText::new("Encrypt & Save Protected PDF...")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save Password-Protected PDF")
                    .set_file_name("protected.pdf")
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                {
                    let owner = if st.owner_password.is_empty() {
                        st.user_password.clone()
                    } else {
                        st.owner_password.clone()
                    };
                    actions.push(DialogAction::RunEncryptSave {
                        user_password: st.user_password.clone(),
                        owner_password: owner,
                        dest,
                    });
                    st.user_password.clear();
                    st.owner_password.clear();
                    st.open = false;
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Sanitize & Lock Document").strong());
            ui.horizontal(|ui| {
                if ui
                    .button("Flatten All Annotations & Forms")
                    .on_hover_text(
                        "Permanently bakes annotations, signatures & forms into page graphics",
                    )
                    .clicked()
                {
                    actions.push(DialogAction::RunFlatten);
                    st.open = false;
                }
                if ui
                    .button("Strip Hidden Metadata")
                    .on_hover_text("Removes author, creator, producer & document properties")
                    .clicked()
                {
                    actions.push(DialogAction::RunStripMetadata);
                    st.open = false;
                }
            });
        });
    if !open {
        st.open = false;
    }
}

pub fn parse_page_ranges(input: &str, page_count: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for part in input.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            if let (Ok(s), Ok(e)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                if s >= 1 && e >= s {
                    for idx in s..=e.min(page_count) {
                        if !out.contains(&(idx - 1)) {
                            out.push(idx - 1);
                        }
                    }
                }
            }
        } else if let Ok(n) = p.parse::<usize>() {
            if n >= 1 && n <= page_count && !out.contains(&(n - 1)) {
                out.push(n - 1);
            }
        }
    }
    out
}

// =========================================================================
// v5.0 Student Suite: Unified Study Dock, Citations, Folder Search & Legend
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudyDockTab {
    #[default]
    Translate,
    Scratchpad,
    Flashcards,
    Dictionary,
}

#[derive(Default)]
pub struct StudyDockState {
    pub open: bool,
    pub tab: StudyDockTab,
    // Flashcards UI state
    pub card_front_draft: String,
    pub card_back_draft: String,
    pub card_draft_page: usize,
    pub quiz_mode: bool,
    pub quiz_index: usize,
    pub quiz_flipped: bool,
    // Dictionary UI state
    pub dict_query: String,
    pub dict_req_id: u64,
    pub dict_loading: bool,
    pub dict_title: String,
    pub dict_source: String,
    pub dict_body: String,
    pub dict_error: Option<String>,
}

pub struct CitationDialogState {
    pub open: bool,
    pub style: CitationStyle,
    pub title: String,
    pub author: String,
    pub year: String,
    pub publisher: String,
    pub url: String,
}

impl Default for CitationDialogState {
    fn default() -> Self {
        Self {
            open: false,
            style: CitationStyle::Apa7,
            title: String::new(),
            author: String::new(),
            year: "2026".to_string(),
            publisher: String::new(),
            url: String::new(),
        }
    }
}

pub struct FolderSearchHit {
    pub file: PathBuf,
    pub page_index: usize,
    pub snippet: String,
}

#[derive(Default)]
pub struct FolderSearchState {
    pub open: bool,
    pub folder: Option<PathBuf>,
    pub query: String,
    pub search_id: u64,
    pub searching: bool,
    pub scanned_files: usize,
    pub hits: Vec<FolderSearchHit>,
}

#[derive(Default)]
pub struct ColorLegendDialogState {
    pub open: bool,
}

#[derive(Default)]
pub struct UpdateDialogState {
    pub open: bool,
}

#[derive(Default)]
pub struct VoiceDialogState {
    pub open: bool,
}

/// Unified, collapsible Right Study Dock: Translate | Notes (Cornell) | Flashcards | Define
#[allow(clippy::too_many_arguments)]
pub fn show_study_dock(
    ui: &mut egui::Ui,
    dock: &mut StudyDockState,
    tr: &mut TranslatorPanelState,
    tr_cfg: &mut TranslatorConfig,
    doc_title: &str,
    current_page: usize,
    has_doc: bool,
    scratchpad: &mut StudyScratchpad,
    flashcards: &[Flashcard],
    default_voice_id: &mut String,
    source_voice_id: &mut String,
    translated_voice_id: &mut String,
    is_speaking: bool,
    actions: &mut Vec<DialogAction>,
) {
    if !dock.open {
        return;
    }

    let pal = crate::theme::current_palette(ui.ctx());
    let accent = pal.accent;

    egui::Panel::right("study_dock")
        .default_size(362.0)
        .size_range(300.0..=560.0)
        .frame(
            Frame::new()
                .fill(pal.window_fill)
                .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.85)))
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| {
            // Sleek Segmented Pill Navigation Bar with Crisp Vector Icons
            ui.horizontal(|ui| {
                Frame::new()
                    .fill(pal.tab_bar)
                    .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.65)))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (tab, icon, label) in [
                                (StudyDockTab::Translate, Icon::Translate, "Translate"),
                                (StudyDockTab::Scratchpad, Icon::Notes, "Notes"),
                                (StudyDockTab::Flashcards, Icon::Card, "Cards"),
                                (StudyDockTab::Dictionary, Icon::Sparkle, "Define"),
                            ] {
                                if icons::animated_icon_pill(
                                    ui,
                                    label,
                                    icon,
                                    label,
                                    dock.tab == tab,
                                    accent,
                                )
                                .clicked()
                                {
                                    dock.tab = tab;
                                }
                            }
                        });
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::mini_icon_btn(ui, "study_close", Icon::Close, true, accent)
                        .on_hover_text("Close Study Dock")
                        .clicked()
                    {
                        dock.open = false;
                    }
                });
            });
            ui.add_space(10.0);

            match dock.tab {
                StudyDockTab::Translate => {
                    // Top Target Language & Engine Bar Card
                    Frame::new()
                        .fill(pal.card_row_bg)
                        .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.7)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("To")
                                        .size(11.4)
                                        .strong()
                                        .color(ui.visuals().weak_text_color()),
                                );
                                let cur_name = translator::language_name(&tr_cfg.target_lang);
                                egui::ComboBox::from_id_salt("dock_translate_lang")
                                    .width(146.0)
                                    .selected_text(cur_name)
                                    .show_ui(ui, |ui| {
                                        for &(code, name) in translator::LANGUAGES {
                                            if ui
                                                .selectable_label(tr_cfg.target_lang == code, name)
                                                .clicked()
                                            {
                                                tr_cfg.target_lang = code.to_string();
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                                if !tr.source_text.trim().is_empty() {
                                                    actions.push(DialogAction::TranslateText(
                                                        tr.source_text.clone(),
                                                    ));
                                                }
                                            }
                                        }
                                    });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if icons::animated_icon_pill(
                                            ui,
                                            "tr_ai_btn",
                                            Icon::Sparkle,
                                            "AI",
                                            tr.show_settings,
                                            accent,
                                        )
                                        .on_hover_text("Translation Engine & AI Style")
                                        .clicked()
                                        {
                                            tr.show_settings = !tr.show_settings;
                                        }
                                        if has_doc
                                            && icons::animated_primary_btn(
                                                ui,
                                                "tr_page_btn",
                                                Icon::Document,
                                                "Page",
                                                accent,
                                                Vec2::new(62.0, 25.0),
                                            )
                                            .on_hover_text("Translate the entire current PDF page")
                                            .clicked()
                                        {
                                            actions.push(DialogAction::TranslateCurrentPage);
                                        }
                                    },
                                );
                            });

                            if tr.show_settings {
                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Translation Engine")
                                        .size(11.0)
                                        .strong()
                                        .color(pal.accent_soft),
                                );
                                egui::ComboBox::from_id_salt("tr_provider_combo")
                                    .width(ui.available_width() - 4.0)
                                    .selected_text(tr_cfg.provider.label())
                                    .show_ui(ui, |ui| {
                                        for p in [
                                            TranslateProvider::SmartFree,
                                            TranslateProvider::Gemini,
                                            TranslateProvider::OpenAiCompat,
                                            TranslateProvider::Ollama,
                                        ] {
                                            if ui
                                                .selectable_label(tr_cfg.provider == p, p.label())
                                                .clicked()
                                            {
                                                tr_cfg.provider = p;
                                                tr_cfg.use_ollama = p == TranslateProvider::Ollama;
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        }
                                    });

                                if tr_cfg.provider != TranslateProvider::SmartFree {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Translation Style")
                                            .size(11.0)
                                            .strong()
                                            .color(pal.accent_soft),
                                    );
                                    egui::ComboBox::from_id_salt("tr_style_combo")
                                        .width(ui.available_width() - 4.0)
                                        .selected_text(tr_cfg.style.label())
                                        .show_ui(ui, |ui| {
                                            for s in [
                                                TranslateStyle::Academic,
                                                TranslateStyle::Natural,
                                                TranslateStyle::Explain,
                                            ] {
                                                if ui
                                                    .selectable_label(tr_cfg.style == s, s.label())
                                                    .clicked()
                                                {
                                                    tr_cfg.style = s;
                                                    actions.push(DialogAction::SaveTranslatorConfig);
                                                    if !tr.source_text.trim().is_empty() {
                                                        actions.push(DialogAction::TranslateText(
                                                            tr.source_text.clone(),
                                                        ));
                                                    }
                                                }
                                            }
                                        });
                                }

                                ui.add_space(4.0);
                                match tr_cfg.provider {
                                    TranslateProvider::SmartFree => {
                                        ui.label(
                                            RichText::new(
                                                "Auto-reflows broken PDF lines into full sentences. For Medical/Academic AI Arabic, choose Gemini AI.",
                                            )
                                            .size(10.6)
                                            .color(ui.visuals().weak_text_color()),
                                        );
                                    }
                                    TranslateProvider::Gemini => {
                                        ui.label(
                                            RichText::new("Free API key: aistudio.google.com/apikey")
                                                .size(10.6)
                                                .color(pal.accent_soft),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label("Key:");
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut tr_cfg.gemini_api_key,
                                                    )
                                                    .password(true)
                                                    .desired_width(ui.available_width()),
                                                )
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Model:");
                                            if ui
                                                .text_edit_singleline(&mut tr_cfg.gemini_model)
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                    }
                                    TranslateProvider::OpenAiCompat => {
                                        ui.horizontal(|ui| {
                                            ui.label("Host:");
                                            if ui
                                                .text_edit_singleline(&mut tr_cfg.openai_host)
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Path:");
                                            if ui
                                                .text_edit_singleline(&mut tr_cfg.openai_path)
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Model:");
                                            if ui
                                                .text_edit_singleline(&mut tr_cfg.openai_model)
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Key:");
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut tr_cfg.openai_api_key,
                                                    )
                                                    .password(true)
                                                    .desired_width(ui.available_width()),
                                                )
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                    }
                                    TranslateProvider::Ollama => {
                                        ui.horizontal(|ui| {
                                            ui.label("Host:");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut tr_cfg.ollama_host)
                                                    .desired_width(105.0),
                                            );
                                            ui.label("Port:");
                                            ui.add(egui::DragValue::new(&mut tr_cfg.ollama_port));
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Model:");
                                            if ui
                                                .text_edit_singleline(&mut tr_cfg.ollama_model)
                                                .changed()
                                            {
                                                actions.push(DialogAction::SaveTranslatorConfig);
                                            }
                                        });
                                    }
                                }
                            }
                        });

                    ui.add_space(8.0);

                    // Auto-detect backwards Latin text exported from RTL PowerPoint PDFs!
                    if translator::looks_reversed_latin(&tr.source_text) {
                        let amber = Color32::from_rgb(245, 158, 11);
                        Frame::new()
                            .fill(amber.gamma_multiply(0.14))
                            .stroke(Stroke::new(1.0, amber.gamma_multiply(0.55)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Backwards PDF text detected")
                                            .size(11.2)
                                            .strong()
                                            .color(amber),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if icons::quick_bar_btn(
                                                ui,
                                                "tr_autofix_rev",
                                                Icon::Flip,
                                                "Fix & Translate",
                                                true,
                                                amber,
                                            )
                                            .clicked()
                                            {
                                                tr.source_text = translator::fix_reversed_latin_text(
                                                    &tr.source_text,
                                                );
                                                actions.push(DialogAction::TranslateText(
                                                    tr.source_text.clone(),
                                                ));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(6.0);
                    }

                    // Elevated Source Text Card
                    Frame::new()
                        .fill(pal.card_row_bg)
                        .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.75)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("ORIGINAL")
                                        .size(10.2)
                                        .strong()
                                        .color(pal.accent_soft),
                                );
                                if let Some(det) = &tr.detected_lang {
                                    Frame::new()
                                        .fill(pal.accent.gamma_multiply(0.16))
                                        .corner_radius(CornerRadius::same(99))
                                        .inner_margin(Margin::symmetric(7, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(det.to_uppercase())
                                                    .size(9.5)
                                                    .strong()
                                                    .color(pal.accent_soft),
                                            );
                                        });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !tr.source_text.is_empty()
                                            && ui.small_button("Clear").clicked()
                                        {
                                            tr.source_text.clear();
                                            tr.translated_text.clear();
                                            tr.error = None;
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .id_salt("dock_tr_src")
                                .max_height(105.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut tr.source_text)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(3)
                                            .hint_text("Select text on the PDF or type here..."),
                                    );
                                });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let has_src = !tr.source_text.trim().is_empty();
                                if icons::quick_bar_btn(
                                    ui,
                                    "tr_go",
                                    Icon::Translate,
                                    "Translate",
                                    true,
                                    accent,
                                )
                                .clicked()
                                    && has_src
                                {
                                    actions
                                        .push(DialogAction::TranslateText(tr.source_text.clone()));
                                }
                                if has_src
                                    && icons::quick_bar_btn(
                                        ui,
                                        "tr_read_src",
                                        Icon::Volume,
                                        "Read",
                                        false,
                                        accent,
                                    )
                                    .on_hover_text("Read original text aloud")
                                    .clicked()
                                {
                                    actions.push(DialogAction::SpeakWithVoice {
                                        text: tr.source_text.clone(),
                                        voice_id: source_voice_id.clone(),
                                    });
                                }
                                if has_src
                                    && icons::quick_bar_btn(
                                        ui,
                                        "tr_flip_src",
                                        Icon::Flip,
                                        "Flip",
                                        false,
                                        accent,
                                    )
                                    .on_hover_text("Fix backwards text exported from RTL PowerPoint PDFs")
                                    .clicked()
                                {
                                    tr.source_text =
                                        translator::fix_reversed_latin_text(&tr.source_text);
                                    actions
                                        .push(DialogAction::TranslateText(tr.source_text.clone()));
                                }
                                if is_speaking && ui.small_button("Stop").clicked() {
                                    actions.push(DialogAction::StopSpeaking);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Voice")
                                        .size(10.6)
                                        .color(ui.visuals().weak_text_color()),
                                );
                                let src_v = audio::voice_by_id(source_voice_id);
                                egui::ComboBox::from_id_salt("dock_src_voice")
                                    .width((ui.available_width() - 62.0).max(120.0))
                                    .selected_text(src_v.display_label())
                                    .show_ui(ui, |ui| {
                                        for v in audio::ACCENT_VOICES {
                                            let is_def = *default_voice_id == v.id;
                                            let lbl = if is_def {
                                                format!("{} [Default]", v.display_label())
                                            } else {
                                                v.display_label()
                                            };
                                            if ui
                                                .selectable_label(*source_voice_id == v.id, lbl)
                                                .clicked()
                                            {
                                                *source_voice_id = v.id.to_string();
                                                actions.push(DialogAction::SaveVoiceConfig);
                                            }
                                        }
                                    });
                                let is_def = *default_voice_id == *source_voice_id;
                                if ui
                                    .small_button(if is_def { "Default" } else { "Set Def" })
                                    .on_hover_text("Set as your global default voice")
                                    .clicked()
                                {
                                    actions.push(DialogAction::SetDefaultVoice(
                                        source_voice_id.clone(),
                                    ));
                                }
                            });
                        });

                    ui.add_space(10.0);

                    // Elevated Translation Result Card with Theme Accent Header
                    Frame::new()
                        .fill(pal.card_row_bg)
                        .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.42)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "TRANSLATION  →  {}",
                                        translator::language_name(&tr_cfg.target_lang)
                                    ))
                                    .size(10.4)
                                    .strong()
                                    .color(pal.accent_soft),
                                );
                                if tr.loading {
                                    ui.spinner();
                                }
                            });
                            if let Some(err) = &tr.error {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(err)
                                        .color(Color32::from_rgb(248, 113, 113))
                                        .size(11.4),
                                );
                            }
                            ui.add_space(6.0);
                            let out_h = (ui.available_height() - 78.0).max(115.0);
                            let is_rtl = translator::contains_arabic(&tr.translated_text);
                            egui::ScrollArea::vertical()
                                .id_salt("dock_tr_out")
                                .max_height(out_h)
                                .show(ui, |ui| {
                                    if is_rtl {
                                        Frame::new()
                                            .fill(pal.tab_bar)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::same(12))
                                            .show(ui, |ui| {
                                                let inner_w =
                                                    (ui.available_width() - 4.0).max(120.0);
                                                ui.set_width(inner_w);
                                                let font_id = egui::FontId::proportional(15.0);
                                                let text_col = ui.visuals().text_color();
                                                let visual_lines = wrap_and_reorder_rtl_for_egui(
                                                    ui,
                                                    &tr.translated_text,
                                                    inner_w - 6.0,
                                                    font_id.clone(),
                                                    text_col,
                                                );
                                                ui.with_layout(
                                                    egui::Layout::top_down(egui::Align::Max),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.y = 5.0;
                                                        for line in visual_lines {
                                                            if line.is_empty() {
                                                                ui.add_space(6.0);
                                                            } else {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(line)
                                                                            .font(font_id.clone())
                                                                            .color(text_col),
                                                                    )
                                                                    .extend(),
                                                                );
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                    } else {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut tr.translated_text)
                                                .desired_width(f32::INFINITY)
                                                .desired_rows(9)
                                                .hint_text("Translation appears here..."),
                                        );
                                    }
                                });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Voice")
                                        .size(10.6)
                                        .color(ui.visuals().weak_text_color()),
                                );
                                let tr_v = audio::voice_by_id(translated_voice_id);
                                egui::ComboBox::from_id_salt("dock_tr_voice")
                                    .width((ui.available_width() - 62.0).max(120.0))
                                    .selected_text(tr_v.display_label())
                                    .show_ui(ui, |ui| {
                                        for v in audio::ACCENT_VOICES {
                                            let is_def = *default_voice_id == v.id;
                                            let lbl = if is_def {
                                                format!("{} [Default]", v.display_label())
                                            } else {
                                                v.display_label()
                                            };
                                            if ui
                                                .selectable_label(*translated_voice_id == v.id, lbl)
                                                .clicked()
                                            {
                                                *translated_voice_id = v.id.to_string();
                                                actions.push(DialogAction::SaveVoiceConfig);
                                            }
                                        }
                                    });
                                let is_def = *default_voice_id == *translated_voice_id;
                                if ui
                                    .small_button(if is_def { "Default" } else { "Set Def" })
                                    .on_hover_text("Set as your global default voice")
                                    .clicked()
                                {
                                    actions.push(DialogAction::SetDefaultVoice(
                                        translated_voice_id.clone(),
                                    ));
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let has_out = !tr.translated_text.trim().is_empty();
                                if has_out
                                    && icons::quick_bar_btn(
                                        ui,
                                        "tr_read_out",
                                        Icon::Volume,
                                        "Read Translation",
                                        true,
                                        accent,
                                    )
                                    .clicked()
                                {
                                    actions.push(DialogAction::SpeakWithVoice {
                                        text: tr.translated_text.clone(),
                                        voice_id: translated_voice_id.clone(),
                                    });
                                }
                                if is_speaking && ui.small_button("Stop").clicked() {
                                    actions.push(DialogAction::StopSpeaking);
                                }
                                if has_out
                                    && icons::quick_bar_btn(
                                        ui,
                                        "tr_copy_out",
                                        Icon::Copy,
                                        "Copy",
                                        false,
                                        accent,
                                    )
                                    .clicked()
                                {
                                    if let Ok(mut cb) = arboard::Clipboard::new() {
                                        let _ = cb.set_text(tr.translated_text.clone());
                                    }
                                }
                                if has_doc
                                    && has_out
                                    && icons::quick_bar_btn(
                                        ui,
                                        "tr_pin_out",
                                        Icon::Notes,
                                        "Pin Note",
                                        false,
                                        accent,
                                    )
                                    .clicked()
                                {
                                    actions.push(DialogAction::PinTranslationAsNote(
                                        tr.translated_text.clone(),
                                    ));
                                }
                            });
                        });
                }

                StudyDockTab::Scratchpad => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Study Scratchpad").size(12.5).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .selectable_label(scratchpad.cornell_mode, "Cornell")
                                .on_hover_text("Toggle Cornell Method (Cues / Notes / Summary) vs Freeform Markdown")
                                .clicked()
                            {
                                scratchpad.cornell_mode = !scratchpad.cornell_mode;
                                actions.push(DialogAction::ScratchpadChanged);
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if has_doc && ui.small_button(format!("+ [p. {}]", current_page + 1)).clicked() {
                            if !scratchpad.notes.is_empty() && !scratchpad.notes.ends_with('\n') {
                                scratchpad.notes.push('\n');
                            }
                            scratchpad
                                .notes
                                .push_str(&format!("[p. {}] ", current_page + 1));
                            actions.push(DialogAction::ScratchpadChanged);
                        }
                        if ui.small_button("Copy MD").clicked() {
                            let md = scratchpad.to_markdown(doc_title);
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                let _ = cb.set_text(md);
                            }
                        }
                        if ui.small_button("Export .md").clicked() {
                            let md = scratchpad.to_markdown(doc_title);
                            if let Some(dest) = rfd::FileDialog::new()
                                .set_title("Export Study Scratchpad")
                                .set_file_name("study_notes.md")
                                .add_filter("Markdown", &["md"])
                                .save_file()
                            {
                                let _ = std::fs::write(dest, md);
                            }
                        }
                    });

                    // Clickable [p. N] jump chips parsed from notes!
                    if has_doc {
                        let mut page_refs: Vec<usize> = Vec::new();
                        let combined = format!("{}\n{}", scratchpad.cues, scratchpad.notes);
                        let mut rest = combined.as_str();
                        while let Some(pos) = rest.find("[p.") {
                            let after = &rest[pos + 3..];
                            if let Some(end) = after.find(']') {
                                if let Ok(n) = after[..end].trim().parse::<usize>() {
                                    if n >= 1 && !page_refs.contains(&(n - 1)) {
                                        page_refs.push(n - 1);
                                    }
                                }
                                rest = &after[end + 1..];
                            } else {
                                break;
                            }
                        }
                        if !page_refs.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Jump:")
                                        .size(11.0)
                                        .color(ui.visuals().weak_text_color()),
                                );
                                for p in page_refs.into_iter().take(10) {
                                    if ui.small_button(format!("p.{}", p + 1)).clicked() {
                                        actions.push(DialogAction::JumpToPage(p));
                                    }
                                }
                            });
                        }
                    }

                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("dock_scratch_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if scratchpad.cornell_mode {
                                ui.label(
                                    RichText::new("1. Cues / Exam Questions")
                                        .size(11.5)
                                        .strong()
                                        .color(theme_accent(ui)),
                                );
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut scratchpad.cues)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(4)
                                            .hint_text("Key questions, terms, exam cues..."),
                                    )
                                    .changed()
                                {
                                    actions.push(DialogAction::ScratchpadChanged);
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("2. Main Notes (Auto-saved per PDF)")
                                        .size(11.5)
                                        .strong()
                                        .color(theme_accent(ui)),
                                );
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut scratchpad.notes)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(11)
                                            .hint_text("Take notes here or click '+ Notes' on any highlighted passage..."),
                                    )
                                    .changed()
                                {
                                    actions.push(DialogAction::ScratchpadChanged);
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("3. 3-Sentence Summary")
                                        .size(11.5)
                                        .strong()
                                        .color(theme_accent(ui)),
                                );
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut scratchpad.summary)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(4)
                                            .hint_text("Summarize the chapter in your own words..."),
                                    )
                                    .changed()
                                {
                                    actions.push(DialogAction::ScratchpadChanged);
                                }
                            } else if ui
                                .add(
                                    egui::TextEdit::multiline(&mut scratchpad.notes)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(22)
                                        .hint_text("Markdown notes (auto-saved per PDF)..."),
                                )
                                .changed()
                            {
                                actions.push(DialogAction::ScratchpadChanged);
                            }
                        });
                }

                StudyDockTab::Flashcards => {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut dock.quiz_mode, false, format!("Deck ({})", flashcards.len()));
                        ui.selectable_value(&mut dock.quiz_mode, true, "Quiz Mode");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !flashcards.is_empty()
                                && ui
                                    .small_button("Export Anki")
                                    .on_hover_text("Export UTF-8 TSV ready for Anki -> File -> Import")
                                    .clicked()
                            {
                                let tsv = student::export_anki_tsv(flashcards);
                                if let Some(dest) = rfd::FileDialog::new()
                                    .set_title("Export Anki Flashcard Deck (.tsv)")
                                    .set_file_name("rust_pdf_anki_deck.tsv")
                                    .add_filter("Anki TSV", &["tsv", "txt"])
                                    .save_file()
                                {
                                    let _ = std::fs::write(dest, tsv);
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);

                    if dock.quiz_mode {
                        if flashcards.is_empty() {
                            ui.label("Create a few flashcards first (or select PDF text → Make Card)!");
                        } else {
                            let idx = dock.quiz_index % flashcards.len();
                            let card = &flashcards[idx];
                            ui.label(
                                RichText::new(format!(
                                    "Card {} / {}  ·  p.{}  ·  Mastery Lv.{}",
                                    idx + 1,
                                    flashcards.len(),
                                    card.page_index + 1,
                                    card.box_level
                                ))
                                .size(11.5)
                                .color(ui.visuals().weak_text_color()),
                            );
                            ui.add_space(6.0);
                            Frame::new()
                                .fill(ui.visuals().faint_bg_color)
                                .stroke(Stroke::new(1.0, theme_accent(ui).gamma_multiply(0.6)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new("QUESTION").size(10.5).strong().color(theme_accent(ui)));
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(&card.front).size(14.0).strong());
                                    if dock.quiz_flipped {
                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("ANSWER")
                                                .size(10.5)
                                                .strong()
                                                .color(Color32::from_rgb(34, 197, 94)),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(&card.back).size(13.0));
                                    }
                                });
                            ui.add_space(10.0);
                            if !dock.quiz_flipped {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Show Answer")
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme_accent(ui))
                                        .min_size(Vec2::new(ui.available_width(), 32.0)),
                                    )
                                    .clicked()
                                {
                                    dock.quiz_flipped = true;
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    if ui.button("Again").clicked() {
                                        actions.push(DialogAction::RateFlashcard {
                                            id: card.id,
                                            box_level: 0,
                                        });
                                        dock.quiz_index = (idx + 1) % flashcards.len();
                                        dock.quiz_flipped = false;
                                    }
                                    if ui.button("Good").clicked() {
                                        actions.push(DialogAction::RateFlashcard {
                                            id: card.id,
                                            box_level: (card.box_level + 1).min(3),
                                        });
                                        dock.quiz_index = (idx + 1) % flashcards.len();
                                        dock.quiz_flipped = false;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Easy").color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(22, 163, 74)),
                                        )
                                        .clicked()
                                    {
                                        actions.push(DialogAction::RateFlashcard {
                                            id: card.id,
                                            box_level: 3,
                                        });
                                        dock.quiz_index = (idx + 1) % flashcards.len();
                                        dock.quiz_flipped = false;
                                    }
                                });
                            }
                        }
                    } else {
                        // Create Card box
                        Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(RichText::new("New Flashcard").size(11.8).strong());
                                ui.add(
                                    egui::TextEdit::multiline(&mut dock.card_front_draft)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(2)
                                        .hint_text("Front (Question / Cloze prompt)..."),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::TextEdit::multiline(&mut dock.card_back_draft)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(3)
                                        .hint_text("Back (Answer / Highlighted definition)..."),
                                );
                                ui.add_space(4.0);
                                let can_add = !dock.card_front_draft.trim().is_empty()
                                    && !dock.card_back_draft.trim().is_empty();
                                if ui
                                    .add_enabled(
                                        can_add,
                                        egui::Button::new(
                                            RichText::new("+ Add to Deck")
                                                .size(11.8)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme_accent(ui)),
                                    )
                                    .clicked()
                                {
                                    actions.push(DialogAction::AddFlashcard {
                                        front: dock.card_front_draft.trim().to_string(),
                                        back: dock.card_back_draft.trim().to_string(),
                                        page_index: dock.card_draft_page,
                                    });
                                    dock.card_front_draft.clear();
                                    dock.card_back_draft.clear();
                                }
                            });
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("dock_cards_list")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for card in flashcards.iter().rev() {
                                    Frame::new()
                                        .fill(ui.visuals().faint_bg_color)
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "p.{} · Lv.{}",
                                                        card.page_index + 1,
                                                        card.box_level
                                                    ))
                                                    .size(10.8)
                                                    .color(theme_accent(ui)),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui.small_button("×").clicked() {
                                                            actions.push(
                                                                DialogAction::DeleteFlashcard(
                                                                    card.id,
                                                                ),
                                                            );
                                                        }
                                                        if has_doc
                                                            && ui.small_button("Go").clicked()
                                                        {
                                                            actions.push(DialogAction::JumpToPage(
                                                                card.page_index,
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                            ui.label(RichText::new(&card.front).size(12.2).strong());
                                            ui.label(
                                                RichText::new(&card.back)
                                                    .size(11.5)
                                                    .color(ui.visuals().weak_text_color()),
                                            );
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                    }
                }

                StudyDockTab::Dictionary => {
                    ui.label(RichText::new("Academic Dictionary & Wikipedia").size(12.2).strong());
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut dock.dict_query)
                                .desired_width(ui.available_width() - 68.0)
                                .hint_text("Word or concept..."),
                        );
                        let go = ui.button("Define").clicked()
                            || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        if go && !dock.dict_query.trim().is_empty() {
                            actions.push(DialogAction::DefineTerm(dock.dict_query.clone()));
                        }
                    });
                    ui.add_space(6.0);
                    if dock.dict_loading {
                        ui.spinner();
                        ui.label("Looking up definition...");
                    } else if let Some(err) = &dock.dict_error {
                        ui.label(
                            RichText::new(err)
                                .color(Color32::from_rgb(248, 113, 113))
                                .size(12.0),
                        );
                    } else if !dock.dict_body.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&dock.dict_title).size(15.0).strong());
                            ui.label(
                                RichText::new(format!("({})", dock.dict_source))
                                    .size(11.0)
                                    .color(theme_accent(ui)),
                            );
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("dock_dict_body")
                            .max_height((ui.available_height() - 48.0).max(160.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(&dock.dict_body).size(12.8));
                            });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("+ Send to Notes").clicked() {
                                if !scratchpad.notes.is_empty() && !scratchpad.notes.ends_with('\n') {
                                    scratchpad.notes.push('\n');
                                }
                                scratchpad.notes.push_str(&format!(
                                    "**{}**: {}\n",
                                    dock.dict_title,
                                    dock.dict_body.lines().next().unwrap_or("")
                                ));
                                actions.push(DialogAction::ScratchpadChanged);
                                dock.tab = StudyDockTab::Scratchpad;
                            }
                            if ui.small_button("Make Flashcard").clicked() {
                                dock.card_front_draft = format!("Define: {}", dock.dict_title);
                                dock.card_back_draft = dock.dict_body.clone();
                                dock.card_draft_page = current_page;
                                dock.tab = StudyDockTab::Flashcards;
                                dock.quiz_mode = false;
                            }
                        });
                    } else {
                        ui.label(
                            RichText::new("Select any word or concept in a PDF and click 'Define' for an instant dictionary or Wikipedia summary.")
                                .size(11.8)
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                }
            }
        });
}

pub fn show_citation_dialog(ctx: &egui::Context, st: &mut CitationDialogState) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Cite This Document (APA / MLA / IEEE / BibTeX)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(460.0);
            ui.horizontal(|ui| {
                for &s in CitationStyle::ALL {
                    ui.selectable_value(&mut st.style, s, s.label());
                }
            });
            ui.separator();
            egui::Grid::new("cite_fields")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    ui.label("Title:");
                    ui.add(egui::TextEdit::singleline(&mut st.title).desired_width(360.0));
                    ui.end_row();
                    ui.label("Author(s):");
                    ui.add(egui::TextEdit::singleline(&mut st.author).desired_width(360.0));
                    ui.end_row();
                    ui.label("Year:");
                    ui.add(egui::TextEdit::singleline(&mut st.year).desired_width(120.0));
                    ui.end_row();
                    ui.label("Publisher:");
                    ui.add(egui::TextEdit::singleline(&mut st.publisher).desired_width(360.0));
                    ui.end_row();
                    ui.label("DOI / URL:");
                    ui.add(egui::TextEdit::singleline(&mut st.url).desired_width(360.0));
                    ui.end_row();
                });

            ui.add_space(8.0);
            let mut formatted = student::format_citation(
                st.style,
                &st.title,
                &st.author,
                &st.year,
                &st.publisher,
                &st.url,
            );
            ui.label(RichText::new("Formatted Citation:").strong());
            ui.add(
                egui::TextEdit::multiline(&mut formatted)
                    .desired_width(450.0)
                    .desired_rows(4),
            );
            ui.add_space(6.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Copy Citation to Clipboard")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme_accent(ui)),
                )
                .clicked()
            {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(formatted);
                }
            }
        });
    if !open {
        st.open = false;
    }
}

pub fn show_folder_search_dialog(
    ctx: &egui::Context,
    st: &mut FolderSearchState,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Search Course Folder (Multi-PDF Library Search)")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 460.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose Course Folder...").clicked() {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose Folder Containing PDFs / Lecture Slides")
                        .pick_folder()
                    {
                        st.folder = Some(dir);
                    }
                }
                if let Some(dir) = &st.folder {
                    ui.label(
                        RichText::new(dir.display().to_string())
                            .size(11.5)
                            .color(ui.visuals().weak_text_color()),
                    );
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut st.query)
                        .desired_width(420.0)
                        .hint_text("Search keyword across all PDFs in folder (e.g. eigenvalues)..."),
                );
                let run = ui
                    .add_enabled(
                        st.folder.is_some() && !st.query.trim().is_empty(),
                        egui::Button::new(
                            RichText::new("Search All PDFs")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(theme_accent(ui)),
                    )
                    .clicked()
                    || (resp.has_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && st.folder.is_some()
                        && !st.query.trim().is_empty());
                if run {
                    if let Some(folder) = st.folder.clone() {
                        actions.push(DialogAction::RunFolderSearch {
                            folder,
                            query: st.query.clone(),
                        });
                    }
                }
            });

            ui.separator();
            if st.searching {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!(
                        "Scanning PDFs... {} match(es) found so far",
                        st.hits.len()
                    ));
                });
            } else if st.scanned_files > 0 {
                ui.label(
                    RichText::new(format!(
                        "Scanned {} PDF(s) — {} match(es). Click any match to open that exact page:",
                        st.scanned_files,
                        st.hits.len()
                    ))
                    .size(11.8)
                    .color(ui.visuals().weak_text_color()),
                );
            }

            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for hit in &st.hits {
                        let fname = hit
                            .file
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Document.pdf");
                        let card = Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 6));
                        let r = card
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(fname).strong().color(theme_accent(ui)));
                                    ui.label(
                                        RichText::new(format!("Page {}", hit.page_index + 1))
                                            .size(11.5)
                                            .strong(),
                                    );
                                });
                                ui.label(RichText::new(&hit.snippet).size(11.8));
                            })
                            .response
                            .interact(Sense::click());
                        if r.clicked() {
                            actions.push(DialogAction::OpenFileAtPage {
                                path: hit.file.clone(),
                                page_index: hit.page_index,
                            });
                            st.open = false;
                        }
                        ui.add_space(4.0);
                    }
                });
        });
    if !open {
        st.open = false;
    }
}

pub fn show_color_legend_dialog(
    ctx: &egui::Context,
    st: &mut ColorLegendDialogState,
    legend: &mut ColorLegend,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Highlight Color Meanings (Study Legend)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label("Customize what each highlight color means in your Notes Hub & Markdown exports:");
            ui.add_space(6.0);
            let mut changed = false;
            for (col, field) in [
                (Color32::from_rgb(250, 204, 21), &mut legend.yellow),
                (Color32::from_rgb(34, 197, 94), &mut legend.green),
                (Color32::from_rgb(56, 189, 248), &mut legend.cyan),
                (Color32::from_rgb(244, 63, 94), &mut legend.pink),
                (Color32::from_rgb(249, 115, 22), &mut legend.orange),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 6.5, col);
                    if ui.text_edit_singleline(field).changed() {
                        changed = true;
                    }
                });
            }
            if changed {
                actions.push(DialogAction::SaveColorLegend);
            }
        });
    if !open {
        st.open = false;
    }
}

/// Wraps an Arabic / mixed paragraph in LOGICAL order by exact rendered pixel width,
/// then reorders each line's words into visual RTL order for egui 0.38 (`harfrust` per-word shaping).
fn wrap_and_reorder_rtl_for_egui(
    ui: &egui::Ui,
    text: &str,
    max_width_px: f32,
    font_id: egui::FontId,
    color: Color32,
) -> Vec<String> {
    let limit = max_width_px.max(100.0);
    let mut out = Vec::new();

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }

        let mut logical_lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for word in trimmed.split_whitespace() {
            let candidate = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            let w = ui
                .painter()
                .layout_no_wrap(candidate.clone(), font_id.clone(), color)
                .size()
                .x;
            if !cur.is_empty() && w > limit {
                logical_lines.push(std::mem::take(&mut cur));
                cur.push_str(word);
            } else {
                cur = candidate;
            }
        }
        if !cur.is_empty() {
            logical_lines.push(cur);
        }

        for ll in logical_lines {
            out.push(translator::reorder_rtl_line_for_egui(&ll));
        }
    }
    out
}

/// Accent Voice Studio modal — browse all accent-named voices, preview them, and set your Default Voice!
pub fn show_voice_dialog(
    ctx: &egui::Context,
    st: &mut VoiceDialogState,
    default_voice_id: &mut String,
    source_voice_id: &mut String,
    translated_voice_id: &mut String,
    is_speaking: bool,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    egui::Window::new("Voice & Accent Studio")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([520.0, 480.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let def_v = audio::voice_by_id(default_voice_id);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Default Voice: {}", def_v.display_label()))
                        .size(13.0)
                        .strong()
                        .color(theme_accent(ui)),
                );
                if is_speaking {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Stop Speaking").clicked() {
                            actions.push(DialogAction::StopSpeaking);
                        }
                    });
                }
            });
            ui.label(
                RichText::new(
                    "Powered by genuine Microsoft Neural voice actors — every accent has its own distinct human voice. Pick your Default Voice, or assign separate voices for Original vs Translated reading.",
                )
                .size(11.4)
                .color(ui.visuals().weak_text_color()),
            );
            ui.separator();

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for v in audio::ACCENT_VOICES {
                        let is_def = *default_voice_id == v.id;
                        let is_src = *source_voice_id == v.id;
                        let is_tr = *translated_voice_id == v.id;

                        Frame::new()
                            .fill(if is_def {
                                theme_accent(ui).gamma_multiply(0.18)
                            } else {
                                ui.visuals().faint_bg_color
                            })
                            .stroke(if is_def {
                                Stroke::new(1.0, theme_accent(ui).gamma_multiply(0.75))
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(v.name).size(13.0).strong());
                                        ui.label(
                                            RichText::new(format!("{} ({})", v.accent, v.locale))
                                                .size(11.0)
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let sample = match v.id {
                                                "salman" => "مرحباً، أنا سلمان بصوت عربي سعودي وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "reem" => "مرحباً، أنا ريم بصوت عربي سعودي وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "nour" => "أهلاً، أنا نور بصوت مصري وجاهزة أقرأ لك دروسك.".to_string(),
                                                "hamdan" => "مرحباً، أنا حمدان من الإمارات وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "fahed" => "مرحباً، أنا فهد من الكويت وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "taim" => "مرحباً، أنا تيم من الأردن وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "rami" => "مرحباً، أنا رامي من لبنان وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "omar" => "مرحباً، أنا عمر من ليبيا وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                "jamal" => "مرحباً، أنا جمال من المغرب وسأقرأ لك ملاحظاتك الدراسية.".to_string(),
                                                _ => match v.lang_prefix {
                                                    "ar" => "مرحباً، سأقرأ لك ملاحظاتك الدراسية الآن.".to_string(),
                                                    "es" => format!("Hola, soy {}. Listo para estudiar.", v.name),
                                                    "fr" => format!("Bonjour, je suis {}. Prêt pour étudier.", v.name),
                                                    "de" => format!("Hallo, ich bin {}. Bereit zum Lernen.", v.name),
                                                    "tr" => format!("Merhaba, ben {}. Ders çalışmaya hazırım.", v.name),
                                                    "it" => format!("Ciao, sono {}. Pronto per studiare.", v.name),
                                                    "pt" => format!("Olá, eu sou {}. Pronto para estudar.", v.name),
                                                    "ru" => format!("Привет, я {}. Готов к учёбе.", v.name),
                                                    "ja" => "こんにちは、一緒に勉強しましょう。".to_string(),
                                                    "ko" => "안녕하세요, 함께 공부해요.".to_string(),
                                                    "zh" => "你好，我们一起学习吧。".to_string(),
                                                    "hi" => "नमस्ते, आइए साथ मिलकर पढ़ाई करें।".to_string(),
                                                    "ur" => "سلام، آئیے مل کر مطالعہ کریں۔".to_string(),
                                                    _ => format!("Hello! I am {}, speaking with a {} accent.", v.name, v.accent),
                                                },
                                            };
                                            if ui.small_button("Test").clicked() {
                                                actions.push(DialogAction::SpeakWithVoice {
                                                    text: sample,
                                                    voice_id: v.id.to_string(),
                                                });
                                            }
                                            if ui
                                                .selectable_label(is_tr, "Trans")
                                                .on_hover_text("Use for Translated text")
                                                .clicked()
                                            {
                                                *translated_voice_id = v.id.to_string();
                                                actions.push(DialogAction::SaveVoiceConfig);
                                            }
                                            if ui
                                                .selectable_label(is_src, "Orig")
                                                .on_hover_text("Use for Original/Untranslated text")
                                                .clicked()
                                            {
                                                *source_voice_id = v.id.to_string();
                                                actions.push(DialogAction::SaveVoiceConfig);
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(if is_def {
                                                            "Default"
                                                        } else {
                                                            "Set Default"
                                                        })
                                                        .size(11.0)
                                                        .color(if is_def {
                                                            Color32::WHITE
                                                        } else {
                                                            ui.visuals().text_color()
                                                        }),
                                                    )
                                                    .fill(if is_def {
                                                        theme_accent(ui)
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    }),
                                                )
                                                .clicked()
                                            {
                                                actions.push(DialogAction::SetDefaultVoice(
                                                    v.id.to_string(),
                                                ));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
        });
    if !open {
        st.open = false;
    }
}


/// Clean consumer-facing Updates modal — checks, downloads with progress, and restarts to install in-app.
pub fn show_updates_dialog(
    ctx: &egui::Context,
    st: &mut UpdateDialogState,
    auto_check: &mut bool,
    status: &UpdateStatus,
    actions: &mut Vec<DialogAction>,
) {
    if !st.open {
        return;
    }
    let mut open = st.open;
    let emerald = Color32::from_rgb(16, 185, 129);
    let sky = Color32::from_rgb(56, 189, 248);
    let rose = Color32::from_rgb(244, 63, 94);

    egui::Window::new("Software Updates")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            // Version Header Card
            Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("Rust PDF v{}", updater::CURRENT_VERSION))
                                    .size(16.0)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new("Windows x64")
                                    .size(11.0)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let busy = matches!(
                                status,
                                UpdateStatus::Checking
                                    | UpdateStatus::Downloading { .. }
                                    | UpdateStatus::Verifying { .. }
                                    | UpdateStatus::Installing
                            );
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(
                                        RichText::new(if matches!(status, UpdateStatus::Checking) {
                                            "Checking..."
                                        } else {
                                            "Check for Updates"
                                        })
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                    )
                                    .fill(theme_accent(ui))
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                            {
                                actions.push(DialogAction::CheckForUpdates);
                            }
                        });
                    });
                });

            ui.add_space(10.0);

            match status {
                UpdateStatus::Idle => {
                    ui.label(
                        RichText::new("Click 'Check for Updates' to see if a newer version of Rust PDF is available.")
                            .size(12.0)
                            .color(ui.visuals().weak_text_color()),
                    );
                }
                UpdateStatus::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Checking for updates...").size(12.5));
                    });
                }
                UpdateStatus::UpToDate { latest_version, .. } => {
                    Frame::new()
                        .fill(emerald.gamma_multiply(0.14))
                        .stroke(Stroke::new(1.0, emerald.gamma_multiply(0.5)))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Rust PDF is up to date! (v{latest_version})"))
                                    .size(12.5)
                                    .strong()
                                    .color(emerald),
                            );
                        });
                }
                UpdateStatus::Available(rel) => {
                    Frame::new()
                        .fill(sky.gamma_multiply(0.12))
                        .stroke(Stroke::new(1.0, sky.gamma_multiply(0.55)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Update Available — v{}", rel.version))
                                        .size(14.0)
                                        .strong()
                                        .color(sky),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  •  {}",
                                            updater::format_bytes(rel.asset_size),
                                            rel.published_at
                                        ))
                                        .size(11.0)
                                        .color(ui.visuals().weak_text_color()),
                                    );
                                });
                            });
                            if !rel.notes.trim().is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new("What's New").size(11.5).strong());
                                egui::ScrollArea::vertical()
                                    .id_salt("update_release_notes")
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(&rel.notes).size(11.8));
                                    });
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Download & Install")
                                            .size(12.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(emerald)
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                            {
                                actions.push(DialogAction::DownloadUpdate(rel.clone()));
                            }
                        });
                }
                UpdateStatus::Downloading {
                    release,
                    downloaded,
                    total,
                } => {
                    let frac = if *total > 0 {
                        (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Downloading Rust PDF v{}...", release.version))
                                    .size(12.5)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .show_percentage()
                                    .animate(true)
                                    .text(format!(
                                        "{} / {} ({:.0}%)",
                                        updater::format_bytes(*downloaded),
                                        updater::format_bytes(*total),
                                        frac * 100.0
                                    )),
                            );
                            ui.add_space(6.0);
                            if ui.small_button("Cancel").clicked() {
                                actions.push(DialogAction::CancelUpdateDownload);
                            }
                        });
                }
                UpdateStatus::Verifying { release } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Preparing Rust PDF v{}...", release.version))
                                .size(12.0),
                        );
                    });
                }
                UpdateStatus::ReadyToInstall {
                    release,
                    installer_path,
                    ..
                } => {
                    Frame::new()
                        .fill(emerald.gamma_multiply(0.14))
                        .stroke(Stroke::new(1.0, emerald.gamma_multiply(0.6)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Rust PDF v{} is ready to install", release.version))
                                    .size(14.0)
                                    .strong()
                                    .color(emerald),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Restart & Install Now")
                                            .size(12.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(emerald)
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                            {
                                actions.push(DialogAction::InstallUpdateAndRestart(
                                    installer_path.clone(),
                                ));
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Rust PDF will briefly close, apply the update, and reopen automatically.")
                                    .size(11.0)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        });
                }
                UpdateStatus::Installing => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new("Installing update and restarting Rust PDF...")
                                .size(12.5)
                                .strong()
                                .color(emerald),
                        );
                    });
                }
                UpdateStatus::Error(err) => {
                    Frame::new()
                        .fill(rose.gamma_multiply(0.14))
                        .stroke(Stroke::new(1.0, rose.gamma_multiply(0.55)))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Couldn't Check for Updates").size(12.0).strong().color(rose));
                            ui.label(RichText::new(err).size(11.5));
                        });
                }
            }

            ui.add_space(10.0);
            ui.separator();
            if ui
                .checkbox(auto_check, "Automatically check for updates on startup")
                .changed()
            {
                actions.push(DialogAction::SaveUpdateConfig);
            }
        });

    if !open {
        st.open = false;
    }
}